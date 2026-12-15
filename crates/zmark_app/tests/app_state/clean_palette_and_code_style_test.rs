use gpui::rgb;
use zmark_app::theme::{ThemeColors, ALL_PALETTES};

#[gpui::test]
fn native_input_theme_tracks_every_palette_without_a_second_color_source(
    cx: &mut gpui::TestAppContext,
) {
    cx.add_empty_window().update(|window, cx| {
        zmark_app::theme::init_components(cx);
        for palette in ALL_PALETTES {
            for dark in [false, true] {
                let theme = ThemeColors::resolve(palette.id, dark);
                zmark_app::theme::sync_component_theme(&theme, 1.0, window, cx);
                let native = gpui_component::Theme::global(cx);
                assert_eq!(native.is_dark(), dark);
                assert_eq!(native.colors.foreground, theme.text_primary);
                assert_eq!(native.colors.caret, theme.text_primary.opacity(0.85));
                assert_eq!(native.colors.selection, theme.selection_bg());
                assert_eq!(native.colors.popover, theme.surface);
                assert_eq!(native.tokens.selection.color, theme.selection_bg());
                assert_eq!(native.tokens.foreground.color, theme.text_primary);
            }
        }
    });
}

/// Ticket E1: Clean Palette & Code Style Test Suite (ADR 0034)
///
/// Verifies:
/// 1. Default palette neutral colors (pure clean stone base, deep carbon text, crisp light code_bg).
/// 2. 8 palettes × 7 syntax tokens matrix (opacity, representative palette tokens match ADR 0034).
/// 3. Preview code syntax styling contract (InlineItem::Code uses syntax_inline_code, code block bold tag).

#[test]
fn test_default_palette_neutral_colors() {
    let light = ThemeColors::default_palette(false);
    assert_eq!(
        light.text_primary,
        rgb(0x2c2c2c).into(),
        "Default light text_primary must be #2c2c2c (neutral carbon)"
    );
    assert_eq!(
        light.code_bg,
        light.diagram_surface(),
        "Default light code shares the diagram canvas background"
    );
    assert_eq!(light.table_header_bg(), light.diagram_surface());
    assert_eq!(light.diagram_surface(), rgb(0xf5f4ee).into());
    let palette = light.diagram_palette();
    assert!(palette.node.r > palette.node.g && palette.node.g > palette.node.b);
    assert!(palette.label_bg.r >= palette.label_bg.g && palette.label_bg.g > palette.label_bg.b);
    assert_ne!(palette.label_bg, palette.edge);
    assert_ne!(
        palette.label_bg,
        zmark_core::mermaid::DiagramColor::rgb(0xf5, 0xf4, 0xee)
    );
    let sel_light = light.selection_bg();
    assert_eq!(
        sel_light,
        light.control_selection_bg(),
        "Default light selection_bg must match sidebar control_selection_bg"
    );
    assert_eq!(
        light.selection_text(),
        light.text_primary,
        "Default light selection_text must be text_primary"
    );

    let dark = ThemeColors::default_palette(true);
    assert_eq!(
        dark.syntax_inline_code,
        rgb(0xf3f1ed).into(),
        "Default dark syntax_inline_code must be #f3f1ed"
    );
}

