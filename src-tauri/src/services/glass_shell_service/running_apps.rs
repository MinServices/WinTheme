use wintheme_ipc::exclusion_rules::{
    is_builtin_protected_target, matches_user_exclusion_rules, ExclusionRuleSpec,
};

use crate::domain::shell_models::{HookExclusionRule, RunningAppCandidate, RunningAppProtection};

/// Classifies a running window against built-in core/game guards, elevation state, and user rules.
pub fn classify_candidate_protection(
    rules: &[HookExclusionRule],
    exe_name: &str,
    exe_path: &str,
    window_class: &str,
    loaded_modules: &[String],
    is_elevated_or_inaccessible: bool,
) -> (RunningAppProtection, Option<String>) {
    if is_builtin_protected_target(exe_name, exe_path, window_class, loaded_modules) {
        return (RunningAppProtection::ProtectedCoreOrGame, None);
    }
    if is_elevated_or_inaccessible {
        return (RunningAppProtection::ProtectedAdmin, None);
    }

    for rule in rules.iter().filter(|r| r.enabled) {
        let spec = ExclusionRuleSpec {
            match_kind: rule.match_kind,
            pattern: rule.pattern.clone(),
            enabled: true,
        };
        if matches_user_exclusion_rules(&[spec], exe_name, exe_path, window_class) {
            return (RunningAppProtection::ExcludedByUser, Some(rule.id.clone()));
        }
    }
    (RunningAppProtection::Eligible, None)
}

/// Lists unique visible desktop application processes currently running on Windows.
pub fn list_running_hook_candidates(rules: &[HookExclusionRule]) -> Vec<RunningAppCandidate> {
    #[cfg(windows)]
    {
        win_impl::enumerate_candidates(rules)
    }
    #[cfg(not(windows))]
    {
        let _ = rules;
        Vec::new()
    }
}

