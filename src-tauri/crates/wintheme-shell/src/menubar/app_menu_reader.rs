use core::ffi::c_void;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationExpandCollapsePattern,
    IUIAutomationInvokePattern, IUIAutomationTreeWalker, UIA_DataGridControlTypeId,
    UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_ExpandCollapsePatternId,
    UIA_InvokePatternId, UIA_ListControlTypeId, UIA_MenuBarControlTypeId, UIA_MenuItemControlTypeId,
    UIA_TableControlTypeId, UIA_TextControlTypeId, UIA_TreeControlTypeId, UIA_CONTROLTYPE_ID,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetClassNameW, GetMenu, GetMenuInfo, GetMenuItemCount, GetMenuItemInfoW,
    GetMenuStringW, GetSubMenu, IsMenu, IsWindow, PostMessageW, SendMessageTimeoutW,
    SetForegroundWindow, GA_ROOTOWNER, MENUINFO, MENUITEMINFOW, MFS_CHECKED, MFS_DISABLED,
    MFS_GRAYED, MFT_OWNERDRAW, MFT_SEPARATOR, MIIM_FTYPE, MIIM_ID, MIIM_STATE, MIIM_STRING,
    MIIM_SUBMENU, MIM_STYLE, MNS_NOTIFYBYPOS, SMTO_ABORTIFHUNG, WM_COMMAND, WM_ENTERMENULOOP,
    WM_EXITMENULOOP, WM_INITMENU, WM_INITMENUPOPUP, WM_MENUCOMMAND, WM_MENUSELECT, WM_NULL,
    WM_UNINITMENUPOPUP,
};

pub const WM_APP_MENU_READY: u32 = 0x8021;
pub const WM_APP_SHOW_HMENU_POPUP: u32 = 0x8022;

