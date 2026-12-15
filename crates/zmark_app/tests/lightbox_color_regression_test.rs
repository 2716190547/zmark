use gpui::{Asset, ImageAssetLoader, ImgResourceLoader, Resource, TestAppContext};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use zmark_app::state::AppState;
use zmark_app::views::lightbox::TEST_DROP_IMAGE_COUNT;
use zmark_app::views::workspace::WorkspaceView;

static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Retrieves the rendered image displayed by the lightbox.
fn retrieve_lightbox_render_image(ws: &WorkspaceView) -> Option<Arc<gpui::RenderImage>> {
    ws.lightbox_sharp.as_ref().map(|(img, _)| img.clone())
}

/// Helper to create a test SVG containing:
/// - Opaque purple `#9370db` (left half) -> BGRA [219, 112, 147, 255]
/// - Translucent `#ecf2dc` with opacity 0.6 (right half) -> BGRA [219, 241, 236, 153]
fn test_svg_content() -> &'static [u8] {
    br##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="4" viewBox="0 0 8 4"><rect width="4" height="4" fill="#9370db"/><rect x="4" width="4" height="4" fill="#ecf2dc" fill-opacity="0.6"/></svg>"##
}

/// Helper for light theme SVG:
/// - Opaque purple `#9370db` -> BGRA [219, 112, 147, 255]
fn light_svg_content() -> &'static [u8] {
    br##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="4" viewBox="0 0 8 4"><rect width="8" height="4" fill="#9370db"/></svg>"##
}

/// Helper for dark theme SVG:
/// - Opaque coral `#ff7f50` -> BGRA [80, 127, 255, 255] (R=255, G=127, B=80)
fn dark_svg_content() -> &'static [u8] {
    br##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="4" viewBox="0 0 8 4"><rect width="8" height="4" fill="#ff7f50"/></svg>"##
}

