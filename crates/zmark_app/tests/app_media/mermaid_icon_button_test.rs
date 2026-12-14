use zmark_app::assets::AppAssets;
use zmark_core::i18n::{get_strings, SupportedLocale};
use gpui::AssetSource;

/// Verify maximize.svg asset is registered, loadable, and contains valid SVG tags.
#[test]
fn test_maximize_icon_asset_registration() {
    let assets = AppAssets;

    // List assets via AppAssets.list("")
    let list = assets.list("").expect("AppAssets::list should succeed");
    let has_maximize = list.iter().any(|p| p.as_ref() == "icons/maximize.svg");
    assert!(
        has_maximize,
        "AppAssets.list(\"\") must contain 'icons/maximize.svg'"
    );

    // Load maximize.svg
    let loaded = assets
        .load("icons/maximize.svg")
        .expect("AppAssets::load should succeed");
    assert!(
        loaded.is_some(),
        "AppAssets.load(\"icons/maximize.svg\") returned None"
    );

    let bytes = loaded.unwrap();
    assert!(
        !bytes.is_empty(),
        "icons/maximize.svg bytes must not be empty"
    );

    // Verify SVG content
    let svg_text = std::str::from_utf8(&bytes).expect("maximize.svg must be valid UTF-8");
    assert!(
        svg_text.contains("xmlns=\"http://www.w3.org/2000/svg\""),
        "maximize.svg must contain XML namespace attribute"
    );
    assert!(
        svg_text.contains("<svg") && svg_text.contains("<path"),
        "maximize.svg must contain valid <svg> and <path> elements"
    );
}

/// Test 3: Verify all 10 locales have non-empty, emoji-free mermaid_zoom_hint.
#[test]
fn test_mermaid_zoom_hint_i18n() {
    let locales = [
        SupportedLocale::ZhCn,
        SupportedLocale::ZhTw,
        SupportedLocale::En,
        SupportedLocale::Ja,
        SupportedLocale::Ko,
        SupportedLocale::Fr,
        SupportedLocale::De,
        SupportedLocale::Es,
        SupportedLocale::Ru,
        SupportedLocale::Pt,
    ];

    for locale in locales {
        let strings = get_strings(locale);
        let hint = strings.mermaid_zoom_hint;

        // 1. Assert non-empty
        assert!(
            !hint.trim().is_empty(),
            "mermaid_zoom_hint must not be empty for locale {:?}",
            locale
        );

        // 2. Assert contains no emoji
        assert!(
            !hint.contains('🔍'),
            "mermaid_zoom_hint for locale {:?} must not contain '🔍'",
            locale
        );
        for ch in hint.chars() {
            assert!(
                ch < '\u{1F300}' || ch > '\u{1F9FF}',
                "mermaid_zoom_hint for locale {:?} contains emoji '{}': {}",
                locale,
                ch,
                hint
            );
        }

        // 3. Specific assert for ZhCn
        if locale == SupportedLocale::ZhCn {
            assert_eq!(
                hint, "点击放大查看流程图",
                "SupportedLocale::ZhCn mermaid_zoom_hint must equal '点击放大查看流程图'"
            );
        }
    }
}