const MAX_TOP_MENU_HEADERS: usize = 16;
const MAX_SUBMENU_DEPTH: usize = 2;
const MAX_SUBMENU_ITEMS: usize = 128;
const MAX_UIA_DEPTH: usize = 4;
const MAX_UIA_VISITED: usize = 80;
const MF_POPUP_HILITE: usize = 0x0080 | 0x0010;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppMenuSourceKind {
    Win32Hmenu,
    UiaMenuBar,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopMenuHeader {
    pub index: usize,
    pub title: String,
    pub win32_submenu: isize,
    pub win32_cmd_id: u32,
}

#[derive(Debug, Clone)]
pub struct RealAppMenuSnapshot {
    pub target_hwnd: isize,
    pub top_hmenu: isize,
    pub source: AppMenuSourceKind,
    pub headers: Vec<TopMenuHeader>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopupDispatchTarget {
    pub orig_menu: isize,
    pub pos: usize,
    pub cmd_id: u32,
    pub notify_by_pos: bool,
    pub submenu_index: isize,
}

#[derive(Debug, Clone)]
pub enum PopupMenuNode {
    Separator,
    Leaf {
        label: String,
        disabled: bool,
        checked: bool,
        target: PopupDispatchTarget,
    },
    Submenu {
        label: String,
        disabled: bool,
        children: Vec<PopupMenuNode>,
    },
}

pub struct HmenuPopupPayload {
    pub target_hwnd: isize,
    pub top_hmenu: isize,
    pub anchor_x: i32,
    pub anchor_y: i32,
    pub is_dark: bool,
    pub items: Vec<PopupMenuNode>,
}

pub struct HmenuPopupRequest {
    pub target_hwnd: isize,
    pub top_hmenu: isize,
    pub sub_hmenu: isize,
    pub header_index: usize,
    pub anchor_x: i32,
    pub anchor_y: i32,
    pub is_dark: bool,
}

enum MenuWorkerMsg {
    ProbeUia {
        seq: u64,
        target_hwnd: isize,
    },
    ReadHmenuSubmenu(HmenuPopupRequest),
    DispatchHmenuCmd {
        target_hwnd: isize,
        top_hmenu: isize,
        target: PopupDispatchTarget,
    },
    TriggerUiaHeader {
        target_hwnd: isize,
        header_index: usize,
        title: String,
    },
}

/// Asynchronous out-of-process Win32 `HMENU` & UIA `MenuBar` worker preventing UI stalls.
pub struct AppMenuProbeWorker {
    tx: mpsc::Sender<MenuWorkerMsg>,
    latest_uia_seq: Arc<AtomicU64>,
    latest_snapshot: Arc<Mutex<Option<RealAppMenuSnapshot>>>,
    handle: Option<JoinHandle<()>>,
}

impl AppMenuProbeWorker {
    pub fn start(notify_hwnd: HWND) -> Self {
        let (tx, rx) = mpsc::channel::<MenuWorkerMsg>();
        let latest_uia_seq = Arc::new(AtomicU64::new(0));
        let latest_snapshot = Arc::new(Mutex::new(None));
        let seq_ref = Arc::clone(&latest_uia_seq);
        let snap_ref = Arc::clone(&latest_snapshot);
        let notify_raw = notify_hwnd.0 as isize;

        let handle = std::thread::Builder::new()
            .name("wintheme-menu-probe".to_string())
            .spawn(move || {
                run_menu_worker_loop(notify_raw, rx, seq_ref, snap_ref);
            })
            .ok();

        Self {
            tx,
            latest_uia_seq,
            latest_snapshot,
            handle,
        }
    }

    pub fn request_uia_probe(&self, target_hwnd: isize) -> u64 {
        let seq = self.latest_uia_seq.fetch_add(1, Ordering::AcqRel) + 1;
        let _ = self.tx.send(MenuWorkerMsg::ProbeUia { seq, target_hwnd });
        seq
    }

    pub fn take_snapshot_for(&self, target_hwnd: isize) -> Option<RealAppMenuSnapshot> {
        let mut guard = self.latest_snapshot.lock().ok()?;
        let snap = guard.as_ref()?;
        if snap.target_hwnd != target_hwnd {
            return None;
        }
        guard.take()
    }

    pub fn request_hmenu_popup(&self, req: HmenuPopupRequest) {
        let _ = self.tx.send(MenuWorkerMsg::ReadHmenuSubmenu(req));
    }

    pub fn dispatch_hmenu_command(
        &self,
        target_hwnd: isize,
        top_hmenu: isize,
        target: PopupDispatchTarget,
    ) {
        let _ = self.tx.send(MenuWorkerMsg::DispatchHmenuCmd {
            target_hwnd,
            top_hmenu,
            target,
        });
    }

    pub fn trigger_uia_header(&self, target_hwnd: isize, header_index: usize, title: String) {
        let _ = self.tx.send(MenuWorkerMsg::TriggerUiaHeader {
            target_hwnd,
            header_index,
            title,
        });
    }
}

impl Drop for AppMenuProbeWorker {
    fn drop(&mut self) {
        let (dummy_tx, _) = mpsc::channel();
        let old_tx = core::mem::replace(&mut self.tx, dummy_tx);
        drop(old_tx);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Strips Win32 `&` accelerator mnemonics while preserving `&&`, and splits `\tShortcut`.
pub fn split_menu_label_and_shortcut(raw: &str) -> (String, String) {
    let (head, shortcut) = match raw.split_once('\t') {
        Some((l, r)) => (l, r.trim().to_string()),
        None => (raw, String::new()),
    };
    let mut clean = String::with_capacity(head.len());
    let mut chars = head.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '&' {
            clean.push(ch);
            continue;
        }
        if chars.peek() == Some(&'&') {
            clean.push('&');
            let _ = chars.next();
        }
    }
    (clean.trim().to_string(), shortcut)
}

/// Returns `true` when window class belongs to desktop wallpaper host or Windows taskbar shell.
pub fn is_desktop_or_shell_window(hwnd_raw: isize) -> bool {
    if hwnd_raw == 0 {
        return true;
    }
    let hwnd = HWND(hwnd_raw as *mut c_void);
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return false;
    }
    let cls = String::from_utf16_lossy(&buf[..len as usize]);
    matches!(
        cls.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "#32768" | "#32769"
    )
}

/// Immediately reads a native Win32 top-level `HMENU` if `fg_hwnd` (or its root owner) exposes one.
pub fn try_read_win32_hmenu(fg_hwnd: isize) -> Option<RealAppMenuSnapshot> {
    if fg_hwnd == 0 || is_desktop_or_shell_window(fg_hwnd) {
        return None;
    }
    let fg = HWND(fg_hwnd as *mut c_void);
    if !unsafe { IsWindow(fg) }.as_bool() {
        return None;
    }
    let mut target = fg;
    let mut hmenu = unsafe { GetMenu(target) };
    if hmenu.is_invalid() || !unsafe { IsMenu(hmenu) }.as_bool() {
        let root = unsafe { GetAncestor(fg, GA_ROOTOWNER) };
        if !root.0.is_null() && root != fg {
            target = root;
            hmenu = unsafe { GetMenu(target) };
        }
    }
    if hmenu.is_invalid() || !unsafe { IsMenu(hmenu) }.as_bool() {
        return None;
    }

    let headers = extract_top_hmenu_headers(hmenu);
    if headers.is_empty() {
        return None;
    }
    Some(RealAppMenuSnapshot {
        target_hwnd: target.0 as isize,
        top_hmenu: hmenu.0 as isize,
        source: AppMenuSourceKind::Win32Hmenu,
        headers,
    })
}

/// Extracts top-level headers cleanly from any valid Win32 `HMENU` handle.
pub fn extract_top_hmenu_headers(hmenu: windows::Win32::UI::WindowsAndMessaging::HMENU) -> Vec<TopMenuHeader> {
    let count = unsafe { GetMenuItemCount(hmenu) };
    if count <= 0 {
        return Vec::new();
    }
    let limit = (count as usize).min(MAX_TOP_MENU_HEADERS);
    let mut headers = Vec::with_capacity(limit);
    for idx in 0..limit {
        if let Some(header) = read_single_top_hmenu_header(hmenu, idx) {
            headers.push(header);
        }
    }
    headers
}

fn read_single_top_hmenu_header(
    hmenu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    idx: usize,
) -> Option<TopMenuHeader> {
    let mut buf = [0u16; 128];
    let mut mii = MENUITEMINFOW {
        cbSize: core::mem::size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_STRING | MIIM_SUBMENU | MIIM_FTYPE | MIIM_ID,
        dwTypeData: windows::core::PWSTR(buf.as_mut_ptr()),
        cch: (buf.len() - 1) as u32,
        ..Default::default()
    };
    unsafe { GetMenuItemInfoW(hmenu, idx as u32, true, &mut mii) }.ok()?;
    if (mii.fType & MFT_SEPARATOR) == MFT_SEPARATOR {
        return None;
    }
    let raw_len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let raw = String::from_utf16_lossy(&buf[..raw_len]);
    let (clean, _) = split_menu_label_and_shortcut(&raw);
    if clean.is_empty() {
        return None;
    }
    let sub = unsafe { GetSubMenu(hmenu, idx as i32) };
    Some(TopMenuHeader {
        index: idx,
        title: clean,
        win32_submenu: sub.0 as isize,
        win32_cmd_id: mii.wID,
    })
}

/// Recursively reads Win32 submenu hierarchy into serializable popup specs (`MAX_SUBMENU_DEPTH` bounded).
pub fn read_hmenu_tree(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    fg_opt: Option<HWND>,
    depth: usize,
    submenu_index: isize,
    deadline: Instant,
    item_budget: &mut usize,
) -> Vec<PopupMenuNode> {
    if !unsafe { IsMenu(menu) }.as_bool() || depth > MAX_SUBMENU_DEPTH || Instant::now() >= deadline {
        return Vec::new();
    }
    let count = unsafe { GetMenuItemCount(menu) };
    if count <= 0 {
        return Vec::new();
    }

    let mut mi = MENUINFO {
        cbSize: core::mem::size_of::<MENUINFO>() as u32,
        fMask: MIM_STYLE,
        ..Default::default()
    };
    let notify_by_pos = unsafe { GetMenuInfo(menu, &mut mi) }.is_ok()
        && (mi.dwStyle & MNS_NOTIFYBYPOS) == MNS_NOTIFYBYPOS;

    let mut items = Vec::new();
    for pos in 0..(count as usize) {
        if *item_budget >= MAX_SUBMENU_ITEMS || Instant::now() >= deadline {
            break;
        }
        let Some(node) = read_single_submenu_node(
            menu,
            pos,
            fg_opt,
            depth,
            submenu_index,
            notify_by_pos,
            deadline,
            item_budget,
        ) else {
            continue;
        };
        if matches!(node, PopupMenuNode::Separator)
            && items.last().is_some_and(|prev| matches!(prev, PopupMenuNode::Separator))
        {
            continue;
        }
        items.push(node);
    }
    while items.last().is_some_and(|n| matches!(n, PopupMenuNode::Separator)) {
        items.pop();
    }
    items
}

fn read_single_submenu_node(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    pos: usize,
    fg_opt: Option<HWND>,
    depth: usize,
    submenu_index: isize,
    notify_by_pos: bool,
    deadline: Instant,
    item_budget: &mut usize,
) -> Option<PopupMenuNode> {
    let mut buf = [0u16; 256];
    let mut mii = MENUITEMINFOW {
        cbSize: core::mem::size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_STRING | MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU,
        dwTypeData: windows::core::PWSTR(buf.as_mut_ptr()),
        cch: (buf.len() - 1) as u32,
        ..Default::default()
    };
    unsafe { GetMenuItemInfoW(menu, pos as u32, true, &mut mii) }.ok()?;
    if (mii.fType & MFT_SEPARATOR) == MFT_SEPARATOR {
        return Some(PopupMenuNode::Separator);
    }
    if (mii.fType & MFT_OWNERDRAW) == MFT_OWNERDRAW && buf[0] == 0 {
        return None;
    }

    let raw_len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let raw = String::from_utf16_lossy(&buf[..raw_len]);
    let (clean, shortcut) = split_menu_label_and_shortcut(&raw);
    if clean.is_empty() {
        return None;
    }

    *item_budget += 1;
    let disabled = (mii.fState & (MFS_DISABLED | MFS_GRAYED)) != windows::Win32::UI::WindowsAndMessaging::MENU_ITEM_STATE(0);
    let checked = (mii.fState & MFS_CHECKED) == MFS_CHECKED;
    let full_label = if shortcut.is_empty() {
        clean
    } else {
        format!("{clean}\t{shortcut}")
    };

    if !mii.hSubMenu.is_invalid() && unsafe { IsMenu(mii.hSubMenu) }.as_bool() && depth < MAX_SUBMENU_DEPTH {
        if let Some(fg) = fg_opt {
            populate_dynamic_submenu(fg, menu, mii.hSubMenu, pos, deadline);
        }
        let children = read_hmenu_tree(
            mii.hSubMenu,
            fg_opt,
            depth + 1,
            pos as isize,
            deadline,
            item_budget,
        );
        return Some(PopupMenuNode::Submenu {
            label: full_label,
            disabled,
            children,
        });
    }

    Some(PopupMenuNode::Leaf {
        label: full_label,
        disabled,
        checked,
        target: PopupDispatchTarget {
            orig_menu: menu.0 as isize,
            pos,
            cmd_id: mii.wID,
            notify_by_pos,
            submenu_index,
        },
    })
}

fn populate_dynamic_submenu(
    fg: HWND,
    parent: windows::Win32::UI::WindowsAndMessaging::HMENU,
    sub: windows::Win32::UI::WindowsAndMessaging::HMENU,
    pos: usize,
    deadline: Instant,
) {
    let w_select = WPARAM((pos & 0xFFFF) | (MF_POPUP_HILITE << 16));
    unsafe {
        let _ = SendMessageTimeoutW(fg, WM_MENUSELECT, w_select, LPARAM(parent.0 as isize), SMTO_ABORTIFHUNG, 120, None);
        let _ = SendMessageTimeoutW(fg, WM_INITMENUPOPUP, WPARAM(sub.0 as usize), LPARAM(pos as isize), SMTO_ABORTIFHUNG, 120, None);
    }
    for _ in 0..6 {
        if Instant::now() >= deadline {
            break;
        }
        let mut probe = [0u16; 8];
        let _ = unsafe { GetMenuStringW(sub, 0, Some(&mut probe), windows::Win32::UI::WindowsAndMessaging::MF_BYPOSITION) };
        let len = probe.iter().position(|&c| c == 0).unwrap_or(0);
        if &probe[..len] != [b'*' as u16] {
            break;
        }
        unsafe {
            let _ = SendMessageTimeoutW(fg, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 80, None);
        }
        std::thread::sleep(Duration::from_millis(12));
    }
}

fn run_menu_worker_loop(
    notify_raw: isize,
    rx: mpsc::Receiver<MenuWorkerMsg>,
    latest_uia_seq: Arc<AtomicU64>,
    latest_snapshot: Arc<Mutex<Option<RealAppMenuSnapshot>>>,
) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let uia: Option<IUIAutomation> =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok();

    while let Ok(msg) = rx.recv() {
        match msg {
            MenuWorkerMsg::ProbeUia { seq, target_hwnd } => {
                if seq < latest_uia_seq.load(Ordering::Acquire) {
                    continue;
                }
                let Some(ref uia_ref) = uia else {
                    continue;
                };
                if let Some(snap) = probe_uia_menubar(uia_ref, target_hwnd) {
                    if seq == latest_uia_seq.load(Ordering::Acquire) {
                        if let Ok(mut guard) = latest_snapshot.lock() {
                            *guard = Some(snap);
                        }
                        let _ = unsafe {
                            PostMessageW(
                                HWND(notify_raw as *mut c_void),
                                WM_APP_MENU_READY,
                                WPARAM(seq as usize),
                                LPARAM(target_hwnd),
                            )
                        };
                    }
                }
            }
            MenuWorkerMsg::ReadHmenuSubmenu(req) => {
                handle_hmenu_submenu_read(notify_raw, req);
            }
            MenuWorkerMsg::DispatchHmenuCmd {
                target_hwnd,
                top_hmenu,
                target,
            } => {
                execute_hmenu_command(target_hwnd, top_hmenu, target);
            }
            MenuWorkerMsg::TriggerUiaHeader {
                target_hwnd,
                header_index,
                title,
            } => {
                if let Some(ref uia_ref) = uia {
                    activate_and_trigger_uia_item(uia_ref, target_hwnd, header_index, &title);
                }
            }
        }
    }

    unsafe {
        CoUninitialize();
    }
}

fn handle_hmenu_submenu_read(notify_raw: isize, req: HmenuPopupRequest) {
    let target = HWND(req.target_hwnd as *mut c_void);
    let top = windows::Win32::UI::WindowsAndMessaging::HMENU(req.top_hmenu as *mut c_void);
    let sub = windows::Win32::UI::WindowsAndMessaging::HMENU(req.sub_hmenu as *mut c_void);
    if !unsafe { IsWindow(target) }.as_bool() || !unsafe { IsMenu(sub) }.as_bool() {
        return;
    }

    unsafe {
        if IsMenu(top).as_bool() {
            let _ = SendMessageTimeoutW(target, WM_INITMENU, WPARAM(top.0 as usize), LPARAM(0), SMTO_ABORTIFHUNG, 150, None);
        }
        let _ = SendMessageTimeoutW(
            target,
            WM_INITMENUPOPUP,
            WPARAM(sub.0 as usize),
            LPARAM(req.header_index as isize),
            SMTO_ABORTIFHUNG,
            150,
            None,
        );
    }

    let mut budget = 0usize;
    let items = read_hmenu_tree(
        sub,
        Some(target),
        0,
        req.header_index as isize,
        Instant::now() + Duration::from_millis(1_200),
        &mut budget,
    );
    unsafe {
        let _ = SendMessageTimeoutW(target, WM_UNINITMENUPOPUP, WPARAM(sub.0 as usize), LPARAM(0), SMTO_ABORTIFHUNG, 100, None);
    }
    if items.is_empty() {
        return;
    }

    let boxed = Box::new(HmenuPopupPayload {
        target_hwnd: req.target_hwnd,
        top_hmenu: req.top_hmenu,
        anchor_x: req.anchor_x,
        anchor_y: req.anchor_y,
        is_dark: req.is_dark,
        items,
    });
    let raw_ptr = Box::into_raw(boxed);
    if unsafe {
        PostMessageW(
            HWND(notify_raw as *mut c_void),
            WM_APP_SHOW_HMENU_POPUP,
            WPARAM(0),
            LPARAM(raw_ptr as isize),
        )
    }
    .is_err()
    {
        drop(unsafe { Box::from_raw(raw_ptr) });
    }
}

fn execute_hmenu_command(target_hwnd: isize, top_hmenu_raw: isize, target: PopupDispatchTarget) {
    let hwnd = HWND(target_hwnd as *mut c_void);
    if !unsafe { IsWindow(hwnd) }.as_bool() {
        return;
    }
    let _ = unsafe { SetForegroundWindow(hwnd) };
    let top_hmenu = windows::Win32::UI::WindowsAndMessaging::HMENU(top_hmenu_raw as *mut c_void);
    let orig_menu = windows::Win32::UI::WindowsAndMessaging::HMENU(target.orig_menu as *mut c_void);

    let send = |msg: u32, w: usize, l: isize| unsafe {
        let _ = SendMessageTimeoutW(hwnd, msg, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, 150, None);
    };

    send(WM_ENTERMENULOOP, 0, 0);
    if unsafe { IsMenu(top_hmenu) }.as_bool() {
        send(WM_INITMENU, top_hmenu.0 as usize, 0);
    }
    if unsafe { IsMenu(orig_menu) }.as_bool() {
        send(WM_INITMENUPOPUP, orig_menu.0 as usize, target.submenu_index.max(0));
        let sel_id = if target.notify_by_pos {
            target.pos & 0xFFFF
        } else {
            (target.cmd_id as usize) & 0xFFFF
        };
        send(WM_MENUSELECT, sel_id, orig_menu.0 as isize);
    }
    send(WM_MENUSELECT, 0xFFFF << 16, 0);
    if unsafe { IsMenu(orig_menu) }.as_bool() {
        send(WM_UNINITMENUPOPUP, orig_menu.0 as usize, 0);
    }
    send(WM_EXITMENULOOP, 0, 0);

    unsafe {
        if target.notify_by_pos && IsMenu(orig_menu).as_bool() {
            let _ = PostMessageW(hwnd, WM_MENUCOMMAND, WPARAM(target.pos), LPARAM(orig_menu.0 as isize));
        } else {
            let _ = PostMessageW(hwnd, WM_COMMAND, WPARAM((target.cmd_id as usize) & 0xFFFF), LPARAM(0));
        }
    }
}

fn find_uia_menubar_items(
    uia: &IUIAutomation,
    target_hwnd: isize,
) -> Option<Vec<(String, IUIAutomationElement)>> {
    if target_hwnd == 0 || is_desktop_or_shell_window(target_hwnd) {
        return None;
    }
    let root = unsafe { uia.ElementFromHandle(HWND(target_hwnd as *mut c_void)) }.ok()?;
    let walker: IUIAutomationTreeWalker = unsafe { uia.ControlViewWalker() }.ok()?;
    let mut queue: VecDeque<(IUIAutomationElement, usize)> = VecDeque::new();
    queue.push_back((root, 0));
    let mut visited = 0usize;

    while let Some((node, depth)) = queue.pop_front() {
        visited += 1;
        if visited > MAX_UIA_VISITED {
            break;
        }
        let Ok(ct) = (unsafe { node.CurrentControlType() }) else {
            continue;
        };
        if ct == UIA_MenuBarControlTypeId {
            let items = read_uia_menubar_children(&walker, &node);
            if !items.is_empty() {
                return Some(items);
            }
            continue;
        }
        if depth >= MAX_UIA_DEPTH || should_prune_uia_subtree(ct) {
            continue;
        }
        push_uia_children(&walker, &node, depth + 1, &mut queue);
    }
    None
}

fn read_uia_menubar_children(
    walker: &IUIAutomationTreeWalker,
    menubar: &IUIAutomationElement,
) -> Vec<(String, IUIAutomationElement)> {
    let auto_id = unsafe { menubar.CurrentAutomationId() }
        .map(|s| s.to_string())
        .unwrap_or_default();
    if auto_id.eq_ignore_ascii_case("SystemMenuBar") {
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut cur = unsafe { walker.GetFirstChildElement(menubar) }.ok();
    while let Some(child) = cur {
        let next = unsafe { walker.GetNextSiblingElement(&child) }.ok();
        let is_menu_item = unsafe { child.CurrentControlType() }.ok() == Some(UIA_MenuItemControlTypeId);
        if is_menu_item {
            let raw = unsafe { child.CurrentName() }
                .map(|s| s.to_string())
                .unwrap_or_default();
            let (clean, _) = split_menu_label_and_shortcut(&raw);
            if !clean.is_empty() && !clean.eq_ignore_ascii_case("System") {
                out.push((clean, child));
                if out.len() >= MAX_TOP_MENU_HEADERS {
                    break;
                }
            }
        }
        cur = next;
    }
    out
}

fn should_prune_uia_subtree(ct: UIA_CONTROLTYPE_ID) -> bool {
    [
        UIA_DocumentControlTypeId,
        UIA_ListControlTypeId,
        UIA_TreeControlTypeId,
        UIA_TableControlTypeId,
        UIA_DataGridControlTypeId,
        UIA_EditControlTypeId,
        UIA_TextControlTypeId,
    ]
    .contains(&ct)
}

fn push_uia_children(
    walker: &IUIAutomationTreeWalker,
    parent: &IUIAutomationElement,
    next_depth: usize,
    queue: &mut VecDeque<(IUIAutomationElement, usize)>,
) {
    let mut cur = unsafe { walker.GetFirstChildElement(parent) }.ok();
    let mut siblings = 0usize;
    while let Some(child) = cur {
        let next = unsafe { walker.GetNextSiblingElement(&child) }.ok();
        queue.push_back((child, next_depth));
        siblings += 1;
        if siblings >= 24 {
            break;
        }
        cur = next;
    }
}

fn probe_uia_menubar(uia: &IUIAutomation, target_hwnd: isize) -> Option<RealAppMenuSnapshot> {
    let items = find_uia_menubar_items(uia, target_hwnd)?;
    let headers = items
        .into_iter()
        .enumerate()
        .map(|(index, (title, _))| TopMenuHeader {
            index,
            title,
            win32_submenu: 0,
            win32_cmd_id: 0,
        })
        .collect();
    Some(RealAppMenuSnapshot {
        target_hwnd,
        top_hmenu: 0,
        source: AppMenuSourceKind::UiaMenuBar,
        headers,
    })
}

fn activate_and_trigger_uia_item(
    uia: &IUIAutomation,
    target_hwnd: isize,
    header_index: usize,
    title: &str,
) {
    let hwnd = HWND(target_hwnd as *mut c_void);
    if !unsafe { IsWindow(hwnd) }.as_bool() {
        return;
    }
    let _ = unsafe { SetForegroundWindow(hwnd) };
    let Some(items) = find_uia_menubar_items(uia, target_hwnd) else {
        return;
    };
    let candidate = items
        .get(header_index)
        .filter(|(nm, _)| nm == title)
        .or_else(|| items.iter().find(|(nm, _)| nm == title))
        .map(|(_, el)| el);
    let Some(el) = candidate else {
        return;
    };

    if let Ok(expand) = unsafe { el.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) } {
        if unsafe { expand.Expand() }.is_ok() {
            return;
        }
    }
    if let Ok(invoke) = unsafe { el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) } {
        let _ = unsafe { invoke.Invoke() };
    }
}
