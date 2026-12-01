pub mod emergency_restore;
pub mod exclusion_rules;
pub mod security_acl;
pub mod shm_contract;

#[cfg(test)]
mod tests_ipc;

pub use shm_contract::{
    read_utf16_fixed, write_utf16_fixed, HookExclusionSlot, WinThemeHookMap,
    WinThemeShellState, HOOK_MAP_MAPPING_NAME, MAX_EXCLUSION_SLOTS, SHELL_STATE_MAPPING_NAME,
    WIN_THEME_HOOK_MAGIC, WIN_THEME_HOOK_VERSION, WIN_THEME_SHELL_MAGIC, WIN_THEME_SHELL_VERSION,
};
