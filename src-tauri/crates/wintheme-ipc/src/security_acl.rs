#[cfg(not(windows))]
use std::marker::PhantomData;

#[derive(Debug, thiserror::Error)]
pub enum ShmError {
    #[error("shared memory operation failed: {0}")]
    Win32(String),
    #[error("shared memory validation failed: {0}")]
    InvalidHeader(String),
}

#[cfg(windows)]
mod win_impl {
    use core::ffi::c_void;
    use std::ptr::{copy_nonoverlapping, null_mut};

    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, LocalFree, HANDLE, HLOCAL, INVALID_HANDLE_VALUE,
    };
    use windows::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows::Win32::Security::{
        GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
        TOKEN_USER,
    };
    use windows::Win32::System::Memory::{
        CreateFileMappingW, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_ALL_ACCESS,
        FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    use super::ShmError;

    struct OwnedLocalPtr(HLOCAL);
    impl Drop for OwnedLocalPtr {
        fn drop(&mut self) {
            if !self.0 .0.is_null() {
                unsafe {
                    let _ = LocalFree(self.0);
                }
            }
        }
    }

    pub struct OwnedSharedRegion<T: Copy> {
        mapping: HANDLE,
        view: MEMORY_MAPPED_VIEW_ADDRESS,
        len_bytes: usize,
        _marker: std::marker::PhantomData<T>,
    }

    unsafe impl<T: Copy + Send> Send for OwnedSharedRegion<T> {}
    unsafe impl<T: Copy + Sync> Sync for OwnedSharedRegion<T> {}

    impl<T: Copy> Drop for OwnedSharedRegion<T> {
        fn drop(&mut self) {
            if !self.view.Value.is_null() {
                unsafe {
                    let _ = UnmapViewOfFile(self.view);
                }
            }
            if !self.mapping.is_invalid() && !self.mapping.0.is_null() {
                unsafe {
                    let _ = CloseHandle(self.mapping);
                }
            }
        }
    }

    impl<T: Copy> OwnedSharedRegion<T> {
        /// Creates or opens a session-local shared memory mapping ACL-restricted to the current user SID.
        pub fn create_or_open(name: &str, initial: &T) -> Result<Self, ShmError> {
            let size = core::mem::size_of::<T>();
            if size == 0 || size > u32::MAX as usize {
                return Err(ShmError::InvalidHeader("unsupported struct size".to_string()));
            }
            let sddl_wide = build_current_user_only_sddl()?;
            let mut sd = PSECURITY_DESCRIPTOR::default();
            let sd_ok = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    PCWSTR(sddl_wide.as_ptr()),
                    SDDL_REVISION_1,
                    &mut sd,
                    None,
                )
            };
            if let Err(err) = sd_ok {
                return Err(ShmError::Win32(format!(
                    "ConvertStringSecurityDescriptorToSecurityDescriptorW failed: {err}"
                )));
            }
            let _sd_guard = OwnedLocalPtr(HLOCAL(sd.0));

            let sa = SECURITY_ATTRIBUTES {
                nLength: core::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd.0,
                bInheritHandle: false.into(),
            };
            let wide_name = to_wide_null(name);
            let handle = unsafe {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    Some(&sa),
                    PAGE_READWRITE,
                    0,
                    size as u32,
                    PCWSTR(wide_name.as_ptr()),
                )
            }
            .map_err(|err| ShmError::Win32(format!("CreateFileMappingW({name}) failed: {err}")))?;

            let already_existed = unsafe { GetLastError().0 == 183 }; // ERROR_ALREADY_EXISTS
            let view = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, size) };
            if view.Value.is_null() {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return Err(ShmError::Win32(format!("MapViewOfFile({name}) failed")));
            }

            if !already_existed {
                unsafe {
                    copy_nonoverlapping(initial as *const T, view.Value as *mut T, 1);
                }
            }
            Ok(Self {
                mapping: handle,
                view,
                len_bytes: size,
                _marker: std::marker::PhantomData,
            })
        }

        /// Opens an existing session-local shared memory mapping with read-only access.
        pub fn open_readonly(name: &str) -> Result<Self, ShmError> {
            let size = core::mem::size_of::<T>();
            let wide_name = to_wide_null(name);
            let handle = unsafe { OpenFileMappingW(FILE_MAP_READ.0, false, PCWSTR(wide_name.as_ptr())) }
                .map_err(|err| ShmError::Win32(format!("OpenFileMappingW({name}) failed: {err}")))?;

            let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, size) };
            if view.Value.is_null() {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return Err(ShmError::Win32(format!(
                    "MapViewOfFile readonly ({name}) failed"
                )));
            }
            Ok(Self {
                mapping: handle,
                view,
                len_bytes: size,
                _marker: std::marker::PhantomData,
            })
        }

        pub fn read(&self) -> T {
            unsafe { (self.view.Value as *const T).read_volatile() }
        }

        pub fn write(&mut self, value: &T) {
            if self.len_bytes < core::mem::size_of::<T>() {
                return;
            }
            unsafe {
                copy_nonoverlapping(value as *const T, self.view.Value as *mut T, 1);
            }
        }
    }

    impl OwnedSharedRegion<crate::shm_contract::WinThemeShellState> {
        /// Updates only worker-owned telemetry fields without clobbering host configuration fields.
        pub fn write_shell_telemetry(
            &mut self,
            active_hooks_count: u32,
            dock_hwnd: u64,
            menubar_hwnd: u64,
            last_heartbeat_epoch_ms: i64,
        ) {
            if self.len_bytes < core::mem::size_of::<crate::shm_contract::WinThemeShellState>() {
                return;
            }
            let base = self.view.Value.cast::<crate::shm_contract::WinThemeShellState>();
            unsafe {
                core::ptr::addr_of_mut!((*base).active_hooks_count).write_volatile(active_hooks_count);
                core::ptr::addr_of_mut!((*base).dock_hwnd).write_volatile(dock_hwnd);
                core::ptr::addr_of_mut!((*base).menubar_hwnd).write_volatile(menubar_hwnd);
                core::ptr::addr_of_mut!((*base).last_heartbeat_epoch_ms)
                    .write_volatile(last_heartbeat_epoch_ms);
            }
        }
    }

    impl OwnedSharedRegion<crate::shm_contract::WinThemeHookMap> {
        /// Updates only work-area bounds reserved by the shell worker without overwriting hook config.
        pub fn write_hook_workarea(&mut self, top: i32, bottom: i32, left: i32, right: i32) {
            if self.len_bytes < core::mem::size_of::<crate::shm_contract::WinThemeHookMap>() {
                return;
            }
            let base = self.view.Value.cast::<crate::shm_contract::WinThemeHookMap>();
            unsafe {
                core::ptr::addr_of_mut!((*base).workarea_top_px).write_volatile(top);
                core::ptr::addr_of_mut!((*base).workarea_bottom_px).write_volatile(bottom);
                core::ptr::addr_of_mut!((*base).workarea_left_px).write_volatile(left);
                core::ptr::addr_of_mut!((*base).workarea_right_px).write_volatile(right);
            }
        }
    }

    fn build_current_user_only_sddl() -> Result<Vec<u16>, ShmError> {
        let mut token = HANDLE::default();
        unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
            .map_err(|err| ShmError::Win32(format!("OpenProcessToken failed: {err}")))?;

        struct OwnedToken(HANDLE);
        impl Drop for OwnedToken {
            fn drop(&mut self) {
                if !self.0.is_invalid() && !self.0 .0.is_null() {
                    unsafe {
                        let _ = CloseHandle(self.0);
                    }
                }
            }
        }
        let _token_guard = OwnedToken(token);

        let mut needed = 0u32;
        let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
        if needed == 0 {
            return Err(ShmError::Win32(
                "GetTokenInformation size query returned 0".to_string(),
            ));
        }

        let mut buf = vec![0u8; needed as usize];
        unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                Some(buf.as_mut_ptr() as *mut c_void),
                needed,
                &mut needed,
            )
        }
        .map_err(|err| ShmError::Win32(format!("GetTokenInformation failed: {err}")))?;

        let user = unsafe { &*(buf.as_ptr() as *const TOKEN_USER) };
        let mut sid_str = PWSTR(null_mut());
        unsafe { ConvertSidToStringSidW(user.User.Sid, &mut sid_str) }
            .map_err(|err| ShmError::Win32(format!("ConvertSidToStringSidW failed: {err}")))?;
        let _sid_guard = OwnedLocalPtr(HLOCAL(sid_str.0 as *mut c_void));

        let sid_text = unsafe { sid_str.to_string() }
            .map_err(|err| ShmError::Win32(format!("SID decode failed: {err}")))?;
        // Protected DACL ("P") restricting Generic All strictly to the current user SID.
        Ok(to_wide_null(&format!("D:P(A;;GA;;;{sid_text})")))
    }

    fn to_wide_null(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

#[cfg(windows)]
pub use win_impl::OwnedSharedRegion;

#[cfg(not(windows))]
pub struct OwnedSharedRegion<T: Copy> {
    value: T,
    _marker: PhantomData<T>,
}

#[cfg(not(windows))]
impl<T: Copy> OwnedSharedRegion<T> {
    pub fn create_or_open(_name: &str, initial: &T) -> Result<Self, ShmError> {
        Ok(Self {
            value: *initial,
            _marker: PhantomData,
        })
    }

    pub fn open_readonly(_name: &str) -> Result<Self, ShmError> {
        Err(ShmError::Win32("not supported off Windows".to_string()))
    }

    pub fn read(&self) -> T {
        self.value
    }

    pub fn write(&mut self, value: &T) {
        self.value = *value;
    }
}

#[cfg(not(windows))]
impl OwnedSharedRegion<crate::shm_contract::WinThemeShellState> {
    pub fn write_shell_telemetry(
        &mut self,
        active_hooks_count: u32,
        dock_hwnd: u64,
        menubar_hwnd: u64,
        last_heartbeat_epoch_ms: i64,
    ) {
        self.value.active_hooks_count = active_hooks_count;
        self.value.dock_hwnd = dock_hwnd;
        self.value.menubar_hwnd = menubar_hwnd;
        self.value.last_heartbeat_epoch_ms = last_heartbeat_epoch_ms;
    }
}

#[cfg(not(windows))]
impl OwnedSharedRegion<crate::shm_contract::WinThemeHookMap> {
    pub fn write_hook_workarea(&mut self, top: i32, bottom: i32, left: i32, right: i32) {
        self.value.workarea_top_px = top;
        self.value.workarea_bottom_px = bottom;
        self.value.workarea_left_px = left;
        self.value.workarea_right_px = right;
    }
}

/// Signals the named wake event so `wintheme-shell` applies updated shared memory immediately.
pub fn signal_shell_wake_event() {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};

        let wide: Vec<u16> = super::shm_contract::SHELL_WAKE_EVENT_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        if let Ok(evt) = unsafe { OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(wide.as_ptr())) } {
            unsafe {
                let _ = SetEvent(evt);
                let _ = CloseHandle(evt);
            }
        }
    }
}
