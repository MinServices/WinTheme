use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateMenu, CreatePopupMenu, DestroyMenu, MF_CHECKED, MF_GRAYED, MF_POPUP,
    MF_SEPARATOR, MF_STRING,
};

use super::app_menu_reader::{
    extract_top_hmenu_headers, is_desktop_or_shell_window, read_hmenu_tree,
    split_menu_label_and_shortcut, PopupMenuNode,
};
use super::menubar_popup::build_popup_hmenu;

#[test]
fn split_menu_label_strips_mnemonic_preserves_ampersand_and_extracts_shortcut() {
    assert_eq!(
        split_menu_label_and_shortcut("&Save As...\tCtrl+S"),
        ("Save As...".to_string(), "Ctrl+S".to_string())
    );
    assert_eq!(
        split_menu_label_and_shortcut("Zoom && &Pan"),
        ("Zoom & Pan".to_string(), String::new())
    );
    assert!(is_desktop_or_shell_window(0));
}

#[test]
fn hmenu_headers_and_nested_popup_tree_preserve_real_commands() {
    let top = unsafe { CreateMenu() }.expect("top menu");
    let file_sub = unsafe { CreatePopupMenu() }.expect("file submenu");
    let export_sub = unsafe { CreatePopupMenu() }.expect("export submenu");

    let w_open: Vec<u16> = "&Open...\tCtrl+O\0".encode_utf16().collect();
    let w_pdf: Vec<u16> = "Export &PDF\0".encode_utf16().collect();
    let w_export: Vec<u16> = "&Export\0".encode_utf16().collect();
    let w_wrap: Vec<u16> = "&Word Wrap\0".encode_utf16().collect();
    let w_file: Vec<u16> = "&File\0".encode_utf16().collect();
    let w_direct: Vec<u16> = "&About!\0".encode_utf16().collect();

    unsafe {
        AppendMenuW(export_sub, MF_STRING, 5001, PCWSTR(w_pdf.as_ptr())).unwrap();
        AppendMenuW(file_sub, MF_STRING, 4001, PCWSTR(w_open.as_ptr())).unwrap();
        AppendMenuW(file_sub, MF_SEPARATOR, 0, PCWSTR::null()).unwrap();
        AppendMenuW(file_sub, MF_STRING | MF_CHECKED, 4002, PCWSTR(w_wrap.as_ptr())).unwrap();
        AppendMenuW(file_sub, MF_POPUP | MF_GRAYED, export_sub.0 as usize, PCWSTR(w_export.as_ptr())).unwrap();
        AppendMenuW(top, MF_POPUP, file_sub.0 as usize, PCWSTR(w_file.as_ptr())).unwrap();
        AppendMenuW(top, MF_STRING, 4999, PCWSTR(w_direct.as_ptr())).unwrap();
    }

    let headers = extract_top_hmenu_headers(top);
    assert_eq!(headers.len(), 2);
    assert_eq!(headers[0].title, "File");
    assert_eq!(headers[0].win32_submenu, file_sub.0 as isize);
    assert_eq!(headers[1].title, "About!");
    assert_eq!(headers[1].win32_submenu, 0);
    assert_eq!(headers[1].win32_cmd_id, 4999);

    let mut budget = 0usize;
    let tree = read_hmenu_tree(
        file_sub,
        None,
        0,
        0,
        Instant::now() + Duration::from_secs(1),
        &mut budget,
    );
    assert_eq!(tree.len(), 4);
    assert!(matches!(tree[1], PopupMenuNode::Separator));

    let (built_popup, actions) = build_popup_hmenu(&tree).expect("build popup hmenu");
    assert_eq!(actions.len(), 3);
    assert_eq!(actions[0].cmd_id, 4001);
    assert_eq!(actions[1].cmd_id, 4002);
    assert_eq!(actions[2].cmd_id, 5001);

    unsafe {
        let _ = DestroyMenu(built_popup);
        let _ = DestroyMenu(top);
    }
}