#[test]
fn test_eight_palettes_six_syntax_tokens_matrix() {
    // Assert all 8 palettes across both light and dark modes have fully opaque syntax tokens
    for palette in ALL_PALETTES {
        for &is_dark in &[false, true] {
            let theme = ThemeColors::resolve(palette.id, is_dark);
            let tokens = [
                ("syntax_keyword", theme.syntax_keyword),
                ("syntax_attribute", theme.syntax_attribute),
                ("syntax_string", theme.syntax_string),
                ("syntax_number", theme.syntax_number),
                ("syntax_comment", theme.syntax_comment),
                ("syntax_code", theme.syntax_code),
                ("syntax_inline_code", theme.syntax_inline_code),
                ("syntax_link", theme.syntax_link),
            ];

            for (token_name, token_color) in tokens {
                assert_eq!(
                    token_color.a, 1.0,
                    "Palette '{}' (is_dark={}) token '{}' must be fully opaque (a == 1.0)",
                    palette.id, is_dark, token_name
                );
            }
        }
    }

    // Specifically verify representative palette values from Phase I (I2) warm palette:

    // 1. default light
    let def_light = ThemeColors::resolve("default", false);
    assert_eq!(
        def_light.syntax_keyword,
        rgb(0xa43f3f).into(),
        "default light syntax_keyword"
    );
    assert_eq!(
        def_light.syntax_attribute,
        rgb(0x4a6785).into(),
        "default light syntax_attribute"
    );
    assert_eq!(
        def_light.syntax_string,
        rgb(0x4f6f52).into(),
        "default light syntax_string"
    );
    assert_eq!(
        def_light.syntax_number,
        rgb(0x8a5a2b).into(),
        "default light syntax_number"
    );
    assert_eq!(
        def_light.syntax_comment,
        rgb(0x5e6873).into(),
        "default light syntax_comment"
    );
    assert_eq!(
        def_light.syntax_inline_code,
        rgb(0x2c2c2c).into(),
        "default light syntax_inline_code"
    );
    assert_eq!(
        def_light.syntax_link,
        rgb(0x326f69).into(),
        "default light syntax_link"
    );
    assert_eq!(
        def_light.syntax_bullet,
        rgb(0x8c8c8c).into(),
        "default light syntax_bullet"
    );

    // 2. default dark
    let def_dark = ThemeColors::resolve("default", true);
    assert_eq!(
        def_dark.syntax_keyword,
        rgb(0xe28c8c).into(),
        "default dark syntax_keyword"
    );
    assert_eq!(
        def_dark.syntax_attribute,
        rgb(0x9bb7d4).into(),
        "default dark syntax_attribute"
    );
    assert_eq!(
        def_dark.syntax_string,
        rgb(0xa8c79a).into(),
        "default dark syntax_string"
    );
    assert_eq!(
        def_dark.syntax_number,
        rgb(0xe0b080).into(),
        "default dark syntax_number"
    );
    assert_eq!(
        def_dark.syntax_comment,
        rgb(0x949494).into(),
        "default dark syntax_comment"
    );
    assert_eq!(
        def_dark.syntax_inline_code,
        rgb(0xf3f1ed).into(),
        "default dark syntax_inline_code"
    );
    assert_eq!(
        def_dark.syntax_link,
        rgb(0x6fb3aa).into(),
        "default dark syntax_link"
    );
    assert_eq!(
        def_dark.syntax_bullet,
        rgb(0x8c8c8c).into(),
        "default dark syntax_bullet"
    );

    // 3. github light
    let gh_light = ThemeColors::resolve("github", false);
    assert_eq!(
        gh_light.syntax_keyword,
        rgb(0xcf222e).into(),
        "github light syntax_keyword"
    );
    assert_eq!(
        gh_light.syntax_attribute,
        rgb(0x0550ae).into(),
        "github light syntax_attribute"
    );
    assert_eq!(
        gh_light.syntax_string,
        rgb(0x0a3069).into(),
        "github light syntax_string"
    );
    assert_eq!(
        gh_light.syntax_number,
        rgb(0x953800).into(),
        "github light syntax_number"
    );
    assert_eq!(
        gh_light.syntax_comment,
        rgb(0x57606a).into(),
        "github light syntax_comment"
    );
    assert_eq!(
        gh_light.syntax_inline_code,
        rgb(0x24292f).into(),
        "github light syntax_inline_code"
    );
    assert_eq!(
        gh_light.syntax_link,
        rgb(0x0969da).into(),
        "github light syntax_link"
    );

    // 4. nord dark
    let nord_dark = ThemeColors::resolve("nord", true);
    assert_eq!(
        nord_dark.syntax_keyword,
        rgb(0xcdabe1).into(),
        "nord dark syntax_keyword"
    );
    assert_eq!(
        nord_dark.syntax_attribute,
        rgb(0x88c0d0).into(),
        "nord dark syntax_attribute"
    );
    assert_eq!(
        nord_dark.syntax_string,
        rgb(0xbbe2a3).into(),
        "nord dark syntax_string"
    );
    assert_eq!(
        nord_dark.syntax_number,
        rgb(0xebcb8b).into(),
        "nord dark syntax_number"
    );
    assert_eq!(
        nord_dark.syntax_comment,
        rgb(0xb8c5db).into(),
        "nord dark syntax_comment"
    );
    assert_eq!(
        nord_dark.syntax_inline_code,
        rgb(0xeceff4).into(),
        "nord dark syntax_inline_code"
    );
    assert_eq!(
        nord_dark.syntax_link,
        rgb(0x88c0d0).into(),
        "nord dark syntax_link"
    );

    // 5. macos light
    let macos_light = ThemeColors::resolve("macos", false);
    assert_eq!(
        macos_light.syntax_keyword,
        rgb(0x7b1fa2).into(),
        "macos light syntax_keyword"
    );
    assert_eq!(
        macos_light.syntax_attribute,
        rgb(0x00695c).into(),
        "macos light syntax_attribute"
    );
    assert_eq!(
        macos_light.syntax_string,
        rgb(0x1b5e20).into(),
        "macos light syntax_string"
    );
    assert_eq!(
        macos_light.syntax_number,
        rgb(0xbf360c).into(),
        "macos light syntax_number"
    );
    assert_eq!(
        macos_light.syntax_inline_code,
        rgb(0x1c1c1e).into(),
        "macos light syntax_inline_code"
    );

    // 6. claude light
    let claude_light = ThemeColors::resolve("claude", false);
    assert_eq!(
        claude_light.syntax_keyword,
        rgb(0x7d56b3).into(),
        "claude light syntax_keyword"
    );
    assert_eq!(
        claude_light.syntax_attribute,
        rgb(0x596a88).into(),
        "claude light syntax_attribute"
    );
    assert_eq!(
        claude_light.syntax_string,
        rgb(0x8a6b12).into(),
        "claude light syntax_string"
    );
    assert_eq!(
        claude_light.syntax_number,
        rgb(0x995b2b).into(),
        "claude light syntax_number"
    );
    assert_eq!(
        claude_light.syntax_comment,
        rgb(0x676d65).into(),
        "claude light syntax_comment"
    );
    assert_eq!(
        claude_light.syntax_inline_code,
        rgb(0x292524).into(),
        "claude light syntax_inline_code"
    );

    // 7. tokyo-night dark
    let tokyo_dark = ThemeColors::resolve("tokyo-night", true);
    assert_eq!(
        tokyo_dark.syntax_keyword,
        rgb(0xbb9af7).into(),
        "tokyo-night dark syntax_keyword"
    );
    assert_eq!(
        tokyo_dark.syntax_attribute,
        rgb(0x7dcfff).into(),
        "tokyo-night dark syntax_attribute"
    );
    assert_eq!(
        tokyo_dark.syntax_string,
        rgb(0x9ece6a).into(),
        "tokyo-night dark syntax_string"
    );
    assert_eq!(
        tokyo_dark.syntax_number,
        rgb(0xff9e64).into(),
        "tokyo-night dark syntax_number"
    );
    assert_eq!(
        tokyo_dark.syntax_inline_code,
        rgb(0xc0caf5).into(),
        "tokyo-night dark syntax_inline_code"
    );

    // 8. solarized light
    let solarized_light = ThemeColors::resolve("solarized", false);
    assert_eq!(
        solarized_light.syntax_keyword,
        rgb(0x586e00).into(),
        "solarized light syntax_keyword"
    );
    assert_eq!(
        solarized_light.syntax_attribute,
        rgb(0x1a6b63).into(),
        "solarized light syntax_attribute"
    );
    assert_eq!(
        solarized_light.syntax_string,
        rgb(0x19665f).into(),
        "solarized light syntax_string"
    );
    assert_eq!(
        solarized_light.syntax_number,
        rgb(0xb53900).into(),
        "solarized light syntax_number"
    );
    assert_eq!(
        solarized_light.syntax_inline_code,
        rgb(0x073642).into(),
        "solarized light syntax_inline_code"
    );

    // 9. one-dark dark
    let one_dark = ThemeColors::resolve("one-dark", true);
    assert_eq!(
        one_dark.syntax_keyword,
        rgb(0xc678dd).into(),
        "one-dark dark syntax_keyword"
    );
    assert_eq!(
        one_dark.syntax_attribute,
        rgb(0x61afef).into(),
        "one-dark dark syntax_attribute"
    );
    assert_eq!(
        one_dark.syntax_string,
        rgb(0x98c379).into(),
        "one-dark dark syntax_string"
    );
    assert_eq!(
        one_dark.syntax_number,
        rgb(0xd19a66).into(),
        "one-dark dark syntax_number"
    );
    assert_eq!(
        one_dark.syntax_inline_code,
        rgb(0xabb2bf).into(),
        "one-dark dark syntax_inline_code"
    );

    // Plain/code-block text role exact values across all palettes and modes.
    // Contrast against code_bg is covered by
    // test_all_palettes_all_syntax_tokens_contrast_ratio.
    assert_eq!(
        ThemeColors::resolve("default", false).syntax_code,
        rgb(0x3e4a56).into()
    );
    assert_eq!(
        ThemeColors::resolve("default", true).syntax_code,
        rgb(0xd8d4cc).into()
    );
    assert_eq!(
        ThemeColors::resolve("claude", false).syntax_code,
        rgb(0x6b4e1b).into()
    );
    assert_eq!(
        ThemeColors::resolve("claude", true).syntax_code,
        rgb(0xe5b567).into()
    );
    assert_eq!(
        ThemeColors::resolve("macos", false).syntax_code,
        rgb(0x1b4d89).into()
    );
    assert_eq!(
        ThemeColors::resolve("macos", true).syntax_code,
        rgb(0x70b0ff).into()
    );
    assert_eq!(
        ThemeColors::resolve("tokyo-night", false).syntax_code,
        rgb(0x2e4374).into()
    );
    assert_eq!(
        ThemeColors::resolve("tokyo-night", true).syntax_code,
        rgb(0x8ba4e8).into()
    );
    assert_eq!(
        ThemeColors::resolve("nord", false).syntax_code,
        rgb(0x3b5373).into()
    );
    assert_eq!(
        ThemeColors::resolve("nord", true).syntax_code,
        rgb(0x98c4d8).into()
    );
    assert_eq!(
        ThemeColors::resolve("github", false).syntax_code,
        rgb(0x24292f).into()
    );
    assert_eq!(
        ThemeColors::resolve("github", true).syntax_code,
        rgb(0xd0d7de).into()
    );
    assert_eq!(
        ThemeColors::resolve("solarized", false).syntax_code,
        rgb(0x475b62).into()
    );
    assert_eq!(
        ThemeColors::resolve("solarized", true).syntax_code,
        rgb(0x93a1a1).into()
    );
    assert_eq!(
        ThemeColors::resolve("one-dark", false).syntax_code,
        rgb(0x383a42).into()
    );
    assert_eq!(
        ThemeColors::resolve("one-dark", true).syntax_code,
        rgb(0xabb2bf).into()
    );
}

