use crate::domain::settings_models::SupportedLanguage;

use super::tray_service::labels_for_language;

#[test]
fn provides_vietnamese_and_english_tray_context_menu_labels() {
    let vi = labels_for_language(SupportedLanguage::Vi);
    assert_eq!(vi.open, "Mở WinTheme");
    assert_eq!(vi.check_update, "Kiểm tra cập nhật...");
    assert_eq!(vi.switch_light, "Chế độ Sáng");
    assert_eq!(vi.switch_dark, "Chế độ Tối");
    assert_eq!(vi.quit, "Thoát");
    assert!(vi.tooltip.contains("WinTheme"));

    let en = labels_for_language(SupportedLanguage::En);
    assert_eq!(en.open, "Open WinTheme");
    assert_eq!(en.check_update, "Check for Updates...");
    assert_eq!(en.switch_light, "Light Mode");
    assert_eq!(en.switch_dark, "Dark Mode");
    assert_eq!(en.quit, "Quit");
    assert!(en.tooltip.contains("Theme Manager"));
}
