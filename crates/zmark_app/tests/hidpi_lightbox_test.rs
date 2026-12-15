use gpui::{ImgResourceLoader, Resource, TestAppContext};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use zmark_app::state::AppState;
use zmark_app::views::lightbox::{
    release_lightbox_image, LightboxState, TEST_DROP_IMAGE_COUNT, TEST_RELEASE_CALL_COUNT,
};
use zmark_app::views::workspace::{resolve_lightbox_svg_path, WorkspaceView};
use zmark_core::mermaid::{
    apply_texture_pixel_budget, calculate_hidpi_dimensions, GPUI_SVG_DECODER_SCALE,
};

static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn test_hidpi_dimensions_multi_scale() {
    let scales = [1.0f32, 1.25f32, 1.5f32, 2.0f32, 3.0f32];
    for &scale in &scales {
        let (w, h) = calculate_hidpi_dimensions(1200.0, 800.0, scale);
        let physical_w = w * GPUI_SVG_DECODER_SCALE;
        let physical_h = h * GPUI_SVG_DECODER_SCALE;
        assert!(
            physical_w * physical_h <= 16_000_000.0 + 1e-4,
            "16MP budget exceeded at scale {}: {}x{} = {}",
            scale,
            physical_w,
            physical_h,
            physical_w * physical_h
        );
        assert!(
            physical_w <= 4000.0 + 1e-4 && physical_h <= 4000.0 + 1e-4,
            "max side <= 4000 exceeded at scale {}",
            scale
        );
    }

    // Negative / zero scale factor fallback (<= 0 -> 1.0)
    let (w_neg, h_neg) = calculate_hidpi_dimensions(1000.0, 600.0, -2.0);
    let (w_zero, h_zero) = calculate_hidpi_dimensions(1000.0, 600.0, 0.0);
    let (w_1, h_1) = calculate_hidpi_dimensions(1000.0, 600.0, 1.0);
    assert_eq!((w_neg, h_neg), (w_1, h_1));
    assert_eq!((w_zero, h_zero), (w_1, h_1));

    // Extreme input (10000x8000) constrained to <= 16MP and max side 4000
    let (ext_w, ext_h) = calculate_hidpi_dimensions(10000.0, 8000.0, 2.0);
    let phys_w = ext_w * GPUI_SVG_DECODER_SCALE;
    let phys_h = ext_h * GPUI_SVG_DECODER_SCALE;
    assert!(phys_w * phys_h <= 16_000_000.0 + 1e-4);
    assert!(phys_w <= 4000.0 + 1e-4);
    assert!(phys_h <= 4000.0 + 1e-4);
}

