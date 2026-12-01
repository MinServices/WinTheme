use wintheme_ipc::exclusion_rules::{ExclusionRuleSpec, MatchKind};

use super::hook_dispatcher::{compute_threads_to_detach, AttachedThreadHook};

#[test]
fn hot_unhook_computes_exact_newly_excluded_threads_and_all_on_disable() {
    let attached = vec![
        AttachedThreadHook {
            tid: 100,
            pid: 10,
            hwnd: 0x10,
            exe_name: "notepad.exe".to_string(),
            exe_path: "C:\\Windows\\System32\\notepad.exe".to_string(),
            window_class: "Notepad".to_string(),
            hhook: 1,
        },
        AttachedThreadHook {
            tid: 200,
            pid: 20,
            hwnd: 0x20,
            exe_name: "photoshop.exe".to_string(),
            exe_path: "C:\\Program Files\\Adobe\\Photoshop.exe".to_string(),
            window_class: "Photoshop".to_string(),
            hhook: 2,
        },
    ];

    let rules = vec![ExclusionRuleSpec {
        match_kind: MatchKind::ProcessName,
        pattern: "photoshop.exe".to_string(),
        enabled: true,
    }];

    assert_eq!(compute_threads_to_detach(&attached, true, &rules), vec![200]);
    assert_eq!(compute_threads_to_detach(&attached, false, &rules), vec![100, 200]);
}