#[gpui::test]
async fn test_lightbox_matches_preview_bgra_pixels_opaque_and_alpha(cx: &mut TestAppContext) {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let mut doc = zmark_core::document::Document::new_scratch();
    doc.set_buffer("```mermaid\ngraph LR\n    A[#9370db] --> B[#ecf2dc]\n```".to_string());
    let state = AppState::new_isolated(doc);

    let (view, cx) = cx.add_window_view(|_window, cx| WorkspaceView::new(state, cx));

    cx.update(|window, app| {
        view.update(app, |ws, _cx| {
            ws.window_handle = Some(window.window_handle());
        });
    });

    let temp_dir = std::env::temp_dir().join("zmark_test_color_opaque_alpha");
    let _ = std::fs::create_dir_all(&temp_dir);
    let code_hash: u64 = 0x9370db_ecf2dc_0001;

    // 1. Reference color decoding using a separate Resource key:
    // Decodes baseline BGRA colors without touching the lightbox candidate target.
    let reference_svg_path = temp_dir.join("reference_colors.svg");
    std::fs::write(&reference_svg_path, test_svg_content()).unwrap();

    let reference_resource = Resource::Path(Arc::from(reference_svg_path.as_path()));
    let reference_future = cx.update(
        |_window,
         app|
         -> std::pin::Pin<
            Box<
                dyn std::future::Future<
                        Output = Result<Arc<gpui::RenderImage>, gpui::ImageCacheError>,
                    > + Send,
            >,
        > { Box::pin(ImageAssetLoader::load(reference_resource, app)) },
    );
    let reference_render_image = reference_future
        .await
        .expect("reference SVG decode must succeed");

    let reference_bytes = reference_render_image
        .as_bytes(0)
        .expect("reference render image bytes");
    let reference_opaque = &reference_bytes[0..4];
    let reference_alpha = reference_bytes
        .chunks_exact(4)
        .find(|p| p[3] > 100 && p[3] < 200)
        .expect("reference translucent pixel with alpha ~153 must exist");

    assert_eq!(
        reference_opaque,
        &[219, 112, 147, 255],
        "reference purple must decode to BGRA [219, 112, 147, 255]"
    );
    assert_eq!(
        reference_alpha,
        &[219, 241, 236, 153],
        "reference translucent must decode to BGRA [219, 241, 236, 153]"
    );

    // 2. Open lightbox with diagram SVG path
    let svg_path = temp_dir.join(format!("{:016x}_light.svg", code_hash));
    std::fs::write(&svg_path, test_svg_content()).unwrap();

    cx.update(|window, app| {
        view.update(app, |ws, cx| {
            ws.open_lightbox(svg_path.clone(), code_hash, window, cx);
            cx.notify();
        });
        let ws = view.read(app);
        assert_eq!(
            ws.lightbox.displayed_path().map(|p| p.as_path()),
            Some(svg_path.as_path()),
            "displayed_path must be set upon open"
        );
        let _ = window.draw(app);
    });
    cx.run_until_parked();

    let target_res = Resource::Path(Arc::from(svg_path.as_path()));
    let lightbox_render_image = cx
        .update(|window, app| {
            let _ = window.draw(app);
            assert!(
                window
                    .get_asset::<ImgResourceLoader>(&target_res, app)
                    .is_none(),
                "SVG lightbox must not trigger ImgResourceLoader duplicate rasterization"
            );
            retrieve_lightbox_render_image(view.read(app))
        })
        .expect("lightbox_sharp must have rendered the target SVG");

    let lightbox_bytes = lightbox_render_image
        .as_bytes(0)
        .expect("lightbox render image bytes");
    let lightbox_opaque = &lightbox_bytes[0..4];
    // The sharp image is larger than the 8x4 reference, so pixels on the purple/translucent
    // border are anti-aliased. Sample the last pixel, which sits inside the translucent half.
    let lightbox_alpha = &lightbox_bytes[lightbox_bytes.len() - 4..];

    // Asserts that lightbox pixels match reference decoded BGRA pixels:
    // - Opaque purple must be [219, 112, 147, 255] (NOT RGBA [147, 112, 219, 255])
    // - Alpha pixel must be [219, 241, 236, 153] (NOT RGBA [142, 145, 132, 153])
    assert_eq!(
        lightbox_opaque, reference_opaque,
        "lightbox purple pixel must match reference decoded BGRA pixels"
    );
    assert_eq!(
        lightbox_opaque,
        &[219, 112, 147, 255],
        "lightbox purple pixel must be BGRA [219, 112, 147, 255] (NOT RGBA [147, 112, 219, 255])"
    );

    assert_eq!(
        lightbox_alpha, reference_alpha,
        "lightbox translucent pixel must match reference decoded BGRA pixels"
    );
    assert_eq!(
        lightbox_alpha,
        &[219, 241, 236, 153],
        "lightbox translucent pixel must be BGRA [219, 241, 236, 153] (NOT RGBA [142, 145, 132, 153])"
    );

    // Private cleanup: only clean up files created for this test
    let _ = std::fs::remove_file(reference_svg_path);
    let _ = std::fs::remove_file(svg_path);
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[gpui::test]
async fn test_lightbox_dark_and_light_theme_variants(cx: &mut TestAppContext) {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let (view, cx) = cx.add_window_view(|_window, cx| {
        let state = AppState::new_isolated(zmark_core::document::Document::new_scratch());
        WorkspaceView::new(state, cx)
    });

    cx.update(|window, app| {
        view.update(app, |ws, _cx| {
            ws.window_handle = Some(window.window_handle());
        });
    });

    let temp_dir = std::env::temp_dir().join("zmark_test_theme_variants");
    let _ = std::fs::create_dir_all(&temp_dir);
    let code_hash: u64 = 0xabcdef0123456789;
    let light_svg_path = temp_dir.join(format!("{:016x}_light.svg", code_hash));
    let dark_svg_path = temp_dir.join(format!("{:016x}_dark.svg", code_hash));

    // Light: purple #9370db -> BGRA [219, 112, 147, 255]
    // Dark: coral #ff7f50 -> BGRA [80, 127, 255, 255]
    std::fs::write(&light_svg_path, light_svg_content()).unwrap();
    std::fs::write(&dark_svg_path, dark_svg_content()).unwrap();

    // 1. Light Mode: open_lightbox uses light SVG variant and decodes with purple BGRA
    cx.update(|window, app| {
        view.update(app, |ws, cx| {
            ws.state
                .set_theme_mode(zmark_core::config::ThemeMode::Light);
            assert!(!ws.theme(cx).is_dark, "theme must be light");
            ws.open_lightbox(light_svg_path.clone(), code_hash, window, cx);
            cx.notify();
        });
        let _ = window.draw(app);
    });
    cx.run_until_parked();

    cx.update(|window, app| {
        let _ = window.draw(app);
        let img = retrieve_lightbox_render_image(view.read(app))
            .expect("light mode lightbox image rendered");
        let bytes = img.as_bytes(0).unwrap();
        let pixel = &bytes[0..4];

        assert_eq!(
            pixel,
            &[219, 112, 147, 255],
            "light mode purple must be BGRA [219, 112, 147, 255]"
        );
    });

    // 2. P2-5: Live Theme Switch while lightbox is open!
    // Changing theme from Light to Dark without closing lightbox must refresh displayed image to Dark variant
    cx.update(|window, app| {
        view.update(app, |ws, cx| {
            ws.state.set_theme_mode(zmark_core::config::ThemeMode::Dark);
            assert!(ws.theme(cx).is_dark, "theme must now be dark");
            cx.notify();
        });
        let _ = window.draw(app);
    });
    cx.run_until_parked();

    cx.update(|window, app| {
        let _ = window.draw(app);
        let img = retrieve_lightbox_render_image(view.read(app))
            .expect("dark mode lightbox image rendered after live theme switch");
        let bytes = img.as_bytes(0).unwrap();
        let pixel = &bytes[0..4];

        assert_eq!(
            pixel,
            &[80, 127, 255, 255],
            "live switch to dark mode must render coral BGRA [80, 127, 255, 255]"
        );

        view.update(app, |ws, cx| {
            ws.close_lightbox(window, cx);
        });
    });

    let _ = std::fs::remove_file(light_svg_path);
    let _ = std::fs::remove_file(dark_svg_path);
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[gpui::test]
async fn test_lightbox_three_release_paths_drop_texture_and_remove_asset(cx: &mut TestAppContext) {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let (view, cx) = cx.add_window_view(|_window, cx| {
        let state = AppState::new_isolated(zmark_core::document::Document::new_scratch());
        WorkspaceView::new(state, cx)
    });

    let temp_dir = std::env::temp_dir().join("zmark_test_three_release_paths");
    let _ = std::fs::create_dir_all(&temp_dir);
    let sample_svg = temp_dir.join("sample.svg");
    std::fs::write(&sample_svg, test_svg_content()).unwrap();

    cx.update(|window, app| {
        view.update(app, |ws, _cx| {
            ws.window_handle = Some(window.window_handle());
        });
    });

    // --- Path 1: close_lightbox ---
    let drops_before = TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst);
    cx.update(|window, app| {
        view.update(app, |ws, cx| {
            ws.open_lightbox(sample_svg.clone(), 3001, window, cx);
            cx.notify();
        });
        let _ = window.draw(app);
    });
    cx.run_until_parked();

    cx.update(|window, app| {
        let _ = window.draw(app);
        let img1 = retrieve_lightbox_render_image(view.read(app))
            .expect("image 3001 must be loaded before close");
        assert!(window.has_image_atlas_entry(&img1));

        view.update(app, |ws, cx| {
            ws.close_lightbox(window, cx);
            cx.notify();
        });

        assert!(!view.read(app).lightbox.is_open, "lightbox must be closed");
        assert!(view.read(app).lightbox_sharp.is_none());
        assert_eq!(
            TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst),
            drops_before + 1,
            "close_lightbox must increment TEST_DROP_IMAGE_COUNT"
        );
        let _ = window.draw(app);
        assert!(!window.has_image_atlas_entry(&img1));
    });

    // --- Path 2: replacement open_lightbox ---
    let drops_before = TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst);
    cx.update(|window, app| {
        view.update(app, |ws, cx| {
            ws.open_lightbox(sample_svg.clone(), 3002, window, cx);
            cx.notify();
        });
        let _ = window.draw(app);
    });
    cx.run_until_parked();

    cx.update(|window, app| {
        let _ = window.draw(app);
        let img2 = retrieve_lightbox_render_image(view.read(app))
            .expect("image 3002 must be loaded before replacement");
        assert!(window.has_image_atlas_entry(&img2));

        // Open 3003 while 3002 is still open: must drop 3002!
        view.update(app, |ws, cx| {
            ws.open_lightbox(sample_svg.clone(), 3003, window, cx);
            cx.notify();
        });

        assert_eq!(
            TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst),
            drops_before + 1,
            "replacement open_lightbox must increment TEST_DROP_IMAGE_COUNT"
        );
        let _ = window.draw(app);
        assert!(!window.has_image_atlas_entry(&img2));
    });

    // --- Path 3: on_document_swapped ---
    cx.run_until_parked();

    let drops_before = TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst);

    cx.update(|window, app| {
        let _ = window.draw(app);
        let img3 = retrieve_lightbox_render_image(view.read(app))
            .expect("image 3003 must be loaded before document swap");
        assert!(window.has_image_atlas_entry(&img3));

        view.update(app, |ws, cx| {
            ws.on_document_swapped(Some(window), cx);
            cx.notify();
        });

        assert!(
            !view.read(app).lightbox.is_open,
            "lightbox must be closed after document swap"
        );
        assert!(view.read(app).lightbox_sharp.is_none());
        assert_eq!(
            TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst),
            drops_before + 1,
            "on_document_swapped must increment TEST_DROP_IMAGE_COUNT"
        );
        let _ = window.draw(app);
        assert!(!window.has_image_atlas_entry(&img3));
    });

    let _ = std::fs::remove_file(sample_svg);
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[gpui::test]
async fn test_actual_decoded_render_image_budget(cx: &mut TestAppContext) {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let (view, cx) = cx.add_window_view(|_window, cx| {
        let state = AppState::new_isolated(zmark_core::document::Document::new_scratch());
        WorkspaceView::new(state, cx)
    });

    cx.update(|window, app| {
        view.update(app, |ws, _cx| {
            ws.window_handle = Some(window.window_handle());
        });
    });

    let temp_dir = std::env::temp_dir().join("zmark_test_decoded_budget");
    let _ = std::fs::create_dir_all(&temp_dir);

    let normal_svg = temp_dir.join("normal.svg");
    std::fs::write(
        &normal_svg,
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="600" viewBox="0 0 1000 600"><rect width="1000" height="600" fill="#9370db"/></svg>"##,
    )
    .unwrap();

    let ultrawide_svg = temp_dir.join("ultrawide.svg");
    std::fs::write(
        &ultrawide_svg,
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="3000" height="100" viewBox="0 0 3000 100"><rect width="3000" height="100" fill="#9370db"/></svg>"##,
    )
    .unwrap();

    let ultratall_svg = temp_dir.join("ultratall.svg");
    std::fs::write(
        &ultratall_svg,
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="3000" viewBox="0 0 100 3000"><rect width="100" height="3000" fill="#9370db"/></svg>"##,
    )
    .unwrap();

    let cases: Vec<(&str, PathBuf, f32, u64)> = vec![
        ("normal_sf1", normal_svg.clone(), 1.0, 0x1001),
        ("normal_sf1.5", normal_svg.clone(), 1.5, 0x1002),
        ("normal_sf2", normal_svg.clone(), 2.0, 0x1003),
        ("normal_sf3", normal_svg.clone(), 3.0, 0x1004),
        ("ultrawide_sf1", ultrawide_svg.clone(), 1.0, 0x2001),
        ("ultrawide_sf2", ultrawide_svg.clone(), 2.0, 0x2002),
        ("ultratall_sf1", ultratall_svg.clone(), 1.0, 0x3001),
        ("ultratall_sf2", ultratall_svg.clone(), 2.0, 0x3002),
        // Hot cache check: re-opening 0x1003 with sf=2.0 hits cached _v3.svg
        ("hot_cache_normal_sf2", normal_svg.clone(), 2.0, 0x1003),
    ];

    for (name, path, sf, hash) in cases {
        cx.update(|window, app| {
            view.update(app, |ws, cx| {
                ws.open_lightbox_with_scale(path.clone(), hash, sf, window, cx);
                cx.notify();
            });
            let _ = window.draw(app);
        });

        cx.run_until_parked();

        cx.update(|window, app| {
            let _ = window.draw(app);
            let render_img = retrieve_lightbox_render_image(view.read(app))
                .expect("lightbox_sharp RenderImage decode must succeed");

            let size = render_img.size(0);
            let pw = size.width.0 as u64;
            let ph = size.height.0 as u64;
            let area = pw * ph;
            let max_side = pw.max(ph);

            assert!(
                max_side <= 2560,
                "Case {}: physical max side {} exceeds 2560px budget!",
                name,
                max_side
            );
            assert!(
                area <= 4_000_000,
                "Case {}: physical pixels {} exceed 4MP budget!",
                name,
                area
            );

            view.update(app, |ws, cx| {
                ws.close_lightbox(window, cx);
            });
        });
    }

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[gpui::test]
async fn test_fallback_shared_asset_not_dropped_on_lightbox_close(cx: &mut TestAppContext) {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let (view, cx) = cx.add_window_view(|_window, cx| {
        let state = AppState::new_isolated(zmark_core::document::Document::new_scratch());
        WorkspaceView::new(state, cx)
    });

    cx.update(|window, app| {
        view.update(app, |ws, _cx| {
            ws.window_handle = Some(window.window_handle());
        });
    });

    let temp_dir = std::env::temp_dir().join("zmark_test_ownership_fallback");
    let _ = std::fs::create_dir_all(&temp_dir);
    let shared_svg = temp_dir.join("shared_preview.svg");
    std::fs::write(&shared_svg, test_svg_content()).unwrap();

    // Shared preview RenderImage (held outside lightbox, simulating Preview's RasterAsset).
    let shared_pixels = image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 20, 30, 255]));
    let shared_render = Arc::new(gpui::RenderImage::new(vec![image::Frame::new(
        shared_pixels,
    )]));

    cx.update(|window, app| {
        view.update(app, |ws, cx| {
            ws.open_lightbox(shared_svg.clone(), 7777, window, cx);
            ws.lightbox_fallback = Some(shared_render.clone());
            cx.notify();
        });
        window.draw(app).clear(app);
    });
    cx.run_until_parked();

    cx.update(|window, app| {
        window.draw(app).clear(app);
        assert!(view.read(app).lightbox_sharp.is_some());
        let drops_before = TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst);

        view.update(app, |ws, cx| {
            ws.close_lightbox(window, cx);
        });

        assert!(!view.read(app).lightbox.is_open);
        assert_eq!(
            TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst),
            drops_before + 1,
            "close drops lightbox_sharp only while shared fallback remains owned externally"
        );
    });

    // Contrast: when lightbox_fallback is the last owner (strong_count == 1), close drops both.
    cx.update(|window, app| {
        let unique_pixels = image::RgbaImage::from_pixel(4, 4, image::Rgba([40, 50, 60, 255]));
        let unique_render = Arc::new(gpui::RenderImage::new(vec![image::Frame::new(
            unique_pixels,
        )]));
        view.update(app, |ws, cx| {
            ws.open_lightbox(shared_svg.clone(), 8888, window, cx);
            ws.lightbox_fallback = Some(unique_render);
            cx.notify();
        });
        window.draw(app).clear(app);
    });
    cx.run_until_parked();

    cx.update(|window, app| {
        window.draw(app).clear(app);
        let drops_before = TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst);
        view.update(app, |ws, cx| {
            ws.close_lightbox(window, cx);
        });
        assert_eq!(
            TEST_DROP_IMAGE_COUNT.load(Ordering::SeqCst),
            drops_before + 2,
            "close must drop both lightbox_sharp and orphaned lightbox_fallback"
        );
    });

    let _ = std::fs::remove_file(shared_svg);
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[gpui::test]
async fn test_zoomed_crop_does_not_load_full_svg_into_img_resource_loader(cx: &mut TestAppContext) {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let (view, cx) = cx.add_window_view(|_window, cx| {
        let state = AppState::new_isolated(zmark_core::document::Document::new_scratch());
        WorkspaceView::new(state, cx)
    });

    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(800.)));

    let temp_dir = std::env::temp_dir().join("zmark_test_crop_no_img_loader");
    let _ = std::fs::create_dir_all(&temp_dir);
    let large_svg = temp_dir.join("large_flowchart.svg");
    std::fs::write(
        &large_svg,
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="800" viewBox="0 0 1000 800"><rect width="1000" height="800" fill="#9370db"/></svg>"##,
    )
    .unwrap();
    let svg_res = Resource::Path(Arc::from(large_svg.as_path()));

    cx.update(|window, app| {
        view.update(app, |ws, cx| {
            ws.open_lightbox(large_svg.clone(), 0x1234_5678, window, cx);
            ws.lightbox.set_zoom(4.0);
            cx.notify();
        });
        let _ = window.draw(app);
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(200));
    cx.run_until_parked();

    cx.update(|window, app| {
        let _ = window.draw(app);
        let ws = view.read(app);
        assert!(
            ws.lightbox_sharp_crop.is_some(),
            "4x zoom on 1000x800 enters sharp_crop"
        );
        let (img, px_size) = ws
            .lightbox_sharp
            .as_ref()
            .expect("cropped sharp image ready");
        assert!(
            px_size.0.max(px_size.1) <= 2560
                && (px_size.0 as u64) * (px_size.1 as u64) <= 3_000_000,
            "cropped sharp image obeys 3MP / 2560px budget: {px_size:?}"
        );
        assert!(window.has_image_atlas_entry(img));
        assert!(
            window
                .get_asset::<ImgResourceLoader>(&svg_res, app)
                .is_none(),
            "crop fallback must NEVER decode the full SVG into ImgResourceLoader"
        );
        view.update(app, |ws, cx| ws.close_lightbox(window, cx));
    });

    let _ = std::fs::remove_file(large_svg);
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[gpui::test]
async fn test_clip_path_svg_cropped_render_preserves_clip_mask_pixels(cx: &mut TestAppContext) {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let (view, cx) = cx.add_window_view(|_window, cx| {
        let state = AppState::new_isolated(zmark_core::document::Document::new_scratch());
        WorkspaceView::new(state, cx)
    });

    cx.simulate_resize(gpui::size(gpui::px(1000.), gpui::px(700.)));

    let temp_dir = std::env::temp_dir().join("zmark_test_clip_path_crop");
    let _ = std::fs::create_dir_all(&temp_dir);
    let clip_svg = temp_dir.join("clipped.svg");
    // Left half is inside the clip rect (opaque red), right half is outside (transparent).
    std::fs::write(
        &clip_svg,
        br##"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="400" viewBox="0 0 800 400">
            <defs><clipPath id="half"><rect x="0" y="0" width="400" height="400"/></clipPath></defs>
            <g clip-path="url(#half)"><rect x="0" y="0" width="800" height="400" fill="#ff0000"/></g>
        </svg>"##,
    )
    .unwrap();

    cx.update(|window, app| {
        view.update(app, |ws, cx| {
            ws.open_lightbox(clip_svg.clone(), 0x5555, window, cx);
            ws.lightbox.set_zoom(4.0);
            cx.notify();
        });
        let _ = window.draw(app);
    });
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(200));
    cx.run_until_parked();

    cx.update(|window, app| {
        let _ = window.draw(app);
        let ws = view.read(app);
        let (img, _) = ws
            .lightbox_sharp
            .as_ref()
            .expect("cropped clipped sharp image ready");
        let w = img.size(0).width.0 as usize;
        let h = img.size(0).height.0 as usize;
        let bytes = img.as_bytes(0).expect("BGRA bytes available");
        let mid_y = h / 2;
        let inside_idx = (mid_y * w + w / 8) * 4;
        let outside_idx = (mid_y * w + w * 7 / 8) * 4;
        assert_eq!(&bytes[inside_idx..inside_idx + 4], &[0, 0, 255, 255]);
        assert_eq!(&bytes[outside_idx..outside_idx + 4], &[0, 0, 0, 0]);
        view.update(app, |ws, cx| ws.close_lightbox(window, cx));
    });

    let _ = std::fs::remove_file(clip_svg);
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn svg_crop_matches_full_image_with_letterboxing_and_percentage_geometry() {
    let renderer = gpui::SvgRenderer::new(Arc::new(()));
    for alignment in ["xMidYMid meet", "xMaxYMin slice", "none"] {
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50" viewBox="0 0 100 100" preserveAspectRatio="{alignment}"><rect width="50%" height="100%" fill="red"/></svg>"##
        );
        let crop = zmark_core::mermaid::crop_svg_to_region(&svg, (100., 50.), (10., 5., 40., 20.));
        let full = renderer.render_single_frame(svg.as_bytes(), 0.5).unwrap();
        let part = renderer.render_single_frame(crop.as_bytes(), 0.5).unwrap();
        let full = full.as_bytes(0).unwrap();
        let part = part.as_bytes(0).unwrap();
        for y in 0..20 {
            let offset = ((y + 5) * 100 + 10) * 4;
            assert_eq!(
                &full[offset..offset + 160],
                &part[y * 160..(y + 1) * 160],
                "{alignment}, row {y}"
            );
        }
    }
}

#[test]
fn filter_can_move_an_offscreen_shape_into_the_viewport() {
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="20"><defs><filter id="move" filterUnits="userSpaceOnUse" x="-100" y="0" width="200" height="20"><feOffset dx="100"/></filter></defs><g filter="url(#move)"><rect x="-90" width="20" height="20" fill="red"/></g></svg>"##;
    let renderer = gpui::SvgRenderer::new(Arc::new(()));
    let image = renderer.render_single_frame(svg, 0.5).unwrap();
    let center = (10 * 100 + 20) * 4;
    assert_eq!(
        &image.as_bytes(0).unwrap()[center..center + 4],
        &[0, 0, 255, 255]
    );
}