#[test]
fn test_apply_texture_pixel_budget_edge_cases() {
    // a) width="100%" and height="100%"
    let svg_percent = r#"<svg width="100%" height="100%" viewBox="0 0 1000 600"><circle cx="10" cy="10" r="5"/></svg>"#;
    let res_pct = apply_texture_pixel_budget(svg_percent, 1600.0, 960.0);
    assert!(res_pct.contains(r#"width="1600.00""#));
    assert!(res_pct.contains(r#"height="960.00""#));
    assert!(res_pct.contains(r#"viewBox="0 0 1000 600""#));
    assert!(!res_pct.contains("100%"));

    // b) missing width/height
    let svg_no_wh =
        r#"<svg viewBox="0 0 800 500"><rect x="0" y="0" width="100" height="50"/></svg>"#;
    let res_no_wh = apply_texture_pixel_budget(svg_no_wh, 1200.0, 750.0);
    assert!(res_no_wh.contains(r#"width="1200.00""#));
    assert!(res_no_wh.contains(r#"height="750.00""#));
    assert!(res_no_wh.contains(r#"viewBox="0 0 800 500""#));

    // c) only viewBox
    let svg_only_vb =
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 480"><path d="M0,0"/></svg>"#;
    let res_only_vb = apply_texture_pixel_budget(svg_only_vb, 960.0, 720.0);
    assert!(res_only_vb.contains(r#"width="960.00""#));
    assert!(res_only_vb.contains(r#"height="720.00""#));
    assert!(res_only_vb.contains(r#"viewBox="0 0 640 480""#));
}

#[test]
fn test_open_lightbox_uses_same_is_dark_variant_as_preview() {
    let code_hash: u64 = 0xa1b2c3d4e5f60718;
    let temp_dir = std::env::temp_dir().join("zmark_test_is_dark_match");
    let _ = std::fs::create_dir_all(&temp_dir);

    let light_svg_path = temp_dir.join(format!("{:016x}_light.svg", code_hash));
    let dark_svg_path = temp_dir.join(format!("{:016x}_dark.svg", code_hash));

    std::fs::write(
        &light_svg_path,
        r##"<svg id="preview_light"><rect fill="#ffffff"/></svg>"##,
    )
    .unwrap();
    std::fs::write(
        &dark_svg_path,
        r##"<svg id="preview_dark"><rect fill="#1e1e1e"/></svg>"##,
    )
    .unwrap();

    // 1. Dark mode active: even when called with light_svg_path, resolving must return the dark variant
    use zmark_core::mermaid::DiagramStyle;
    let dark = DiagramStyle::Workspace(
        zmark_app::theme::ThemeColors::default_palette(true).diagram_palette(),
    );
    let light = DiagramStyle::Workspace(
        zmark_app::theme::ThemeColors::default_palette(false).diagram_palette(),
    );
    let current_svg = temp_dir.join("zmark-diagram-preview.svg");
    assert_eq!(
        resolve_lightbox_svg_path(
            &current_svg,
            code_hash,
            DiagramStyle::Mermaid { dark: true }
        ),
        current_svg
    );
    let resolved_dark = resolve_lightbox_svg_path(&light_svg_path, code_hash, dark);
    assert_eq!(resolved_dark, dark_svg_path);
    let resolved_dark_content = std::fs::read_to_string(&resolved_dark).unwrap();
    assert!(resolved_dark_content.contains("preview_dark"));
    assert!(!resolved_dark_content.contains("preview_light"));

    // 2. Light mode active: even when called with dark_svg_path, resolving must return the light variant
    let resolved_light = resolve_lightbox_svg_path(&dark_svg_path, code_hash, light);
    assert_eq!(resolved_light, light_svg_path);
    let resolved_light_content = std::fs::read_to_string(&resolved_light).unwrap();
    assert!(resolved_light_content.contains("preview_light"));
    assert!(!resolved_light_content.contains("preview_dark"));

    // 3. Fallback when matching variant does not exist on disk: retains original svg_path safely
    let non_existent_hash: u64 = 0x9999999999999999;
    let fallback_path = temp_dir.join(format!("{:016x}_custom.svg", non_existent_hash));
    let resolved_fallback = resolve_lightbox_svg_path(&fallback_path, non_existent_hash, dark);
    assert_eq!(resolved_fallback, fallback_path);

    // Clean up
    let _ = std::fs::remove_file(light_svg_path);
    let _ = std::fs::remove_file(dark_svg_path);
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_lightbox_state_lifecycle_and_image_release() {
    let mut state = LightboxState::new();
    assert!(!state.is_open);
    assert_eq!(state.svg_path, None);

    state.close();
    assert!(!state.is_open);

    let svg_path = PathBuf::from("/tmp/original.svg");
    state.open(svg_path.clone(), 9999);
    assert!(state.is_open);
    assert_eq!(state.svg_path, Some(svg_path.clone()));
    assert_eq!(state.displayed_path(), Some(&svg_path));
    assert_eq!(state.code_hash, Some(9999));
    assert_eq!(state.zoom, 1.0);

    state.close();
    assert!(!state.is_open);
    assert_eq!(state.svg_path, None);
    assert_eq!(state.displayed_path(), None);
}

#[test]
fn test_document_swapped_and_open_paths_release_vram_safely() {
    let mut state = LightboxState::new();
    assert!(!state.is_open);

    let svg1 = PathBuf::from("/tmp/doc1_diagram.svg");
    state.open(svg1.clone(), 101);
    assert_eq!(state.svg_path, Some(svg1));

    let svg2 = PathBuf::from("/tmp/doc2_diagram.svg");
    state.open(svg2.clone(), 102);
    assert_eq!(state.svg_path, Some(svg2));
    assert_eq!(state.code_hash, Some(102));

    state.close();
    assert!(!state.is_open);
    assert_eq!(state.svg_path, None);
}

#[gpui::test]
async fn test_release_lightbox_image_texture_drop_and_asset_cache_behavior(
    cx: &mut TestAppContext,
) {
    let _lock = TEST_LOCK.lock().unwrap();
    let temp_dir = std::env::temp_dir().join("zmark_test_release_behavior");
    let _ = std::fs::create_dir_all(&temp_dir);
    let sample_svg1 = temp_dir.join("sample1.svg");
    let sample_svg2 = temp_dir.join("sample2.svg");
    std::fs::write(&sample_svg1, r#"<svg width="100" height="100" xmlns="http://www.w3.org/2000/svg"><rect width="100" height="100" fill="red"/></svg>"#).unwrap();
    std::fs::write(&sample_svg2, r#"<svg width="50" height="50" xmlns="http://www.w3.org/2000/svg"><circle cx="25" cy="25" r="20" fill="blue"/></svg>"#).unwrap();

    let p1 = sample_svg1.clone();
    struct TestPathView {
        path: PathBuf,
    }
    impl gpui::Render for TestPathView {
        fn render(
            &mut self,
            _window: &mut gpui::Window,
            _cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            gpui::img(self.path.clone())
        }
    }

    let (_view, cx) = cx.add_window_view(|_window, _cx| TestPathView { path: p1 });

    let initial_releases = TEST_RELEASE_CALL_COUNT.load(Ordering::SeqCst);
    let initial_drops = TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst);

    cx.update(|window, app| {
        let _ = window.draw(app);
    });
    cx.run_until_parked();

    cx.update(|window, app| {
        let _ = window.draw(app);
        let res1 = Resource::Path(Arc::from(sample_svg1.as_path()));
        let cached1 = window.get_asset::<ImgResourceLoader>(&res1, app);
        assert!(
            cached1.is_some(),
            "get_asset should return cached render image after paint"
        );

        // Negative control: sample_svg2 calls remove_asset -> does NOT drop texture via cx.drop_image
        let res2 = Resource::Path(Arc::from(sample_svg2.as_path()));
        let count_before_remove = TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst);
        app.remove_asset::<ImgResourceLoader>(&res2);
        assert_eq!(
            TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst),
            count_before_remove,
            "remove_asset alone must NOT trigger drop_image"
        );

        // Unified release function release_lightbox_image on sample_svg1:
        // Must call cx.drop_image AND remove_asset
        release_lightbox_image(&sample_svg1, window, app);

        assert_eq!(
            TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst),
            initial_drops + 1,
            "release_lightbox_image must call cx.drop_image"
        );
        assert_eq!(
            TEST_RELEASE_CALL_COUNT.load(Ordering::SeqCst),
            initial_releases + 1,
            "release_lightbox_image call count must increment"
        );
        // After release, asset cache is also cleared
        assert!(window.get_asset::<ImgResourceLoader>(&res1, app).is_none());
    });

    let _ = std::fs::remove_file(sample_svg1);
    let _ = std::fs::remove_file(sample_svg2);
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[gpui::test]
async fn test_workspace_lightbox_three_paths_release_vram_and_atlas(cx: &mut TestAppContext) {
    let _lock = TEST_LOCK.lock().unwrap();
    let (view, cx) = cx.add_window_view(|_window, cx| {
        let state = AppState::new_isolated(zmark_core::document::Document::new_scratch());
        WorkspaceView::new(state, cx)
    });

    let temp_dir = std::env::temp_dir().join("zmark_test_three_paths");
    let _ = std::fs::create_dir_all(&temp_dir);
    let sample_svg = temp_dir.join("sample.svg");
    std::fs::write(&sample_svg, r#"<svg width="200" height="150" viewBox="0 0 200 150"><circle cx="50" cy="50" r="40"/></svg>"#).unwrap();

    // Record window_handle on workspace
    cx.update(|window, app| {
        view.update(app, |ws, _cx| {
            ws.window_handle = Some(window.window_handle());
        });
    });

    let svg_res = Resource::Path(Arc::from(sample_svg.as_path()));

    // Path 1: close_lightbox
    let drops_before = TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst);

    cx.update(|window, app| {
        view.update(app, |ws, cx| {
            ws.open_lightbox(sample_svg.clone(), 1001, window, cx);
            cx.notify();
        });
        let _ = window.draw(app);
    });
    cx.run_until_parked();

    cx.update(|window, app| {
        let _ = window.draw(app);
        let sharp_img = view
            .read(app)
            .lightbox_sharp
            .as_ref()
            .map(|(img, _)| img.clone())
            .expect("lightbox_sharp must be rendered");
        assert!(window.has_image_atlas_entry(&sharp_img));
        assert!(
            window
                .get_asset::<ImgResourceLoader>(&svg_res, app)
                .is_none(),
            "SVG lightbox must not trigger duplicate ImgResourceLoader decode"
        );

        view.update(app, |ws, cx| {
            ws.close_lightbox(window, cx);
            cx.notify();
        });

        assert!(!view.read(app).lightbox.is_open);
        assert!(view.read(app).lightbox_sharp.is_none());
        assert_eq!(
            TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst),
            drops_before + 1
        );
        let _ = window.draw(app);
        assert!(!window.has_image_atlas_entry(&sharp_img));
    });

    // Path 2: open_lightbox replacement at top
    let drops_before = TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst);

    cx.update(|window, app| {
        view.update(app, |ws, cx| {
            ws.open_lightbox(sample_svg.clone(), 1002, window, cx);
            cx.notify();
        });
        let _ = window.draw(app);
    });
    cx.run_until_parked();

    cx.update(|window, app| {
        let _ = window.draw(app);
        let img2 = view
            .read(app)
            .lightbox_sharp
            .as_ref()
            .map(|(img, _)| img.clone())
            .expect("1002 sharp image must be rendered");
        assert!(window.has_image_atlas_entry(&img2));

        view.update(app, |ws, cx| {
            ws.open_lightbox(sample_svg.clone(), 1003, window, cx);
            cx.notify();
        });
        assert_eq!(
            TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst),
            drops_before + 1
        );
        let _ = window.draw(app);
        assert!(!window.has_image_atlas_entry(&img2));
    });
    cx.run_until_parked();

    // Path 3: on_document_swapped (with Some(window))
    let drops_before = TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst);

    cx.update(|window, app| {
        let _ = window.draw(app);
        let img3 = view
            .read(app)
            .lightbox_sharp
            .as_ref()
            .map(|(img, _)| img.clone())
            .expect("1003 sharp image must be rendered");
        assert!(window.has_image_atlas_entry(&img3));

        view.update(app, |ws, cx| {
            ws.on_document_swapped(Some(window), cx);
            cx.notify();
        });
        assert!(!view.read(app).lightbox.is_open);
        assert!(view.read(app).lightbox_sharp.is_none());
        assert_eq!(
            TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst),
            drops_before + 1
        );
        let _ = window.draw(app);
        assert!(!window.has_image_atlas_entry(&img3));
    });

    // Path 4: on_document_swapped (with None, using window_handle)
    let drops_before = TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst);

    cx.update(|window, app| {
        view.update(app, |ws, cx| {
            ws.open_lightbox(sample_svg.clone(), 1004, window, cx);
            cx.notify();
        });
        let _ = window.draw(app);
    });
    cx.run_until_parked();

    let img4 = cx.update(|window, app| {
        let _ = window.draw(app);
        let img4 = view
            .read(app)
            .lightbox_sharp
            .as_ref()
            .map(|(img, _)| img.clone())
            .expect("1004 sharp image must be rendered");
        assert!(window.has_image_atlas_entry(&img4));
        img4
    });

    // Simulate async prompt return: view.update on AppContext without holding window
    view.update(cx, |ws, cx| {
        ws.on_document_swapped(None, cx);
    });

    cx.update(|window, app| {
        assert!(!view.read(app).lightbox.is_open);
        assert!(view.read(app).lightbox_sharp.is_none());
        assert_eq!(
            TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst),
            drops_before + 1
        );
        let _ = window.draw(app);
        assert!(!window.has_image_atlas_entry(&img4));
    });

    let _ = std::fs::remove_file(sample_svg);
    let _ = std::fs::remove_dir_all(&temp_dir);
}