#[cfg(windows)]
mod win_impl {
    use core::ffi::c_void;
    use std::collections::HashSet;

    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, BOOL, HANDLE, HWND, LPARAM};
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::ProcessStatus::{EnumProcessModulesEx, GetModuleBaseNameW, LIST_MODULES_ALL};
    use windows::Win32::System::Threading::{
        OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId, IsHungAppWindow,
        IsWindowVisible,
    };

    use super::{classify_candidate_protection, HookExclusionRule, RunningAppCandidate};

    struct EnumState<'a> {
        self_pid: u32,
        self_elevated: bool,
        seen_keys: HashSet<String>,
        rules: &'a [HookExclusionRule],
        out: Vec<RunningAppCandidate>,
    }

    pub fn enumerate_candidates(rules: &[HookExclusionRule]) -> Vec<RunningAppCandidate> {
        let self_elevated = is_pid_elevated(std::process::id()).unwrap_or(false);
        let mut state = EnumState {
            self_pid: std::process::id(),
            self_elevated,
            seen_keys: HashSet::new(),
            rules,
            out: Vec::new(),
        };
        let ptr = (&mut state as *mut EnumState<'_>) as isize;
        let _ = unsafe { EnumWindows(Some(enum_proc), LPARAM(ptr)) };
        state
            .out
            .sort_by(|a, b| a.exe_name.to_ascii_lowercase().cmp(&b.exe_name.to_ascii_lowercase()));
        state.out
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = unsafe { &mut *(lparam.0 as *mut EnumState<'_>) };
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() || unsafe { IsHungAppWindow(hwnd) }.as_bool()
        {
            return BOOL(1);
        }

        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == 0 || pid == state.self_pid {
            return BOOL(1);
        }

        let title = read_window_title(hwnd);
        if title.is_empty() {
            return BOOL(1);
        }
        let class_name = read_class_name(hwnd);
        let (exe_path, elevated_or_blocked, modules) = inspect_process(pid, state.self_elevated);
        let exe_name = extract_filename(&exe_path);
        if exe_name.is_empty() {
            return BOOL(1);
        }

        let dedup_key = format!("{}|{}", pid, exe_name.to_ascii_lowercase());
        if !state.seen_keys.insert(dedup_key) {
            return BOOL(1);
        }

        let (protection, matched_rule_id) = classify_candidate_protection(
            state.rules,
            &exe_name,
            &exe_path,
            &class_name,
            &modules,
            elevated_or_blocked,
        );
        state.out.push(RunningAppCandidate {
            pid,
            exe_name,
            exe_path,
            window_class: class_name,
            window_title: title,
            protection,
            matched_rule_id,
        });
        BOOL(1)
    }

    fn inspect_process(pid: u32, self_elevated: bool) -> (String, bool, Vec<String>) {
        let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
        else {
            return (String::new(), true, Vec::new());
        };
        struct OwnedHandle(HANDLE);
        impl Drop for OwnedHandle {
            fn drop(&mut self) {
                if !self.0.is_invalid() && !self.0 .0.is_null() {
                    unsafe {
                        let _ = CloseHandle(self.0);
                    }
                }
            }
        }
        let _guard = OwnedHandle(handle);

        let mut path_buf = [0u16; 1024];
        let mut size = path_buf.len() as u32;
        let path = if unsafe {
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_FORMAT(0),
                PWSTR(path_buf.as_mut_ptr()),
                &mut size,
            )
        }
        .is_ok()
        {
            String::from_utf16_lossy(&path_buf[..size as usize])
        } else {
            String::new()
        };

        let target_elevated = is_handle_elevated(handle).unwrap_or(true);
        let higher_integrity = target_elevated && !self_elevated;
        let modules = read_process_modules_best_effort(pid);
        (path, higher_integrity, modules)
    }

    fn is_pid_elevated(pid: u32) -> Option<bool> {
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let res = is_handle_elevated(handle);
        unsafe {
            let _ = CloseHandle(handle);
        }
        res
    }

    fn is_handle_elevated(proc_handle: HANDLE) -> Option<bool> {
        let mut token = HANDLE::default();
        unsafe { OpenProcessToken(proc_handle, TOKEN_QUERY, &mut token) }.ok()?;
        let mut elev = TOKEN_ELEVATION::default();
        let mut out_len = 0u32;
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenElevation,
                Some((&mut elev as *mut TOKEN_ELEVATION).cast::<c_void>()),
                core::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut out_len,
            )
        }
        .is_ok();
        unsafe {
            let _ = CloseHandle(token);
        }
        if ok {
            Some(elev.TokenIsElevated != 0)
        } else {
            None
        }
    }

    fn read_process_modules_best_effort(pid: u32) -> Vec<String> {
        let Ok(handle) =
            (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, pid) })
        else {
            return Vec::new();
        };
        let mut mods = [windows::Win32::Foundation::HMODULE::default(); 96];
        let mut needed = 0u32;
        let ok = unsafe {
            EnumProcessModulesEx(
                handle,
                mods.as_mut_ptr(),
                core::mem::size_of_val(&mods) as u32,
                &mut needed,
                LIST_MODULES_ALL,
            )
        }
        .is_ok();
        let mut out = Vec::new();
        if ok {
            let count = (needed as usize / core::mem::size_of::<windows::Win32::Foundation::HMODULE>())
                .min(mods.len());
            for hmod in &mods[..count] {
                let mut name_buf = [0u16; 128];
                let len = unsafe { GetModuleBaseNameW(handle, *hmod, &mut name_buf) };
                if len > 0 {
                    out.push(String::from_utf16_lossy(&name_buf[..len as usize]));
                }
            }
        }
        unsafe {
            let _ = CloseHandle(handle);
        }
        out
    }

    fn read_window_title(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
        if len <= 0 {
            String::new()
        } else {
            String::from_utf16_lossy(&buf[..len as usize]).trim().to_string()
        }
    }

    fn read_class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) };
        if len <= 0 {
            String::new()
        } else {
            String::from_utf16_lossy(&buf[..len as usize]).trim().to_string()
        }
    }

    fn extract_filename(full_path: &str) -> String {
        std::path::Path::new(full_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .trim()
            .to_string()
    }
}
