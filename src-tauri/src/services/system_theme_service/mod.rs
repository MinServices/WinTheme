pub mod theme_ini_parser;
pub mod theme_scanner;

#[cfg(test)]
mod tests_theme_ini_parser;

pub use theme_ini_parser::{
    decode_theme_file_bytes, expand_windows_env_vars, parse_colorization_dword_to_hex,
    parse_theme_ini_content, resolve_indirect_display_name, validate_safe_file_path,
};
pub use theme_scanner::scan_windows_themes;
