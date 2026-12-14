use zmark_app::state::AppState;
use zmark_core::config::Preferences;
use zmark_core::document::Document;
use std::fs;
use tempfile::tempdir;

#[test]
fn test_app_state_set_line_height_persistence() {
    let dir = tempdir().expect("tempdir");
    let config_path = dir.path().join("config.toml");
    let mut state = AppState::new_with_preferences_at(
        Document::new_scratch(),
        Preferences::default(),
        config_path.clone(),
    );

    // Initial default is 1.6
    assert!((state.preferences.line_height - 1.6).abs() < f32::EPSILON);

    // Set valid line height 1.4
    state.set_line_height(1.4);
    assert!((state.preferences.line_height - 1.4).abs() < f32::EPSILON);

    // Read config from path and verify persistence
    let loaded = Preferences::load_from_path(&config_path).expect("failed to load preferences");
    assert!((loaded.line_height - 1.4).abs() < f32::EPSILON);

    // Out-of-range value 99.0 clamped to 1.6
    state.set_line_height(99.0);
    assert!((state.preferences.line_height - 1.6).abs() < f32::EPSILON);
    let loaded_clamped =
        Preferences::load_from_path(&config_path).expect("failed to load preferences");
    assert!((loaded_clamped.line_height - 1.6).abs() < f32::EPSILON);

    // NaN clamped to 1.6
    state.set_line_height(f32::NAN);
    assert!((state.preferences.line_height - 1.6).abs() < f32::EPSILON);
    let loaded_nan =
        Preferences::load_from_path(&config_path).expect("failed to load preferences");
    assert!((loaded_nan.line_height - 1.6).abs() < f32::EPSILON);
}

#[test]
fn test_backwards_compatibility_without_line_height() {
    let dir = tempdir().expect("tempdir");
    let config_path = dir.path().join("old_config.toml");
    let toml_str = "font_family = 'Monaco'\nfont_size = 14.0\nmax_column_width = 800.0\ntheme = 'dark'\npalette = 'default'\nlocale = 'auto'\ntab_size = 4\n";
    fs::write(&config_path, toml_str).expect("write old config");
    let pref: Preferences =
        Preferences::load_from_path(&config_path).expect("should deserialize");
    assert!((pref.line_height - 1.6).abs() < f32::EPSILON);
}
