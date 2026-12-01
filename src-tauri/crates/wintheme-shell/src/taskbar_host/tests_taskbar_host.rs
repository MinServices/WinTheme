use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Shell::{NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION};

use super::explorer_tray_reader::{parse_tbbutton_64, parse_traydata_64};
use super::tray_proxy::{
    build_callback_lparam, parse_shell_tray_copydata, NotifyIconData32, ShellTrayDataPacket,
    TrayEntry, TrayIconRegistry,
};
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

#[test]
fn tray_copydata_parser_accepts_v1_v2_v3_and_v4_packet_lengths() {
    assert_eq!(core::mem::size_of::<ShellTrayDataPacket>(), 964);
    // V3 packet length (`8 + 952 = 960`) is 4 bytes shorter than V4 (`964`) and must parse cleanly.
    let mut v3_bytes = vec![0u8; 960];
    v3_bytes[0..4].copy_from_slice(&0x3475_3423u32.to_le_bytes());
    v3_bytes[4..8].copy_from_slice(&NIM_ADD.0.to_le_bytes());
    v3_bytes[8..12].copy_from_slice(&952u32.to_le_bytes()); // cbSize
    v3_bytes[12..16].copy_from_slice(&0x5555u32.to_le_bytes()); // hwnd
    v3_bytes[16..20].copy_from_slice(&42u32.to_le_bytes()); // uID
    v3_bytes[20..24].copy_from_slice(&0x07u32.to_le_bytes()); // uFlags

    let (msg_v3, nid_v3) = parse_shell_tray_copydata(1, &v3_bytes).expect("V3 packet");
    let hwnd_v3 = nid_v3.hwnd;
    let uid_v3 = nid_v3.u_id;
    let balloon_v3 = nid_v3.h_balloon_icon;
    assert_eq!(msg_v3, NIM_ADD.0);
    assert_eq!(hwnd_v3, 0x5555);
    assert_eq!(uid_v3, 42);
    assert_eq!(balloon_v3, 0);

    // Compact V1 packet (`8 + 88 = 96` bytes) must also parse.
    let (msg_v1, nid_v1) = parse_shell_tray_copydata(1, &v3_bytes[..96]).expect("V1 packet");
    let hwnd_v1 = nid_v1.hwnd;
    assert_eq!(msg_v1, NIM_ADD.0);
    assert_eq!(hwnd_v1, 0x5555);

    // Reject wrong dwData, invalid signature, or truncated header.
    assert!(parse_shell_tray_copydata(3, &v3_bytes).is_none());
    assert!(parse_shell_tray_copydata(1, &v3_bytes[..28]).is_none());
    let mut bad_sig = v3_bytes.clone();
    bad_sig[0..4].copy_from_slice(&0x1111_2222u32.to_le_bytes());
    assert!(parse_shell_tray_copydata(1, &bad_sig).is_none());
}

#[test]
fn tray_registry_backfills_explorer_entries_and_accepts_modify_without_icon() {
    let mut reg = TrayIconRegistry::default();
    let mut nid = blank_nid(0x7777, 11);
    nid.u_flags = 0x04; // NIF_TIP only
    assert!(reg.apply_packet(NIM_MODIFY.0, &nid));
    assert_eq!(reg.entries.len(), 1);

    let merged = reg.merge_explorer_snapshot(vec![
        TrayEntry {
            target_hwnd: 0x7777,
            uid: 11,
            callback_msg: 0x9001,
            hicon: 0,
            icon_seq: 0,
            tip: "duplicate".to_string(),
            hidden: false,
            version: 3,
            guid: [0u8; 16],
        },
        TrayEntry {
            target_hwnd: 0x8888,
            uid: 22,
            callback_msg: 0x9002,
            hicon: 0,
            icon_seq: 0,
            tip: "NVIDIA Settings".to_string(),
            hidden: false,
            version: 3,
            guid: [0u8; 16],
        },
    ]);
    assert!(merged);
    assert_eq!(reg.entries.len(), 2);
    assert_eq!(reg.entries[1].tip, "NVIDIA Settings");
}

#[test]
fn explorer_toolbar_parsers_decode_64bit_tbbutton_and_traydata() {
    let mut tb = [0u8; 32];
    tb[4..8].copy_from_slice(&17i32.to_le_bytes());
    tb[8] = 0x04; // TBSTATE_ENABLED
    tb[16..24].copy_from_slice(&0x1234_5678_9ABCu64.to_le_bytes());
    let parsed_tb = parse_tbbutton_64(&tb).expect("tbbutton64");
    assert_eq!(parsed_tb.id_command, 17);
    assert_eq!(parsed_tb.fs_state, 0x04);
    assert_eq!(parsed_tb.dw_data, 0x1234_5678_9ABCusize);

    let mut td = [0u8; 32];
    td[0..8].copy_from_slice(&0xCAFEu64.to_le_bytes());
    td[8..12].copy_from_slice(&99u32.to_le_bytes());
    td[12..16].copy_from_slice(&0x8004u32.to_le_bytes());
    td[24..32].copy_from_slice(&0xBEEFu64.to_le_bytes());
    let parsed_td = parse_traydata_64(&td).expect("traydata64");
    assert_eq!(parsed_td.hwnd, 0xCAFE);
    assert_eq!(parsed_td.uid, 99);
    assert_eq!(parsed_td.callback_msg, 0x8004);
    assert_eq!(parsed_td.hicon, 0xBEEF);
}
