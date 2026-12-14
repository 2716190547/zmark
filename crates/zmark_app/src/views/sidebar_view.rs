use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use gpui::prelude::*;
use gpui::{div, App, Context, Entity, Focusable, MouseDownEvent, PathPromptOptions, WeakEntity, Window};

use crate::state::{DocKey, DrawerTab};
use crate::views::drawer::{
    build_outline_tree, collect_outline_parent_states, render_drawer_with_search,
    visible_folder_rows, DrawerSearchParams, OutlineNodeKey,
};
use crate::views::motion::{FolderSpring, SpringSample};
use crate::views::workspace::WorkspaceView;

pub struct SidebarView {
    workspace: WeakEntity<WorkspaceView>,
    folder_springs: HashMap<PathBuf, FolderSpring>,
    outline_springs: HashMap<OutlineNodeKey, FolderSpring>,
    outline_spring_doc: Option<DocKey>,
}

impl SidebarView {
    pub fn new(workspace: Entity<WorkspaceView>, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        Self {
            workspace: workspace.downgrade(),
            folder_springs: HashMap::new(),
            outline_springs: HashMap::new(),
            outline_spring_doc: None,
        }
    }

    pub fn seed_folder_expand(&mut self, path: &Path, initial: f32, now: Instant) {
        let spring = self.folder_springs.entry(path.to_path_buf()).or_default();
        if !spring.is_running() {
            spring.seed_position(initial, now);
        }
    }

    pub fn prune_renamed_prefix(&mut self, old: &Path) {
        self.folder_springs.retain(|path, _| !path.starts_with(old));
    }
}