#[test]
fn test_ticket_g0_selection_tokens() {
    for palette in ALL_PALETTES {
        for &is_dark in &[false, true] {
            let theme = ThemeColors::resolve(palette.id, is_dark);
            let sel_bg = theme.selection_bg();
            let hov_bg = theme.hover_bg();
            let sel_txt = theme.selection_text();

            if palette.id == "default" {
                assert_eq!(
                    sel_bg,
                    theme.control_selection_bg(),
                    "selection_bg must match sidebar control_selection_bg for default (is_dark={})",
                    is_dark
                );
            } else {
                assert!(
                    (sel_bg.h - theme.accent.h).abs() < 1e-4,
                    "selection_bg must track palette accent hue for {} (is_dark={}), got {} vs {}",
                    palette.id,
                    is_dark,
                    sel_bg.h * 360.0,
                    theme.accent.h * 360.0
                );
                assert!(
                    sel_bg.s >= 0.20,
                    "selection_bg must keep visible saturation >= 0.20 for {} (is_dark={}), got {}",
                    palette.id,
                    is_dark,
                    sel_bg.s
                );
                assert!(
                    sel_bg.a >= 0.20 && sel_bg.a <= 0.40,
                    "selection_bg opacity out of range for {} (is_dark={}), got {}",
                    palette.id,
                    is_dark,
                    sel_bg.a
                );
            }
            assert_eq!(
                hov_bg,
                theme.text_primary.opacity(0.04),
                "hover_bg must derive text_primary.opacity(0.04) for {} (is_dark={})",
                palette.id,
                is_dark
            );
            let control_text = if palette.id == "solarized" {
                gpui::rgb(if is_dark { 0xeee8d5 } else { 0x073642 }).into()
            } else {
                theme.text_primary
            };
            assert_eq!(
                sel_txt, control_text,
                "control text follows palette contrast for {}",
                palette.id
            );
        }
    }
}

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn wcag_contrast(l1: f64, l2: f64) -> f64 {
    let lighter = l1.max(l2);
    let darker = l1.min(l2);
    (lighter + 0.05) / (darker + 0.05)
}

