#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gpui::*;
use std::env;
use std::path::PathBuf;

use zmark_app::assets::AppAssets;
use zmark_app::state::AppState;
use zmark_app::views::workspace::WorkspaceView;
use zmark_core::config::Preferences;

fn main() {
    let args: Vec<String> = env::args().collect();
    let initial_path = if args.len() > 1 {
        Some(PathBuf::from(&args[1]))
    } else {
        None
    };

    let preferences = Preferences::load_or_default();
    let probe = zmark_app::frame_probe::requested();
    // Probe scenarios open a generated document with isolated preferences so a
    // measurement run never rewrites the user's session or config.
    let probe_doc = probe.and_then(|scenario| scenario.document());
    let isolated = probe_doc.is_some();
    let restore_session = initial_path.is_none() && !isolated;
    let show_welcome = restore_session && !preferences.welcome_dismissed;
    let doc = if let Some(text) = probe_doc {
        zmark_core::document::Document::new_named_scratch_with_text("frame-probe", text)
    } else if restore_session && !show_welcome {
        zmark_core::document::Document::new_scratch()
    } else {
        zmark_app::welcome::initial_document(initial_path, preferences.locale)
    };

    let app = gpui_platform::application().with_assets(AppAssets);
    // Finder "Open With" and double-clicks arrive as open-URL events, not argv.
    // Buffer them until the window exists; cold-launch events can come first.
    let (open_tx, mut open_rx) = futures::channel::mpsc::unbounded::<Vec<String>>();
    app.on_open_urls(move |urls| {
        let _ = open_tx.unbounded_send(urls);
    });
    app.run(move |cx: &mut App| {
        // GPUI creates its own NSApplication subclass during run(). Touching the
        // shared application before this point makes GPUI write its `platform`
        // ivar to the plain NSApplication and panic at startup.
        zmark_app::theme::init_components(cx);
        zmark_app::platform::register_application_icon();
        zmark_app::actions::sync_key_bindings(&preferences, cx);

        let window_options = WindowOptions {
            titlebar: zmark_app::platform::titlebar_options("ZMark", 12.0),
            window_decorations: zmark_app::platform::window_decorations(),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1200.), px(800.)),
                cx,
            ))),
            ..Default::default()
        };

        let mut main_workspace: Option<WeakEntity<WorkspaceView>> = None;
        let main_window = cx
            .open_window(window_options, |window, cx| {
                let mut state = if isolated {
                    AppState::new_isolated(doc)
                } else {
                    AppState::new_with_preferences(doc, preferences)
                };
                // Launch with the file sidebar open. Tests build AppState directly and
                // keep the closed default so their layout assumptions stay stable.
                state.drawer_open = !isolated;
                if show_welcome {
                    state.mark_initial_welcome();
                }
                // A plain launch reopens last session's files and returns to the one
                // that was active. The welcome guide stays until the user closes it.
                if restore_session {
                    state.restore_session();
                }
                let update_config = if isolated {
                    zmark_app::updater::UpdateConfig::disabled()
                } else {
                    zmark_app::updater::UpdateConfig::production()
                };
                let view = cx.new(|cx| {
                    WorkspaceView::new_with_update_config(state, update_config, cx)
                });
                main_workspace = Some(view.downgrade());
                let focus_handle = view.read(cx).focus_handle.clone();
                window.focus(&focus_handle, cx);

                let view_close = view.clone();
                window.on_window_should_close(cx, move |window, cx| {
                    let should_close = view_close.update(cx, |this, cx| {
                        this.on_window_should_close(Some(window), cx)
                    });
                    if should_close {
                        // Platform::quit is asynchronous on macOS, Windows and
                        // Linux; it does not re-enter terminate inside this
                        // windowShouldClose callback.
                        cx.quit();
                    }
                    should_close
                });

                view.update(cx, |this, cx| {
                    this.install_window_activation_observer(window, cx);
                    this.on_document_swapped(Some(window), cx);
                    cx.on_app_quit(|this, _cx| {
                        let _ = this.state.remember_session();
                        async {}
                    })
                    .detach();
                });

                let open_view = view.clone();
                window
                    .spawn(cx, async move |cx| {
                        use futures::StreamExt;
                        while let Some(urls) = open_rx.next().await {
                            let paths = zmark_app::platform::paths_from_open_urls(&urls);
                            if paths.is_empty() {
                                continue;
                            }
                            let _ = cx.update(|window, cx| {
                                open_view.update(cx, |this, cx| {
                                    this.open_external_paths(&paths, window, cx);
                                });
                                cx.activate(true);
                            });
                        }
                    })
                    .detach();

                if let Some(scenario) = probe {
                    zmark_app::frame_probe::run(scenario, view.clone(), window, cx);
                }

                cx.new(|cx| gpui_component::Root::new(view, window, cx))
            })
            .unwrap();

        cx.on_action(|_: &zmark_app::actions::HideApp, cx| cx.hide());
        cx.on_action(|_: &zmark_app::actions::HideOtherApps, cx| cx.hide_other_apps());
        cx.on_action(|_: &zmark_app::actions::UnhideAllApps, cx| cx.unhide_other_apps());
        cx.on_action(|_: &zmark_app::actions::OpenGitHub, cx| {
            cx.open_url("https://github.com/2716190547/zmark");
        });

        let ws_quit = main_workspace.clone();
        cx.on_action(move |_: &zmark_app::actions::QuitApp, cx| {
            let should_quit = main_window
                .update(cx, |_, window, cx| {
                    let allow = ws_quit
                        .as_ref()
                        .and_then(|ws| ws.upgrade())
                        .is_none_or(|ws| {
                            ws.update(cx, |this, cx| {
                                this.on_window_should_close(Some(window), cx)
                            })
                        });
                    if !allow {
                        window.activate_window();
                    }
                    allow
                })
                .unwrap_or(true);
            if should_quit {
                cx.quit();
            }
        });

        let ws_about = main_workspace.clone();
        cx.on_action(move |_: &zmark_app::actions::OpenAbout, cx| {
            if let Some(ws) = ws_about.as_ref().and_then(|ws| ws.upgrade()) {
                ws.update(cx, |this, cx| {
                    this.open_settings_tab(zmark_app::state::SettingsTab::About, cx);
                });
            }
        });

        let ws_update = main_workspace.clone();
        cx.on_action(move |_: &zmark_app::actions::CheckForUpdates, cx| {
            if let Some(ws) = ws_update.as_ref().and_then(|ws| ws.upgrade()) {
                ws.update(cx, |this, cx| {
                    this.check_for_updates(cx, true);
                    this.open_settings_tab(zmark_app::state::SettingsTab::About, cx);
                });
            }
        });

        let ws_settings = main_workspace.clone();
        cx.on_action(move |_: &zmark_app::actions::ToggleSettings, cx| {
            if let Some(ws) = ws_settings.as_ref().and_then(|ws| ws.upgrade()) {
                ws.update(cx, |this, cx| {
                    this.open_settings_window(cx);
                });
            }
        });

        let ws_welcome = main_workspace.clone();
        cx.on_action(move |_: &zmark_app::actions::RestoreWelcomeGuide, cx| {
            if let Some(ws) = ws_welcome.as_ref().and_then(|ws| ws.upgrade()) {
                ws.update(cx, |this, cx| {
                    this.restore_welcome_guide(cx);
                });
                let _ = main_window.update(cx, |_, window, _| {
                    window.activate_window();
                });
            }
        });
    });
}
