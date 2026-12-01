pub mod custom_theme_store;
pub mod schema_migration;
pub mod shell_store;
pub mod theme_pack_exporter;

#[cfg(test)]
mod tests_custom_theme_store;
#[cfg(test)]
mod tests_shell_store;

pub use custom_theme_store::CustomThemeStore;
pub use schema_migration::{
    default_wintheme_data_dir, ensure_storage_schema_ready, open_sqlite_connection, SCHEMA_VERSION,
};
pub use theme_pack_exporter::{build_windows_theme_ini, export_custom_theme_to_dir};
