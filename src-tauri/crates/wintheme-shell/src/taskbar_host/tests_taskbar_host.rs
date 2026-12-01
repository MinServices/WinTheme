use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Shell::{NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION};

use super::tray_proxy::{build_callback_lparam, NotifyIconData32, TrayIconRegistry};
use super::work_area::{compute_reserved_work_area, WorkAreaReservation};

fn blank_nid(hwnd: u32, uid: u32) -> NotifyIconData32 {
    NotifyIconData32 {
        cb_size: core::mem::size_of::<NotifyIconData32>() as u32,
        hwnd,
        u_id: uid,
        u_flags: 0,
        u_callback_message: 0,
        h_icon: 0,
        sz_tip: [0u16; 128],
        dw_state: 0,
        dw_state_mask: 0,
        sz_info: [0u16; 256],
        u_version: 0,
        sz_info_title: [0u16; 64],
        dw_info_flags: 0,
        guid_item: [0u8; 16],
        h_balloon_icon: 0,
    }
}

#[test]
fn work_area_reserves_top_menubar_and_dock_edge_cleanly() {
    let screen = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let res = compute_reserved_work_area(
        screen,
        WorkAreaReservation {
            dock_position: 0,
            dock_icon_size_px: 48,
            dock_reserved: true,
            menubar_height_px: 28,
        },
    );
    assert_eq!(res.top, 28);
    assert_eq!(res.bottom, 1080 - (48 + 26));
    assert_eq!(res.left, 0);
    assert_eq!(res.right, 1920);
}

#[test]
fn tray_registry_handles_add_modify_version_and_delete() {
    let mut reg = TrayIconRegistry::default();
    let mut nid = blank_nid(0x1234, 7);
    nid.u_flags = 0x05; // NIF_MESSAGE | NIF_TIP
    nid.u_callback_message = 0x8001;
    let tip = "Wi-Fi";
    for (i, ch) in tip.encode_utf16().enumerate() {
        nid.sz_tip[i] = ch;
    }

    assert!(reg.apply_packet(NIM_ADD.0, &nid));
    assert_eq!(reg.entries.len(), 1);
    assert_eq!(reg.entries[0].tip, "Wi-Fi");

    nid.u_version = 4;
    assert!(reg.apply_packet(NIM_SETVERSION.0, &nid));
    assert_eq!(reg.entries[0].version, 4);

    let v4_lp = build_callback_lparam(4, 0x0202, 7);
    assert_eq!(v4_lp.0 as u32, 0x0007_0202);

    assert!(reg.apply_packet(NIM_MODIFY.0, &nid));
    assert!(reg.apply_packet(NIM_DELETE.0, &nid));
    assert!(reg.entries.is_empty());
}