impl Render for SidebarView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };

        let (reduce_motion, drawer_active, drawer_tab, active_doc) = {
            let ws = workspace.read(cx);
            (
                ws.state.preferences.reduce_motion,
                ws.state.drawer_open || ws.drawer_closing,
                ws.state.drawer_tab,
                ws.state.active.clone(),
            )
        };
        cx.set_reduce_motion(reduce_motion);

        let mut folder_motions: HashMap<PathBuf, SpringSample> = HashMap::new();
        if drawer_active && drawer_tab == DrawerTab::Files {
            let folder_targets = {
                let ws = workspace.read(cx);
                let search_query = &ws.state.search_query;
                let hidden_paths = &ws.state.preferences.sidebar_hidden_paths;
                ws.state
                    .workspace_roots
                    .iter()
                    .flat_map(|root| {
                        fn paths(
                            nodes: &[crate::state::FileTreeNode],
                            springs: &HashMap<PathBuf, FolderSpring>,
                            search_query: &str,
                            hidden_paths: &[PathBuf],
                            out: &mut Vec<(PathBuf, (bool, usize))>,
                        ) {
                            for node in nodes.iter().filter(|node| node.is_dir) {
                                let active = node.is_expanded
                                    || springs.get(&node.path).is_some_and(|s| s.is_running());
                                let rows = visible_folder_rows(
                                    &node.children,
                                    search_query,
                                    hidden_paths,
                                );
                                out.push((node.path.clone(), (node.is_expanded, rows)));
                                if active {
                                    paths(&node.children, springs, search_query, hidden_paths, out);
                                }
                            }
                        }
                        let root_rows = visible_folder_rows(&root.tree, search_query, hidden_paths);
                        let mut out = vec![(root.path.clone(), (root.is_expanded, root_rows))];
                        let root_active = root.is_expanded
                            || self
                                .folder_springs
                                .get(&root.path)
                                .is_some_and(|s| s.is_running());
                        if root_active {
                            paths(
                                &root.tree,
                                &self.folder_springs,
                                search_query,
                                hidden_paths,
                                &mut out,
                            );
                        }
                        out
                    })
                    .collect::<HashMap<_, _>>()
            };
            self.folder_springs
                .retain(|path, _| folder_targets.contains_key(path));
            for (path, (expanded, rows)) in folder_targets {
                let spring = self.folder_springs.entry(path.clone()).or_default();
                let target = if expanded { 1.0 } else { 0.0 };
                let sample = spring.sample(target, rows, window, cx);
                folder_motions.insert(path, sample);
            }
        }

        if self.outline_spring_doc != active_doc {
            self.outline_springs.clear();
            self.outline_spring_doc = active_doc;
        }
        let (outline_headings, collapsed_outline) = {
            let ws = workspace.read(cx);
            let headings = if drawer_active && drawer_tab == DrawerTab::Outline {
                ws.state.doc().parsed.headings()
            } else {
                Vec::new()
            };
            let collapsed = ws
                .state
                .active
                .as_ref()
                .and_then(|k| ws.collapsed_outline_nodes.get(k))
                .cloned()
                .unwrap_or_default();
            (headings, collapsed)
        };

        let mut outline_motions = HashMap::new();
        if !outline_headings.is_empty() {
            let outline_tree = build_outline_tree(&outline_headings);
            let mut parent_states = Vec::new();
            collect_outline_parent_states(&outline_tree, &collapsed_outline, &mut parent_states);
            let valid_keys: HashSet<_> = parent_states.iter().map(|(k, _, _)| k.clone()).collect();
            self.outline_springs.retain(|k, _| valid_keys.contains(k));
            for (key, expanded, rows) in parent_states {
                let target = if expanded { 1.0 } else { 0.0 };
                let sample = if reduce_motion {
                    SpringSample {
                        value: target,
                        velocity: 0.0,
                        running: false,
                    }
                } else {
                    self.outline_springs
                        .entry(key.clone())
                        .or_default()
                        .sample(target, rows, window, cx)
                };
                outline_motions.insert(key, sample);
            }
        } else {
            self.outline_springs.clear();
        }

        let is_fullscreen = window.is_fullscreen();
        let os = cx.platform_info().os;

        let view_select_file = workspace.clone();
        let on_select_file = Arc::new(
            move |path: &PathBuf, window: &mut Window, cx: &mut App| {
                view_select_file.update(cx, |this, cx| {
                    match this.state.load_file(path.clone()) {
                        Ok(()) => this.on_document_swapped(Some(window), cx),
                        Err(error) => this.error_banner = Some(format!("打开失败：{error}")),
                    }
                    cx.notify();
                });
            },
        );

        let view_rename = workspace.clone();
        let on_rename_file = Arc::new(
            move |path: &PathBuf, window: &mut Window, cx: &mut App| {
                view_rename.update(cx, |this, cx| {
                    this.begin_rename_target(DocKey::Path(path.clone()), true, window, cx);
                });
            },
        );

        let view_directory = workspace.clone();
        let on_select_directory = Arc::new(
            move |path: &PathBuf, rename: bool, window: &mut Window, cx: &mut App| {
                view_directory.update(cx, |this, cx| {
                    this.selected_directory = Some(path.clone());
                    if rename {
                        this.begin_rename_target(DocKey::Path(path.clone()), true, window, cx);
                        cx.notify();
                    } else if let Some(root) = this
                        .state
                        .workspace_roots
                        .iter()
                        .position(|root| path.starts_with(&root.path))
                    {
                        this.toggle_folder(root, path, cx);
                    }
                });
            },
        );

        let view_cancel_rename = workspace.clone();
        let on_cancel_rename = Arc::new(move |_window: &mut Window, cx: &mut App| {
            view_cancel_rename.update(cx, |this, cx| this.finish_rename(false, cx));
        });

        let view_doc_switch = workspace.clone();
        let on_select_doc = Arc::new(
            move |key: &DocKey, rename: bool, window: &mut Window, cx: &mut App| {
                view_doc_switch.update(cx, |this, cx| {
                    if rename {
                        this.begin_rename_target(key.clone(), true, window, cx);
                    } else if this.state.active.as_ref() != Some(key) {
                        this.state.switch_document(key);
                        this.on_document_swapped(Some(window), cx);
                    }
                    cx.notify();
                });
            },
        );

        let view_doc_close = workspace.clone();
        let on_close_doc = Arc::new(
            move |key: &DocKey, window: &mut Window, cx: &mut App| {
                view_doc_close.update(cx, |this, cx| {
                    if let DocKey::Path(path) = key {
                        this.trigger_trash_file(path.clone(), window, cx);
                    } else {
                        this.trigger_close_doc(key, Some(window), cx);
                    }
                });
            },
        );

        let view_draft = workspace.clone();
        let on_new_draft = Arc::new(move |window: &mut Window, cx: &mut App| {
            view_draft.update(cx, |this, cx| {
                this.trigger_draft(Some(window), cx);
            });
        });

        let view_tab = workspace.clone();
        let on_select_tab = Arc::new(
            move |tab: DrawerTab, _window: &mut Window, cx: &mut App| {
                view_tab.update(cx, |this, cx| {
                    this.state.set_drawer_tab(tab);
                    cx.notify();
                });
            },
        );

        let view_heading = workspace.clone();
        let on_select_heading = Arc::new(move |block_idx: usize, window: &mut Window, cx: &mut App| {
            view_heading.update(cx, |this, cx| {
                this.jump_to_heading(block_idx, window, cx);
            });
        });

        let view_folder = workspace.clone();
        let on_open_folder = Arc::new(move |_window: &mut Window, cx: &mut App| {
            let rx = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: true,
                multiple: false,
                prompt: None,
            });
            view_folder.update(cx, |_this, cx| {
                cx.spawn(async move |this, app| {
                    if let Ok(Ok(Some(mut paths))) = rx.await {
                        if let Some(path) = paths.pop() {
                            let _ = this.update(app, |this, cx| {
                                let path = path.canonicalize().unwrap_or(path);
                                if path.is_file() {
                                    this.restore_sidebar_path(&path, cx);
                                    match this.state.load_file(path) {
                                        Ok(()) => this.on_document_swapped(None, cx),
                                        Err(e) => this.error_banner = Some(e.to_string()),
                                    }
                                    cx.notify();
                                    return;
                                }
                                match this.open_or_add_workspace_dir(&path, cx) {
                                    Ok(()) => {
                                        this.error_banner = None;
                                        this.state.clear_error();
                                    }
                                    Err(msg) => {
                                        this.error_banner = Some(msg.clone());
                                        this.state.set_error(msg);
                                    }
                                }
                                cx.notify();
                            });
                        }
                    }
                })
                .detach();
            });
        });

        let view_toggle = workspace.clone();
        let on_toggle_drawer = Arc::new(move |_window: &mut Window, cx: &mut App| {
            view_toggle.update(cx, |this, cx| {
                this.toggle_drawer(cx);
            });
        });

        let view_toggle_root = workspace.clone();
        let on_toggle_root = Arc::new(move |root_idx: usize, _window: &mut Window, cx: &mut App| {
            view_toggle_root.update(cx, |this, cx| {
                if root_idx < this.state.workspace_roots.len() {
                    let path = this.state.workspace_roots[root_idx].path.clone();
                    this.toggle_folder(root_idx, &path, cx);
                }
            });
        });

        let view_remove_root = workspace.clone();
        let on_remove_root = Arc::new(move |root_idx: usize, _window: &mut Window, cx: &mut App| {
            view_remove_root.update(cx, |this, cx| {
                this.state.request_remove_workspace_root(root_idx);
                cx.notify();
            });
        });

        let view_refresh_root = workspace.clone();
        let on_refresh_root = Arc::new(move |root_idx: usize, _window: &mut Window, cx: &mut App| {
            view_refresh_root.update(cx, |this, cx| {
                this.state.refresh_root(root_idx);
                cx.notify();
            });
        });

        let view_tree = workspace.clone();
        let on_toggle_folder = Arc::new(
            move |root_idx: usize, path: &PathBuf, _window: &mut Window, cx: &mut App| {
                view_tree.update(cx, |this, cx| {
                    this.toggle_folder(root_idx, path, cx);
                });
            },
        );

        let view_new_file = workspace.clone();
        let on_new_file_in_dir = Arc::new(
            move |dir: &PathBuf, window: &mut Window, cx: &mut App| {
                view_new_file.update(cx, |this, cx| {
                    match this.state.create_file_in_dir(dir) {
                        Ok(_) => {
                            this.on_document_swapped(Some(window), cx);
                        }
                        Err(e) => {
                            this.state
                                .set_error(format!("Failed to create file: {}", e));
                        }
                    }
                    cx.notify();
                });
            },
        );

        let ws = workspace.read(cx);
        let drawer_w = ws.drawer_width(window);
        let loose_docs = ws.state.loose_docs();

        let si_clear = ws.search_input.clone();
        let view_clear = workspace.clone();
        let on_clear_search = Arc::new(move |window: &mut Window, cx: &mut App| {
            if let Some(ref input) = si_clear {
                input.update(cx, |inp, cx| {
                    inp.set_value("", window, cx);
                });
            }
            view_clear.update(cx, |this, cx| {
                this.state.clear_search();
                cx.notify();
            });
        });

        let si_focus = ws.search_input.clone();
        let view_focus = workspace.clone();
        let on_focus_search = Arc::new(move |window: &mut Window, cx: &mut App| {
            if let Some(ref input) = si_focus {
                let handle = input.read(cx).focus_handle(cx);
                window.focus(&handle, cx);
            }
            view_focus.update(cx, |this, cx| {
                this.search_focused = true;
                cx.notify();
            });
        });

        let row_view = workspace.clone();
        let on_row = Arc::new(
            move |key: &DocKey,
                  event: &MouseDownEvent,
                  name: bool,
                  window: &mut Window,
                  cx: &mut App| {
                row_view.update(cx, |this, cx| {
                    this.sidebar_row_click(key, event, name, window, cx)
                });
            },
        );

        let trash_view = workspace.clone();
        let on_trash_directory = Arc::new(move |path: &PathBuf, window: &mut Window, cx: &mut App| {
            trash_view.update(cx, |this, cx| {
                this.trash_sidebar_paths(vec![path.clone()], window, cx)
            });
        });

        let remove_view = workspace.clone();
        let on_remove_path = Arc::new(move |path: &PathBuf, _: &mut Window, cx: &mut App| {
            remove_view.update(cx, |this, cx| {
                this.persist_sidebar_hidden(vec![path.clone()], true, cx)
            });
        });

        let pin_view = workspace.clone();
        let on_toggle_pin = Arc::new(move |path: &PathBuf, _: &mut Window, cx: &mut App| {
            pin_view.update(cx, |this, cx| {
                this.state.toggle_sidebar_pin(path);
                cx.notify();
            });
        });

        let new_file_view = workspace.clone();
        let on_new_file = Arc::new(move |dir: &PathBuf, window: &mut Window, cx: &mut App| {
            new_file_view.update(cx, |this, cx| {
                match this.state.create_file_in_dir(dir) {
                    Ok(_) => this.on_document_swapped(Some(window), cx),
                    Err(e) => this.state.set_error(format!("Failed to create file: {}", e)),
                }
                cx.notify();
            });
        });

        let new_folder_view = workspace.clone();
        let on_new_folder = Arc::new(move |dir: &PathBuf, window: &mut Window, cx: &mut App| {
            new_folder_view.update(cx, |this, cx| {
                let name = this.state.strings.untitled_folder;
                match this.state.create_folder_in_dir(dir, name) {
                    Ok(path) => {
                        this.selected_directory = Some(path.clone());
                        this.begin_rename_target(DocKey::Path(path), true, window, cx);
                    }
                    Err(e) => this.state.set_error(format!("Failed to create folder: {}", e)),
                }
                cx.notify();
            });
        });

        let undo_view = workspace.clone();
        let on_undo = Arc::new(move |_: &mut Window, cx: &mut App| {
            undo_view.update(cx, |this, cx| {
                if let Some(paths) = this.sidebar_undo.clone() {
                    this.persist_sidebar_hidden(paths, false, cx);
                }
            });
        });

        let outline_view = workspace.clone();
        let on_toggle_outline = Arc::new(
            move |key: &OutlineNodeKey, _: &mut Window, cx: &mut App| {
                outline_view.update(cx, |this, cx| {
                    this.toggle_outline_node(key, cx);
                });
            },
        );

        let scroll_y = (-f32::from(ws.drawer_scroll_handle.offset().y)).max(0.0);
        let viewport_h = (f32::from(window.viewport_size().height) - 80.0).max(360.0);
        let max_reveal_height = Some(scroll_y + viewport_h + 64.0);

        let search_params = DrawerSearchParams {
            search_query: ws.state.search_query.clone(),
            has_search_matches: ws.state.has_search_matches(),
            search_in_progress: ws.state.search_in_progress,
            search_truncated: ws.state.search_truncated,
            on_clear_search: Some(on_clear_search),
            on_focus_search: Some(on_focus_search),
            search_input: ws.search_input.clone(),
            focused: ws.search_focused,
            selected_directory: ws.selected_directory.clone(),
            selection: ws.sidebar_selection.clone(),
            hidden_paths: ws.state.preferences.sidebar_hidden_paths.clone(),
            pinned_paths: ws.state.preferences.sidebar_pinned_paths.clone(),
            on_toggle_pin: Some(on_toggle_pin),
            on_new_file: Some(on_new_file),
            on_new_folder: Some(on_new_folder),
            reduce_motion,
            on_row: Some(on_row),
            on_trash_directory: Some(on_trash_directory),
            undo_available: ws.sidebar_undo.as_ref().is_some_and(|paths| !paths.is_empty()),
            on_undo: Some(on_undo),
            on_remove_path: Some(on_remove_path),
            folder_motions,
            drawer_width: drawer_w,
            max_reveal_height,
            rename_target: if ws.is_renaming && ws.rename_in_sidebar {
                ws.rename_target.clone()
            } else {
                None
            },
            rename_input: ws
                .rename_input
                .clone()
                .filter(|_| ws.is_renaming && ws.rename_in_sidebar),
            on_select_directory: Some(on_select_directory),
            on_cancel_rename: Some(on_cancel_rename),
            collapse_shortcut_hint: crate::actions::shortcut_display_for_action(
                &ws.state.preferences,
                zmark_core::config::ShortcutActionId::ToggleDrawer,
                os,
            ),
            switch_tab_shortcut_hint: crate::actions::shortcut_display_for_action(
                &ws.state.preferences,
                zmark_core::config::ShortcutActionId::ToggleSidebarTab,
                os,
            ),
            new_draft_shortcut_hint: crate::actions::shortcut_display_for_action(
                &ws.state.preferences,
                zmark_core::config::ShortcutActionId::NewDraft,
                os,
            ),
            collapsed_outline,
            outline_motions,
            on_toggle_outline: Some(on_toggle_outline),
        };

        render_drawer_with_search(
            is_fullscreen,
            ws.state.drawer_tab,
            &ws.state.workspace_roots,
            &loose_docs,
            &ws.state.open_docs,
            ws.state.active.as_ref(),
            &outline_headings,
            &ws.state.theme,
            ws.state.strings,
            &ws.drawer_scroll_handle,
            &search_params,
            on_select_tab,
            on_toggle_root,
            on_remove_root,
            on_refresh_root,
            on_toggle_folder,
            on_select_file,
            on_rename_file,
            on_select_doc,
            on_close_doc,
            on_new_draft,
            on_select_heading,
            on_open_folder,
            on_toggle_drawer,
            on_new_file_in_dir,
        )
        .into_any_element()
    }
}