fn hsla_luminance(c: gpui::Hsla) -> f64 {
    let rgba = c.to_rgb();
    let r_lin = srgb_to_linear(rgba.r as f64);
    let g_lin = srgb_to_linear(rgba.g as f64);
    let b_lin = srgb_to_linear(rgba.b as f64);
    0.2126 * r_lin + 0.7152 * g_lin + 0.0722 * b_lin
}

#[test]
fn test_eight_palettes_text_primary_bg_contrast_ratio() {
    for palette in ALL_PALETTES {
        for &is_dark in &[false, true] {
            let theme = ThemeColors::resolve(palette.id, is_dark);
            let text_lum = hsla_luminance(theme.text_primary);
            let bg_lum = hsla_luminance(theme.bg);
            let cr = wcag_contrast(text_lum, bg_lum);
            assert!(
                cr >= 4.5,
                "Palette '{}' (is_dark={}) text_primary vs bg contrast ratio must be >= 4.5:1, got {:.2}",
                palette.id, is_dark, cr
            );
        }
    }
}

#[test]
fn test_all_palettes_all_syntax_tokens_contrast_ratio() {
    use zmark_core::syntax::SyntaxRole;

    let roles = [
        SyntaxRole::Plain,
        SyntaxRole::Keyword,
        SyntaxRole::Function,
        SyntaxRole::Attribute,
        SyntaxRole::String,
        SyntaxRole::Number,
        SyntaxRole::Comment,
    ];

    let mut failures = Vec::new();

    for palette in ALL_PALETTES {
        for &is_dark in &[false, true] {
            let theme = ThemeColors::resolve(palette.id, is_dark);
            let bg_lum = hsla_luminance(theme.code_bg);

            for role in roles {
                let fg_color = theme.syntax_color_for_role(role);
                let fg_lum = hsla_luminance(fg_color);
                let cr = wcag_contrast(fg_lum, bg_lum);
                if cr < 4.5 {
                    failures.push(format!(
                        "Palette '{}' (is_dark={}) role '{:?}' vs code_bg contrast ratio was {:.2} < 4.5",
                        palette.id, is_dark, role, cr
                    ));
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "Contrast ratio failures:\n{}",
        failures.join("\n")
    );
}

#[test]
fn test_default_reading_contrast_and_structural_tokens() {
    let light = ThemeColors::resolve("default", false);
    let comment_lum = hsla_luminance(light.syntax_comment);
    let code_bg_lum = hsla_luminance(light.code_bg);
    let comment_cr = wcag_contrast(comment_lum, code_bg_lum);
    assert!(
        comment_cr >= 4.5,
        "syntax_comment on code_bg must be >= 4.5:1, got {comment_cr:.2}"
    );

    let paper = light.reading_surface();
    assert!(contrast(light.syntax_link, over(light.table_header_bg(), paper)) >= 4.5);
    for background in [
        paper,
        light.bg,
        light.code_bg,
        light.control_selection_bg(),
        over(light.segmented_track_bg(), light.bg),
    ] {
        assert!(contrast(light.text_muted, background) >= 4.5);
    }
    let quote = over(light.blockquote_bg(), paper);
    assert!(contrast(over(light.blockquote_border(), quote), quote) >= 3.0);
    let line_contrast = |line| contrast(over(line, paper), paper);
    assert!(contrast(light.text_primary, light.table_header_bg()) >= 4.5);
    assert!(line_contrast(light.blockquote_bg()) > line_contrast(light.table_header_bg()));
    assert!(line_contrast(light.table_row_border()) >= 1.3);
    assert!(line_contrast(light.heading_rule()) > line_contrast(light.table_row_border()));
    assert!(line_contrast(light.table_border()) > line_contrast(light.heading_rule()));
}

fn relative_luminance(color: gpui::Hsla) -> f32 {
    let rgb = color.to_rgb();
    let lin = |c: f32| {
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b)
}

#[test]
fn diagram_and_gutter_contrast_follow_the_document_palette() {
    for id in ALL_PALETTES
        .iter()
        .map(|palette| palette.id)
        .chain(["custom"])
    {
        for dark in [false, true] {
            let mut theme = ThemeColors::resolve(id, dark);
            if id == "custom" {
                theme.accent = theme.surface;
                theme.text_muted = theme.surface;
            }
            let p = theme.diagram_palette();
            let edge = p.edge.luminance();
            for bg in [p.group.luminance(), hsla_luminance(theme.diagram_surface())] {
                assert!(wcag_contrast(edge, bg) >= 3.0, "{id} dark={dark}: edge");
            }
            let canvas_lum = hsla_luminance(theme.diagram_surface());
            assert!(
                p.label_bg.luminance() >= canvas_lum && p.node.luminance() > canvas_lum * 0.9,
                "{id} dark={dark}: lifted"
            );
            assert!(
                wcag_contrast(p.label_text.luminance(), p.label_bg.luminance()) >= 4.5,
                "{id} dark={dark}: caption"
            );
            let (inactive, active) = theme.editor_gutter_colors();
            for fg in [inactive, active] {
                assert!(
                    contrast(fg, theme.reading_surface()) >= 4.5,
                    "{id} dark={dark}: gutter"
                );
            }
        }
    }
}

fn over(fg: gpui::Hsla, bg: gpui::Hsla) -> gpui::Hsla {
    let (f, b) = (fg.to_rgb(), bg.to_rgb());
    let mix = |x: f32, y: f32| x * fg.a + y * (1.0 - fg.a);
    gpui::Rgba {
        r: mix(f.r, b.r),
        g: mix(f.g, b.g),
        b: mix(f.b, b.b),
        a: 1.0,
    }
    .into()
}

fn contrast(a: gpui::Hsla, b: gpui::Hsla) -> f32 {
    let (x, y) = (relative_luminance(a), relative_luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn controls_follow_each_palette_while_native_text_selection_is_preserved() {
    for palette in ALL_PALETTES {
        for dark in [false, true] {
            let mut theme = ThemeColors::resolve(palette.id, dark);
            let control = theme.control_selection_bg();
            let native = gpui::rgb(0x91baff).into();
            theme.native_selection = Some((true, native, gpui::white()));
            assert_eq!(
                theme.selection_bg(),
                native,
                "native text selection stays native"
            );
            assert_eq!(theme.text_selection_foreground(), gpui::white());
            theme.use_system_selection = false;
            assert_eq!(
                theme.selection_bg(),
                theme.theme_selection_bg(),
                "theme mode overrides native selection"
            );
            assert_eq!(theme.text_selection_foreground(), theme.text_primary);
            theme.use_system_selection = true;
            assert_eq!(
                theme.control_selection_bg(),
                control,
                "control selection is independent of system selection"
            );
            assert_eq!(control.a, 1.0);
            assert!(
                contrast(theme.selection_text(), control) >= 4.5,
                "{} dark={dark}: control text needs 4.5:1",
                palette.id
            );
            assert!(
                contrast(theme.segmented_thumb_text(), theme.segmented_thumb_bg()) >= 4.5,
                "{} dark={dark}: segmented control text needs 4.5:1",
                palette.id
            );
            let active_distance = contrast(control, theme.surface);
            let hover_distance = contrast(over(theme.hover_bg(), theme.surface), theme.surface);
            assert!(
                active_distance > hover_distance,
                "{} dark={dark}: selected control must differ from hover",
                palette.id
            );
        }
    }
}

#[test]
fn light_selection_is_distinct_from_hover_and_keeps_body_readable() {
    let mut failures = Vec::new();
    for palette in ALL_PALETTES {
        let theme = ThemeColors::resolve(palette.id, false);
        for (name, base) in [
            ("bg", theme.bg),
            ("surface", theme.surface),
            ("code_bg", theme.code_bg),
        ] {
            let selected = over(theme.selection_bg(), base);
            let visible = contrast(selected, base);
            let hover = contrast(over(theme.hover_bg(), base), base);
            let readable = contrast(theme.text_primary, selected);
            let min_visible = if palette.id == "default" { 1.10 } else { 1.3 };
            if visible < min_visible || visible <= hover || readable < 3.0 {
                failures.push(format!(
                    "{} {name}: selection={visible:.2}, hover={hover:.2}, body={readable:.2}",
                    palette.id
                ));
            }
        }
        let track = over(theme.segmented_track_bg(), theme.bg);
        let thumb = over(theme.segmented_thumb_bg(), track);
        // The thumb is a white card on a grey track, so only its text must stay readable.
        let readable = contrast(theme.segmented_thumb_text(), thumb);
        if readable < 4.0 {
            failures.push(format!("{} settings thumb: body={readable:.2}", palette.id));
        }
    }
    assert!(
        failures.is_empty(),
        "Light selection failures:\n{}",
        failures.join("\n")
    );
}

#[test]
fn light_selection_reports_each_preserved_syntax_role() {
    use zmark_core::syntax::SyntaxRole;
    for palette in ALL_PALETTES {
        let theme = ThemeColors::resolve(palette.id, false);
        for (name, base) in [("surface", theme.surface), ("code_bg", theme.code_bg)] {
            let selected = over(theme.selection_bg(), base);
            for role in [
                SyntaxRole::Plain,
                SyntaxRole::Keyword,
                SyntaxRole::Function,
                SyntaxRole::Attribute,
                SyntaxRole::String,
                SyntaxRole::Number,
                SyntaxRole::Comment,
            ] {
                let ratio = contrast(theme.syntax_color_for_role(role), selected);
                eprintln!(
                    "SYNTAX_SELECTION {} {name} {role:?}: {ratio:.2}:1",
                    palette.id
                );
                assert!(
                    ratio.is_finite() && ratio > 1.0,
                    "{} {name} {role:?} must not disappear",
                    palette.id
                );
            }
        }
    }
}

#[test]
fn dark_selection_is_visible_and_keeps_text_readable_in_every_palette() {
    for id in [
        "default",
        "claude",
        "macos",
        "tokyo-night",
        "nord",
        "github",
        "solarized",
        "one-dark",
    ] {
        let theme = ThemeColors::resolve(id, true);
        let selected = over(theme.selection_bg(), theme.surface);
        let visible = contrast(selected, theme.surface);
        let readable = contrast(over(theme.text_primary, selected), selected);
        assert!(
            visible >= 1.45,
            "{id}: selection vs surface {visible:.2} is too faint"
        );
        assert!(
            readable >= 2.5,
            "{id}: text on selection {readable:.2} is unreadable"
        );
    }
}
