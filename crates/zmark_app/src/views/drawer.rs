use gpui::prelude::*;
use gpui::*;
use std::path::PathBuf;
use std::sync::Arc;
use zmark_core::ast::HeadingItem;
use zmark_core::i18n::I18nStrings;

use crate::state::{root_label, DocKey, DrawerTab, FileTreeNode, OpenDoc, WorkspaceRoot};
use crate::theme::ThemeColors;
use crate::views::{ui_rem, TooltipView};
use gpui_component::menu::{ContextMenuExt, PopupMenuItem};

pub use gpui_component::input::InputState as SearchInput;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OutlineNodeKey {
    pub level: u8,
    pub text: String,
    pub occurrence: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineTreeNode {
    pub index: usize,
    pub level: u8,
    pub text: String,
    pub block_index: usize,
    pub key: OutlineNodeKey,
    pub children: Vec<OutlineTreeNode>,
}

pub fn build_outline_tree(headings: &[HeadingItem]) -> Vec<OutlineTreeNode> {
    let mut seen: std::collections::HashMap<(u8, &str), usize> = std::collections::HashMap::new();
    let mut flat: Vec<OutlineTreeNode> = Vec::with_capacity(headings.len());
    for (index, h) in headings.iter().enumerate() {
        let count = seen.entry((h.level, h.text.as_str())).or_insert(0);
        let occurrence = *count;
        *count += 1;
        flat.push(OutlineTreeNode {
            index,
            level: h.level,
            text: h.text.clone(),
            block_index: h.block_index,
            key: OutlineNodeKey {
                level: h.level,
                text: h.text.clone(),
                occurrence,
            },
            children: Vec::new(),
        });
    }

    let mut roots: Vec<OutlineTreeNode> = Vec::new();
    let mut stack: Vec<OutlineTreeNode> = Vec::new();

    for node in flat {
        while let Some(top) = stack.last() {
            if top.level < node.level {
                break;
            }
            let finished = stack.pop().unwrap();
            if let Some(parent) = stack.last_mut() {
                parent.children.push(finished);
            } else {
                roots.push(finished);
            }
        }
        stack.push(node);
    }

    while let Some(finished) = stack.pop() {
        if let Some(parent) = stack.last_mut() {
            parent.children.push(finished);
        } else {
            roots.push(finished);
        }
    }

    roots
}

pub fn outline_descendant_count(node: &OutlineTreeNode) -> usize {
    node.children
        .iter()
        .map(|child| 1 + outline_descendant_count(child))
        .sum()
}

pub fn collect_outline_parent_states(
    nodes: &[OutlineTreeNode],
    collapsed: &std::collections::HashSet<OutlineNodeKey>,
    out: &mut Vec<(OutlineNodeKey, bool, usize)>,
) {
    for node in nodes {
        if !node.children.is_empty() {
            let expanded = !collapsed.contains(&node.key);
            out.push((node.key.clone(), expanded, outline_descendant_count(node)));
            collect_outline_parent_states(&node.children, collapsed, out);
        }
    }
}

#[derive(Clone, Default)]
pub struct DrawerSearchParams {
    pub search_query: String,
    pub has_search_matches: bool,
    pub search_in_progress: bool,
    pub search_truncated: bool,
    pub on_clear_search: Option<Arc<dyn Fn(&mut Window, &mut App)>>,
    pub on_focus_search: Option<Arc<dyn Fn(&mut Window, &mut App)>>,
    pub search_input: Option<Entity<SearchInput>>,
    pub focused: bool,
    pub selected_directory: Option<PathBuf>,
    pub selection: crate::views::sidebar_selection::SharedSelection,
    pub hidden_paths: Vec<PathBuf>,
    pub pinned_paths: Vec<PathBuf>,
    pub on_toggle_pin: Option<Arc<dyn Fn(&PathBuf, &mut Window, &mut App)>>,
    /// Context-menu actions on folder rows; the path is the folder.
    pub on_new_file: Option<Arc<dyn Fn(&PathBuf, &mut Window, &mut App)>>,
    pub on_new_folder: Option<Arc<dyn Fn(&PathBuf, &mut Window, &mut App)>>,
    pub reduce_motion: bool,
    pub on_row: Option<Arc<dyn Fn(&DocKey, &MouseDownEvent, bool, &mut Window, &mut App)>>,
    pub on_trash_directory: Option<Arc<dyn Fn(&PathBuf, &mut Window, &mut App)>>,
    pub on_remove_path: Option<Arc<dyn Fn(&PathBuf, &mut Window, &mut App)>>,
    pub undo_available: bool,
    pub on_undo: Option<Arc<dyn Fn(&mut Window, &mut App)>>,

    pub folder_motions: std::collections::HashMap<PathBuf, crate::views::motion::SpringSample>,
    pub drawer_width: f32,
    pub max_reveal_height: Option<f32>,
    pub rename_target: Option<DocKey>,
    pub rename_input: Option<Entity<SearchInput>>,
    pub on_select_directory: Option<Arc<dyn Fn(&PathBuf, bool, &mut Window, &mut App)>>,
    pub on_cancel_rename: Option<Arc<dyn Fn(&mut Window, &mut App)>>,
    pub collapse_shortcut_hint: Option<String>,
    pub switch_tab_shortcut_hint: Option<String>,
    pub new_draft_shortcut_hint: Option<String>,
    pub collapsed_outline: std::collections::HashSet<OutlineNodeKey>,
    pub outline_motions: std::collections::HashMap<OutlineNodeKey, crate::views::motion::SpringSample>,
    pub on_toggle_outline: Option<Arc<dyn Fn(&OutlineNodeKey, &mut Window, &mut App)>>,
}

pub fn render_drawer_with_search(
    is_fullscreen: bool,
    active_tab: DrawerTab,
    workspace_roots: &[WorkspaceRoot],
    loose_docs: &[DocKey],
    open_docs: &[OpenDoc],
    active_key: Option<&DocKey>,
    headings: &[HeadingItem],
    theme: &ThemeColors,
    strings: &'static I18nStrings,
    scroll_handle: &ScrollHandle,
    search: &DrawerSearchParams,
    on_select_tab: Arc<dyn Fn(DrawerTab, &mut Window, &mut App)>,
    on_toggle_root: Arc<dyn Fn(usize, &mut Window, &mut App)>,
    _on_remove_root: Arc<dyn Fn(usize, &mut Window, &mut App)>,
    on_refresh_root: Arc<dyn Fn(usize, &mut Window, &mut App)>,
    on_toggle_folder: Arc<dyn Fn(usize, &PathBuf, &mut Window, &mut App)>,
    on_select_file: Arc<dyn Fn(&PathBuf, &mut Window, &mut App)>,
    on_rename_file: Arc<dyn Fn(&PathBuf, &mut Window, &mut App)>,
    on_select_doc: Arc<dyn Fn(&DocKey, bool, &mut Window, &mut App)>,
    on_close_doc: Arc<dyn Fn(&DocKey, &mut Window, &mut App)>,
    _on_new_draft: Arc<dyn Fn(&mut Window, &mut App)>,
    on_select_heading: Arc<dyn Fn(usize, &mut Window, &mut App)>,
    on_open_folder: Arc<dyn Fn(&mut Window, &mut App)>,
    on_toggle_drawer: Arc<dyn Fn(&mut Window, &mut App)>,
    on_new_file_in_dir: Arc<dyn Fn(&PathBuf, &mut Window, &mut App)>,
) -> impl IntoElement {
    let t1 = on_select_tab.clone();
    let t2 = on_select_tab.clone();
    let t_folder = on_open_folder.clone();
    let t_toggle = on_toggle_drawer.clone();
    let tooltip_colors = theme.tooltip_colors();

    let is_macos = cfg!(target_os = "macos");
    let drawer_header_pl = px(crate::views::workspace::adaptive_header_padding(is_macos, is_fullscreen, false));

    let is_searching = !search.search_query.is_empty();

    let mut search_row = div()
        .id("drawer_search_container")
        .debug_selector(|| "drawer_search_container".to_string())
        .w_full()
        .h(ui_rem(28.))
        .px(ui_rem(8.))
        .rounded_full()
        .bg(theme.text_primary.opacity(0.04))
        .hover(|s| s.bg(theme.text_primary.opacity(0.06)))
        .when(search.focused, |s| {
            s.border(px(1.))
                .border_color(theme.text_primary.opacity(0.08))
        })
        .flex()
        .items_center()
        .justify_between()
        .gap_1p5();

    if let Some(ref on_focus) = search.on_focus_search {
        let on_focus_cb = on_focus.clone();
        search_row = search_row
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |_e, window, cx| {
                on_focus_cb(window, cx);
            });
    }

    let search_left = div()
        .flex()
        .items_center()
        .gap_2()
        .min_w(ui_rem(0.))
        .text_color(theme.text_primary)
        .flex_1()
        .child(
            svg()
                .path("icons/search.svg")
                .size(ui_rem(14.))
                .text_color(theme.text_muted),
        )
        .child(if let Some(ref input) = search.search_input {
            div()
                .id("drawer_search_input_host")
                .min_w(ui_rem(0.))
                .flex_1()
                .child(render_input(input, false))
                .into_any_element()
        } else {
            div()
                .id("drawer_search_query_display")
                .min_w(ui_rem(0.))
                .flex_1()
                .truncate()
                .text_size(ui_rem(13.))
                .font_weight(FontWeight::NORMAL)
                .text_color(if is_searching {
                    theme.text_primary
                } else {
                    theme.text_muted
                })
                .child(if is_searching {
                    search.search_query.clone()
                } else {
                    strings.search_placeholder.to_string()
                })
                .into_any_element()
        });

    search_row = search_row.child(search_left);

    if is_searching {
        let on_clear = search.on_clear_search.clone();
        let clear_btn = div()
            .id("btn_clear_search")
            .w(ui_rem(20.))
            .h(ui_rem(20.))
            .rounded_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_size(ui_rem(12.))
            .text_color(theme.text_muted)
            .hover(|s| s.bg(theme.text_primary.opacity(0.08)).text_color(theme.text_primary))
            .on_mouse_down(MouseButton::Left, move |_e, window, cx| {
                cx.stop_propagation();
                if let Some(ref cb) = on_clear {
                    cb(window, cx);
                }
            })
            .child("×");
        search_row = search_row.child(clear_btn);
    }

    let mut fixed_search_area = div()
        .id("drawer_search_fixed_container")
        .px_2()
        .pt_2()
        .flex()
        .flex_col()
        .gap_1()
        .child(search_row);

    // Status indicators below search input
    if !search.search_in_progress && is_searching && !search.has_search_matches {
        fixed_search_area = fixed_search_area.child(
            div()
                .id("drawer_search_no_results")
                .px_2()
                .py_1()
                .text_size(ui_rem(11.))
                .text_color(theme.text_muted)
                .child(strings.search_no_results),
        );
    }

    if search.search_in_progress {
        fixed_search_area = fixed_search_area.child(
            div()
                .id("drawer_search_scanning")
                .px_2()
                .py_0p5()
                .text_size(ui_rem(11.))
                .text_color(theme.text_muted)
                .child(strings.search_scanning),
        );
    }

    if search.search_truncated {
        fixed_search_area = fixed_search_area.child(
            div()
                .id("drawer_search_incomplete")
                .px_2()
                .py_0p5()
                .text_size(ui_rem(11.))
                .text_color(theme.conflict_border)
                .child(strings.search_incomplete),
        );
    }

    let mut root_container = div()
        .w_full()
        .h_full()
        .bg(theme.bg)
        .border_r_1()
        .border_color(theme.border)
        .flex()
        .flex_col()
        // Top Header: 38px matching right canvas header, seamless with no horizontal bottom border
        .child(
            div()
                .h(ui_rem(38.))
                .min_h(px(38.))
                .pl(drawer_header_pl)
                .pr_2()
                .flex()
                .items_center()
                .justify_between()
                .gap_1()
                .child(render_icon_btn(
                    "drawer_collapse_btn",
                    &match &search.collapse_shortcut_hint {
                        Some(hint) => format!("{} ({hint})", strings.collapse_sidebar),
                        None => strings.collapse_sidebar.to_string(),
                    },
                    "icons/panel-left.svg",
                    false,
                    theme,
                    move |_, window, cx| t_toggle(window, cx),
                ))
                .child(div().relative().flex().items_center().gap_1()
                .child(crate::views::slide_thumb::SlideThumb::new(
                    "drawer_tab_thumb",
                    usize::from(active_tab == DrawerTab::Outline),
                    crate::views::slide_thumb::SlotLayout::Row { width: 28.0 },
                    div().size_full().rounded(ui_rem(6.)).bg(theme.control_selection_bg()),
                ).gap(4.0))
                .child(render_icon_btn(
                    "drawer_tab_files",
                    &match &search.switch_tab_shortcut_hint {
                        Some(hint) => format!("{} ({hint})", strings.tab_files),
                        None => strings.tab_files.to_string(),
                    },
                    "icons/folder.svg",
                    active_tab == DrawerTab::Files,
                    theme,
                    move |_, window, cx| t1(DrawerTab::Files, window, cx),
                ))
                .child(render_icon_btn(
                    "drawer_tab_outline",
                    &match &search.switch_tab_shortcut_hint {
                        Some(hint) => format!("{} ({hint})", strings.tab_outline),
                        None => strings.tab_outline.to_string(),
                    },
                    "icons/list.svg",
                    active_tab == DrawerTab::Outline,
                    theme,
                    move |_, window, cx| t2(DrawerTab::Outline, window, cx),
                )))
                .child(render_icon_btn(
                    "drawer_add_folder_btn",
                    strings.open_file_or_folder,
                    "icons/folder-plus.svg",
                    false,
                    theme,
                    move |_, window, cx| t_folder(window, cx),
                ))
                .child(crate::views::workspace::attach_titlebar_drag(
                    div().id("drawer_header_drag_area").flex_1().h_full(),
                )),
        );

    if active_tab == DrawerTab::Files {
        root_container = root_container.child(fixed_search_area);
    }

    root_container.child(
        div()
            .id("drawer_content_scroll")
            .track_scroll(scroll_handle)
            .flex_1()
            .min_h(ui_rem(0.))
            .overflow_y_scroll()
            .p_2()
            .pb_4()
            .flex()
            .flex_col()
            .gap_1()
            .child(match active_tab {
                DrawerTab::Files => {
                    {
                        let mut sel = search.selection.lock().unwrap();
                        sel.rows.clear();
                        sel.row_clips.clear();
                    }
                    let mut content = div().relative().flex().flex_col().gap_1()
                        .child(crate::views::sidebar_selection::selection_layer(search.selection.clone(), theme.control_selection_bg(), search.reduce_motion));

                    // ==========================================
                    // 1. Draft Item (decentralized: rendered only when an active/open scratch doc exists)
                    // ==========================================
                    if let Some(draft_doc) = open_docs.iter().find(|d| d.key.is_scratch()) {
                        let draft_title = draft_doc.doc.display_name_with_fallback(strings.untitled_file);
                        let show_draft = search.search_query.is_empty()
                            || draft_title.to_lowercase().contains(&search.search_query.to_lowercase());
                        if show_draft {
                                let is_draft_active = active_key == Some(&draft_doc.key);
                                let d_key = draft_doc.key.clone();
                                let t_switch_draft = on_select_doc.clone();
                                let t_close_draft = on_close_doc.clone();

                                let close_key = d_key.clone();
                                let on_close = t_close_draft.clone();
                            let hover_bg = theme.hover_bg();
                            let btn_hover_bg = theme.text_primary.opacity(0.10);
                            let draft_close_btn = div()
                                .id("btn_close_draft")
                                .w(ui_rem(16.))
                                .h(ui_rem(16.))
                                .rounded(ui_rem(3.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(ui_rem(12.))
                                .text_color(theme.text_muted)
                                .hover(move |s| s.bg(btn_hover_bg).text_color(theme.text_primary))
                                .on_mouse_down(MouseButton::Left, move |_e, window, cx| {
                                    cx.stop_propagation();
                                    on_close(&close_key, window, cx);
                                })
                                .child("×");

                            let draft_tooltip_text = match &search.new_draft_shortcut_hint {
                                Some(hint) => format!("{} ({hint})", strings.draft_focus_hint),
                                None => strings.draft_focus_hint.to_string(),
                            };
                            let sel_key = d_key.clone();
                            let row_handler = search.on_row.clone();
                            let mut draft_item = div().relative()
                                .child(crate::views::sidebar_selection::row_anchor(search.selection.clone(), d_key.clone()))
                                .id("drawer_draft_item")
                                .debug_selector(|| "drawer_draft_item".to_string())
                                .group("drawer_draft_row")
                                .w_full()
                                .h(ui_rem(28.))
                                .px_2()
                                .rounded(ui_rem(6.))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_size(ui_rem(13.))
                                .font_weight(FontWeight::NORMAL)
                                .when(!is_draft_active, |el| el.hover(move |s| s.bg(hover_bg)))
                                .tooltip(move |_window, cx| {
                                    let t = draft_tooltip_text.clone();
                                    cx.new(|_| TooltipView::new(t, tooltip_colors)).into()
                                })
                                .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
                                    if event.click_count == 2 { cx.stop_propagation(); }
                                    if let Some(handler) = &row_handler { handler(&sel_key, event, true, window, cx); }
                                    else { t_switch_draft(&sel_key, event.click_count == 2, window, cx); }
                                });

                            if is_draft_active {
                                draft_item = draft_item
                                    .text_color(theme.selection_text())
                                    .font_weight(FontWeight::NORMAL);
                            } else {
                                draft_item = draft_item
                                    .text_color(theme.text_primary);
                            }

                            let is_renaming_draft = search.rename_target.as_ref() == Some(&d_key);
                            let draft_item = draft_item
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1p5()
                                        .min_w(ui_rem(0.))
                                        .flex_1()
                                        .overflow_hidden()
                                        .child(
                                            svg()
                                                .path("icons/file.svg")
                                                .size(ui_rem(14.)).flex_shrink_0()
                                                .text_color(if is_draft_active {
                                                    theme.selection_text()
                                                } else {
                                                    theme.text_muted.opacity(0.72)
                                                }),
                                        )
                                        .child(
                                            inline_rename(&d_key, search).unwrap_or_else(|| div()
                                                .flex_1().w_full().min_w(ui_rem(0.)).truncate().child(draft_title).into_any_element()),
                                        ),
                                )
                                .when(!is_renaming_draft, |el| {
                                    el.child(hover_actions_overlay(
                                        "drawer_draft_row",
                                        div().flex().items_center().gap_1().child(draft_close_btn),
                                        false,
                                        is_draft_active,
                                        theme,
                                    ))
                                });

                            content = content.child(draft_item);
                            }
                        }

                        // ==========================================
                        // 2. Section 2: Workspace Roots Group (工作区多根组)
                        // ==========================================
                        let mut roots_section = div()
                            .id("drawer_roots_section").debug_selector(|| "drawer_roots_section".into())
                            .flex()
                            .flex_col()
                            .gap_1();

                        if workspace_roots.is_empty() {
                            roots_section = roots_section.child(
                                div()
                                    .px_2()
                                    .py_2()
                                    .flex()
                                    .items_center()
                                    .text_size(ui_rem(12.))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(theme.text_muted)
                                    .child(strings.workspace_empty),
                            );
                        } else {
                            let mut root_order: Vec<_> = workspace_roots.iter().enumerate().collect();
                            root_order.sort_by_key(|(_, root)| pin_rank(&search.pinned_paths, &root.path));
                            for (root_idx, root) in root_order {
                                if search.hidden_paths.iter().any(|p| root.path.starts_with(p)) { continue; }
                                let root_path_str = root.path.to_string_lossy().to_string();
                                let root_tooltip_mtime = root.mtime.clone();
                                let root_short_date = root.mtime.as_deref().and_then(format_short_month_day).map(str::to_string);
                                let root_name = root_label(workspace_roots, root_idx);
                                let is_missing = root.is_missing;
                                let is_deferred = root.deferred;
                                let is_expanded = root.is_expanded;
                                let sample = search
                                    .folder_motions
                                    .get(&root.path)
                                    .copied()
                                    .unwrap_or(crate::views::motion::SpringSample {
                                        value: if is_expanded { 1.0 } else { 0.0 },
                                        velocity: 0.0,
                                        running: false,
                                    });
                                let root_key = DocKey::Path(root.path.clone());
                                let select_directory = search.on_select_directory.clone();
                                let name_handler = search.on_row.clone();
                                let select_path = root.path.clone();
                                let is_truncated = root.truncated;
                                let on_toggle_r = on_toggle_root.clone();
                                let icon_handler = search.on_row.clone();
                                let icon_key = root_key.clone();
                                let on_refresh_r = on_refresh_root.clone();

                                let row_handler = search.on_row.clone();
                                let row_key = root_key.clone();
                                let hover_bg = theme.hover_bg();
                                let btn_hover_bg = theme.text_primary.opacity(0.10);
                                let mut root_header = div().relative()
                                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                                        if let Some(handler) = &row_handler { handler(&row_key, event, false, window, cx); }
                                    })
                                    .id(SharedString::from(format!("drawer_root_header_{}", root_idx)))
                                    .debug_selector(move || format!("drawer_root_header_{root_idx}"))

                                    .group("drawer_root_row")
                                    .w_full()
                                    .h(ui_rem(TREE_DIR_ROW_H))
                                    .px_2()
                                    .rounded(ui_rem(6.))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .text_size(ui_rem(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .hover(move |s| s.bg(hover_bg))

                                    .tooltip(move |_window, cx| {
                                        let t = root_path_str.clone();
                                        let sub = root_tooltip_mtime.clone();
                                        cx.new(|_| TooltipView::with_subtitle(t, sub, tooltip_colors)).into()
                                    });

                                let folder_icon = if is_expanded {
                                    "icons/folder-open.svg"
                                } else {
                                    "icons/folder.svg"
                                };
                                let closed_icon_color = if is_missing {
                                    theme.text_muted
                                } else {
                                    theme.text_primary.opacity(0.65)
                                };
                                let open_icon_color = if is_missing {
                                    theme.text_muted
                                } else {
                                    theme.text_primary.opacity(0.78)
                                };
                                let root_icon_color = crate::views::motion::lerp_hsla(
                                    closed_icon_color,
                                    open_icon_color,
                                    sample.value,
                                );
                                let mut root_folder_svg = svg()
                                    .path(folder_icon)
                                    .size(ui_rem(14.))
                                    .flex_shrink_0()
                                    .text_color(root_icon_color);
                                let overshoot = (sample.value - 1.0).max(0.0);
                                if sample.running && overshoot > 0.001 {
                                    let scale = 1.0 + (overshoot * 1.4).min(0.10);
                                    root_folder_svg = root_folder_svg
                                        .with_transformation(Transformation::scale(size(scale, scale)));
                                }

                                let title_row = div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .w_full()
                                    .min_w(ui_rem(0.))
                                    .h(ui_rem(20.))
                                    .line_height(ui_rem(20.))
                                    .child(
                                        div().id(SharedString::from(format!("drawer_root_toggle_{root_idx}")))
                                            .debug_selector(move || format!("drawer_root_toggle_{root_idx}"))
                                            .size(ui_rem(16.)).flex_shrink_0().flex().items_center().justify_center()
                                            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                                                cx.stop_propagation();
                                                if let Some(handler) = &icon_handler { handler(&icon_key, event, false, window, cx); }
                                                else if !is_missing { on_toggle_r(root_idx, window, cx); }
                                            })
                                            .child(root_folder_svg),
                                    )
                                    .child(
                                        inline_rename(&root_key, search).unwrap_or_else(|| div()
                                            .id(SharedString::from(format!("drawer_root_name_{root_idx}")))
                                            .debug_selector(move || format!("drawer_root_name_{root_idx}"))
                                            .flex_1().w_full().min_w(ui_rem(0.)).truncate().text_size(ui_rem(13.)).font_weight(FontWeight::MEDIUM)
                                            .text_color(if is_missing { theme.text_muted } else { theme.text_primary })
                                            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                                                cx.stop_propagation();
                                                if let Some(handler) = &name_handler { handler(&DocKey::Path(select_path.clone()), event, true, window, cx); }
                                                else if let Some(select) = &select_directory { select(&select_path, event.click_count == 2, window, cx); }
                                            }).child(root_name).into_any_element()),
                                    )
                                    .when(is_missing, |d| {
                                        d.child(
                                            div()
                                                .flex_shrink_0()
                                                .text_size(ui_rem(10.))
                                                .text_color(theme.text_muted)
                                                .child(format!("({})", strings.missing_root)),
                                        )
                                    })
                                    .when(is_deferred, |d| {
                                        d.child(
                                            div()
                                                .flex_shrink_0()
                                                .text_size(ui_rem(10.))
                                                .text_color(theme.accent)
                                                .child(format!("({})", strings.deferred_hint)),
                                        )
                                    });

                                let mut left_part = div()
                                    .flex()
                                    .flex_col()
                                    .justify_center()
                                    .gap(ui_rem(2.))
                                    .min_w(ui_rem(0.))
                                    .flex_1()
                                    .overflow_hidden()
                                    .child(title_row);

                                if let Some(mm_dd) = root_short_date {
                                    left_part = left_part.child(
                                        div()
                                            .w_full()
                                            .min_w(ui_rem(0.))
                                            .pl(ui_rem(22.))
                                            .truncate()
                                            .text_size(ui_rem(12.))
                                            .line_height(ui_rem(16.))
                                            .font_weight(FontWeight::NORMAL)
                                            .text_color(theme.text_muted.opacity(0.82))
                                            .child(mm_dd),
                                    );
                                }

                                let on_new_file_root = on_new_file_in_dir.clone();
                                let root_dir_path = root.path.clone();
                                let is_pinned = search.pinned_paths.contains(&root.path);
                                let is_renaming_root = search.rename_target.as_ref() == Some(&root_key);
                                let root_hover_actions = div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(path_actions(root.path.clone(), search, theme, strings))
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("btn_new_file_root_{}", root_idx)))
                                            .w(ui_rem(16.))
                                            .h(ui_rem(16.))
                                            .rounded(ui_rem(3.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_size(ui_rem(12.))
                                            .text_color(theme.text_muted)
                                            .hover(move |s| s.bg(btn_hover_bg).text_color(theme.text_primary))
                                            .tooltip(move |_window, cx| {
                                                let t = strings.new_file.to_string();
                                                cx.new(|_| TooltipView::new(t, tooltip_colors)).into()
                                            })
                                            .on_mouse_down(MouseButton::Left, move |_e, window, cx| {
                                                cx.stop_propagation();
                                                on_new_file_root(&root_dir_path, window, cx);
                                            })
                                            .child("+"),
                                    );

                                root_header = root_header
                                    .child(left_part)
                                    .when(is_pinned, |el| {
                                        el.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .flex_shrink_0()
                                                .child(pin_badge(&root.path, search, theme, strings)),
                                        )
                                    })
                                    .when(!is_renaming_root, |el| {
                                        el.child(hover_actions_overlay(
                                            "drawer_root_row",
                                            root_hover_actions,
                                            is_pinned,
                                            false,
                                            theme,
                                        ))
                                    });
                                let mut root_group = div().flex().flex_col();
                                root_group = root_group.child(path_context_menu(root_header, root.path.clone(), true, search, theme, strings));

                                let mut closing_search = search.clone();
                                if !is_expanded && !is_missing {
                                    if let Some(file) = retained_file(&root.tree, &root.path, search) {
                                        let mut retained = Vec::new();
                                        render_file_tree_nodes(std::slice::from_ref(&file), 0, root_idx, open_docs, active_key,
                                            theme, strings, &search.search_query, search, &on_toggle_folder, &on_new_file_in_dir,
                                            &on_select_file, &on_rename_file, &on_close_doc, &mut retained);
                                        if !retained.is_empty() {
                                            root_group = root_group.child(div().pt_1().flex().flex_col().gap_1().children(retained));
                                        }
                                        closing_search.hidden_paths.push(file.path);
                                    }
                                }
                                if (is_expanded || sample.running || sample.value > 0.0) && !is_missing {
                                    let mut root_children_container = div().flex().flex_col().gap_1();

                                    if root.tree.is_empty() && !is_deferred {
                                        root_children_container = root_children_container.child(
                                            div()
                                                .pl(ui_rem(24.))
                                                .py_1()
                                                .text_size(ui_rem(11.))
                                                .text_color(theme.text_muted)
                                                .child(strings.no_markdown_files),
                                        );
                                    } else {
                                        let mut tree_elements = Vec::new();
                                        render_file_tree_nodes(
                                            &root.tree,
                                            0,
                                            root_idx,
                                            open_docs,
                                            active_key,
                                            theme,
                                            strings,
                                            &search.search_query,
                                            &closing_search,
                                            &on_toggle_folder,
                                            &on_new_file_in_dir,
                                            &on_select_file,
                                            &on_rename_file,
                                            &on_close_doc,
                                            &mut tree_elements,
                                        );
                                        root_children_container = root_children_container.children(tree_elements);
                                    }

                                    if is_truncated {
                                        let on_refresh = on_refresh_r.clone();
                                        root_children_container = root_children_container.child(
                                            div()
                                                .id(SharedString::from(format!("btn_retry_truncated_{}", root_idx)))
                                                .pl(ui_rem(24.))
                                                .pr_2()
                                                .py_1()
                                                .rounded(ui_rem(4.))
                                                .cursor_pointer()
                                                .flex()
                                                .items_center()
                                                .gap_1p5()

                                                .tooltip(move |_window, cx| {
                                                    let t = strings.retry_scan.to_string();
                                                    cx.new(|_| TooltipView::new(t, tooltip_colors)).into()
                                                })
                                                .on_mouse_down(MouseButton::Left, move |_e, window, cx| {
                                                    cx.stop_propagation();
                                                    on_refresh(root_idx, window, cx);
                                                })
                                                .child(
                                                    div()
                                                        .text_size(ui_rem(11.))
                                                        .text_color(theme.text_muted)
                                                        .child(format!("({})", strings.truncated_hint)),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(ui_rem(11.))
                                                        .font_weight(FontWeight::NORMAL)
                                                        .text_color(theme.accent)
                                                        .child(format!("· {}", strings.retry_scan)),
                                                ),
                                        );
                                    }

                                    root_group = root_group.child(fading_children(
                                        root_children_container,
                                        is_expanded,
                                        sample,
                                        root.path.clone(),
                                        search.drawer_width,
                                        search.max_reveal_height,
                                    ));
                                }
                                roots_section = roots_section.child(root_group);
                            }
                        }

                        content = content.child(roots_section);

                        // ==========================================
                        // 3. Section 3: Loose Files Group (外部文件组)
                        // ==========================================
                        let loose_file_paths: Vec<&PathBuf> = loose_docs
                            .iter()
                            .filter_map(|k| match k {
                                DocKey::Path(p) => {
                                    if search.hidden_paths.iter().any(|hidden| p.starts_with(hidden)) { return None; }
                                    if !search.search_query.is_empty() {
                                        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                                        if !name.to_lowercase().contains(&search.search_query.to_lowercase()) {
                                            return None;
                                        }
                                    }
                                    Some(p)
                                }
                                DocKey::Scratch(_) => None,
                            })
                            .collect();
                        let mut loose_file_paths = loose_file_paths;
                        loose_file_paths.sort_by_key(|p| pin_rank(&search.pinned_paths, p));

                        if !loose_file_paths.is_empty() {
                            let mut loose_section = div()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .child(
                                    div()
                                        .px_2()
                                        .pt_3()
                                        .pb_0p5()
                                        .text_size(ui_rem(11.))
                                        .font_weight(FontWeight::NORMAL)
                                        .text_color(theme.text_muted)
                                        .child(strings.loose_files),
                                );

                            for (idx, p) in loose_file_paths.iter().enumerate() {
                                let target_key = DocKey::Path((*p).clone());
                                let is_active = active_key == Some(&target_key);
                                let file_name = p
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or(strings.untitled_file)
                                    .to_string();
                                let tooltip_path = p.to_string_lossy().to_string();
                                let on_select = on_select_doc.clone();
                                let on_close = on_close_doc.clone();
                                let sel_key = target_key.clone();
                                let close_key = target_key.clone();

                                let row_handler = search.on_row.clone();
                                let hover_bg = theme.hover_bg();
                                let btn_hover_bg = theme.text_primary.opacity(0.10);
                                let mut item = div().relative()
                                    .child(crate::views::sidebar_selection::row_anchor(search.selection.clone(), target_key.clone()))
                                    .id(SharedString::from(format!("drawer_loose_file_{}", idx)))
                                    .group("drawer_loose_file_row")
                                    .w_full()
                                    .h(ui_rem(34.))
                                    .px_2()
                                    .rounded(ui_rem(6.))
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .text_size(ui_rem(13.))
                                    .font_weight(FontWeight::NORMAL)
                                    .when(!is_active, |el| el.hover(move |s| s.bg(hover_bg)))
                                    .tooltip(move |_window, cx| {
                                        let t = tooltip_path.clone();
                                        cx.new(|_| TooltipView::new(t, tooltip_colors)).into()
                                    })
                                    .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
                                        if event.click_count == 2 { cx.stop_propagation(); }
                                        if let Some(handler) = &row_handler { handler(&sel_key, event, true, window, cx); }
                                        else { on_select(&sel_key, event.click_count == 2, window, cx); }
                                    });

                                if is_active {
                                    item = item
                                        .text_color(theme.selection_text())
                                        .font_weight(FontWeight::NORMAL);
                                } else {
                                    item = item
                                        .text_color(theme.text_primary);
                                }

                                let left_part = div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .min_w(ui_rem(0.))
                                    .flex_1()
                                    .overflow_hidden()
                                    .child(
                                        svg()
                                            .path("icons/file.svg")
                                            .size(ui_rem(14.)).flex_shrink_0()
                                            .text_color(if is_active {
                                                theme.selection_text()
                                            } else {
                                                theme.text_muted.opacity(0.72)
                                            }),
                                    )
                                    .child(
                                        inline_rename(&target_key, search).unwrap_or_else(|| div()
                                            .flex_1().w_full().min_w(ui_rem(0.)).truncate().child(file_name).into_any_element()),
                                    );

                                let close_btn = div()
                                    .id(SharedString::from(format!("btn_close_loose_file_{}", idx)))
                                    .w(ui_rem(16.))
                                    .h(ui_rem(16.))
                                    .rounded(ui_rem(3.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(ui_rem(12.))
                                    .text_color(theme.text_muted)
                                    .tooltip(move |_, cx| cx.new(|_| TooltipView::new(strings.trash_file.to_string(), tooltip_colors)).into())
                                    .hover(move |s| s.bg(btn_hover_bg).text_color(theme.text_primary))
                                    .on_mouse_down(MouseButton::Left, move |_e, window, cx| {
                                        cx.stop_propagation();
                                        on_close(&close_key, window, cx);
                                    })
                                    .child("×");

                                let is_pinned = search.pinned_paths.contains(*p);
                                let is_renaming = search.rename_target.as_ref() == Some(&target_key);
                                let hover_actions = if search.on_trash_directory.is_some() {
                                    path_actions((*p).clone(), search, theme, strings)
                                } else {
                                    div().flex().items_center().gap_1().child(close_btn)
                                };
                                let row_el = item
                                    .child(left_part)
                                    .when(is_pinned, |el| {
                                        el.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .flex_shrink_0()
                                                .child(pin_badge(p, search, theme, strings)),
                                        )
                                    })
                                    .when(!is_renaming, |el| {
                                        el.child(hover_actions_overlay(
                                            "drawer_loose_file_row",
                                            hover_actions,
                                            is_pinned,
                                            is_active,
                                            theme,
                                        ))
                                    });
                                loose_section = loose_section.child(path_context_menu(row_el, (*p).clone(), false, search, theme, strings));
                            }

                            content = content.child(loose_section);
                        }

                        if search.undo_available {
                            if let Some(undo) = &search.on_undo {
                                let undo = undo.clone();
                                content = content.child(div().id("sidebar_undo").h(ui_rem(28.)).px_2().flex().items_center()
                                    .text_size(ui_rem(13.)).text_color(theme.text_primary).cursor_pointer()
                                    .on_mouse_down(MouseButton::Left, move |_,window,cx| undo(window,cx))
                                    .gap_1p5()
                                    .child(svg().path("icons/undo.svg").size(ui_rem(14.)).text_color(theme.text_muted))
                                    .child(strings.undo_sidebar_remove)
                                    .child(div().text_size(ui_rem(11.)).text_color(theme.text_muted).child(if cfg!(target_os = "macos") { "⌘⌥Z / Ctrl+Alt+Z" } else { "Ctrl+Alt+Z" })));
                            }
                        }
                        content.into_any_element()
                    }
                    DrawerTab::Outline => {
                        if headings.is_empty() {
                            div()
                                .p_4()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(strings.outline_empty)
                                .into_any_element()
                        } else {
                            let outline_tree = build_outline_tree(headings);
                            let min_level = headings.iter().map(|h| h.level).min().unwrap_or(1);
                            let mut outline_elements = Vec::new();
                            render_outline_nodes(
                                &outline_tree,
                                min_level,
                                theme,
                                tooltip_colors,
                                search,
                                &on_select_heading,
                                &mut outline_elements,
                            );
                            div()
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .children(outline_elements)
                                .into_any_element()
                        }
                    }
                }),
        )
}

pub fn render_input(input: &Entity<SearchInput>, title: bool) -> gpui_component::input::Input {
    // Input::h only configures multiline editors; single-line frames need Styled::h.
    Styled::h(gpui_component::input::Input::new(input), ui_rem(24.))
        .appearance(false).bordered(false).focus_bordered(false)
        .w_full().min_w(ui_rem(0.)).px_0().py_0()
        .line_height(ui_rem(if title { 24. } else { 20. }))
        .text_size(ui_rem(if title { 18. } else { 13. }))
        .font_family(crate::platform::ui_font())
        .font_weight(if title { FontWeight::BOLD } else { FontWeight::NORMAL })
}

fn inline_rename(key: &DocKey, params: &DrawerSearchParams) -> Option<AnyElement> {
    if params.rename_target.as_ref() != Some(key) { return None; }
    let input = params.rename_input.as_ref()?;
    Some(div().id("sidebar_rename_box").debug_selector(|| "sidebar_rename_box".into())
        .key_context("InlineRename")
        .min_w(ui_rem(0.)).w_full().h(ui_rem(20.))
        .text_size(ui_rem(13.)).font_weight(FontWeight::NORMAL).line_height(ui_rem(20.))
        .child(Styled::h(render_input(input, false), ui_rem(20.)))
        .when_some(params.on_cancel_rename.clone(), |el, cancel| {
            el.on_mouse_down_out(move |_, window, cx| cancel(window, cx))
        }).into_any_element())
}

const TREE_DIR_ROW_H: f32 = 48.0;
const TREE_FILE_ROW_H: f32 = 48.0;
const TREE_BASE_PL: f32 = 8.0;
const TREE_DEPTH_INDENT: f32 = 16.0;

/// Extracts `MM/DD` from `"YYYY/MM/DD HH:mm"` for compact two-line sidebar timestamps.
pub fn format_short_month_day(mtime: &str) -> Option<&str> {
    if mtime.is_empty() {
        return None;
    }
    if mtime.len() >= 10
        && mtime.is_char_boundary(5)
        && mtime.is_char_boundary(10)
        && &mtime[4..5] == "/"
        && &mtime[7..8] == "/"
    {
        return Some(&mtime[5..10]);
    }
    Some(mtime)
}

/// Native measured reveal owns height; settled closed children are not built.
fn fading_children(
    children: Div,
    expanded: bool,
    sample: crate::views::motion::SpringSample,
    path: PathBuf,
    width_hint: f32,
    max_animated_height: Option<f32>,
) -> AnyElement {
    let wrapped = div().w_full().pt_1().child(children.w_full());
    // Settled content participates in normal layout, without reveal masks.
    // Must check `!sample.running` so spring overshoot above 1.0 is not cut off!
    if expanded && !sample.running {
        return wrapped.into_any_element();
    }
    let width_hint = if width_hint > 0.0 { width_hint } else { 240.0 };
    let animated = wrapped
        .flex_shrink_0()
        .opacity(crate::views::motion::folder_content_opacity(sample.value, expanded));
    div()
        .relative()
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .child(crate::views::motion::FolderReveal::new(
            SharedString::from(format!("folder-reveal:{}", path.display())),
            sample.value,
            width_hint,
            max_animated_height,
            animated,
        ))
        .when(!expanded, |el| {
            el.child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation()),
            )
        })
        .into_any_element()
}

pub fn folder_has_retained_file(
    nodes: &[FileTreeNode],
    parent: &std::path::Path,
    selection: &crate::views::sidebar_selection::SharedSelection,
    hidden_paths: &[PathBuf],
) -> bool {
    let selected = {
        let selection = selection.lock().unwrap();
        if selection.selected.len() != 1 {
            return false;
        }
        let Some(path) = selection.selected.iter().next().and_then(|k| k.as_path()) else {
            return false;
        };
        path.clone()
    };
    if !selected.starts_with(parent) || hidden_paths.iter().any(|path| selected.starts_with(path)) {
        return false;
    }
    fn exists(nodes: &[FileTreeNode], path: &std::path::Path) -> bool {
        for node in nodes {
            if !node.is_dir && node.path == path {
                return true;
            }
            if node.is_dir && path.starts_with(&node.path) && exists(&node.children, path) {
                return true;
            }
        }
        false
    }
    exists(nodes, &selected)
}

pub fn visible_folder_rows(
    nodes: &[FileTreeNode],
    search_query: &str,
    hidden_paths: &[PathBuf],
) -> usize {
    let q_lower = search_query.to_lowercase();
    fn count(nodes: &[FileTreeNode], q_lower: &str, hidden_paths: &[PathBuf]) -> usize {
        nodes
            .iter()
            .filter(|n| !hidden_paths.iter().any(|p| n.path.starts_with(p)))
            .map(|n| {
                if n.is_dir {
                    if !q_lower.is_empty() && !dir_matches_search(n, q_lower) {
                        0
                    } else {
                        1 + if n.is_expanded {
                            count(&n.children, q_lower, hidden_paths)
                        } else {
                            0
                        }
                    }
                } else if q_lower.is_empty() || n.name.to_lowercase().contains(q_lower) {
                    1
                } else {
                    0
                }
            })
            .sum()
    }
    count(nodes, &q_lower, hidden_paths)
}

/// A collapsed folder keeps only the singly selected file, with its real relative path.
/// The projection is display-only: the tree, file identity and rename target stay intact.
fn retained_file(nodes: &[FileTreeNode], parent: &std::path::Path, params: &DrawerSearchParams) -> Option<FileTreeNode> {
    let selected = {
        let selection = params.selection.lock().unwrap();
        if selection.selected.len() != 1 { return None; }
        selection.selected.iter().next()?.as_path()?.clone()
    };
    if !selected.starts_with(parent) || params.hidden_paths.iter().any(|path| selected.starts_with(path)) { return None; }
    fn find(nodes: &[FileTreeNode], path: &std::path::Path) -> Option<FileTreeNode> {
        for node in nodes {
            if !node.is_dir && node.path == path { return Some(node.clone()); }
            if node.is_dir && path.starts_with(&node.path) {
                if let Some(file) = find(&node.children, path) { return Some(file); }
            }
        }
        None
    }
    let mut node = find(nodes, &selected)?;
    node.name = selected.strip_prefix(parent).ok()?.to_string_lossy().into_owned();
    Some(node)
}

fn dir_matches_search(node: &FileTreeNode, q_lower: &str) -> bool {
    if node.name.to_lowercase().contains(q_lower) {
        return true;
    }
    crate::state::node_tree_has_match(&node.children, q_lower)
}

fn render_file_tree_nodes(
    nodes: &[FileTreeNode],
    depth: usize,
    root_idx: usize,
    open_docs: &[OpenDoc],
    active_key: Option<&DocKey>,
    theme: &ThemeColors,
    strings: &'static I18nStrings,
    search_query: &str,
    params: &DrawerSearchParams,
    on_toggle_folder: &Arc<dyn Fn(usize, &PathBuf, &mut Window, &mut App)>,
    on_new_file_in_dir: &Arc<dyn Fn(&PathBuf, &mut Window, &mut App)>,
    on_select_file: &Arc<dyn Fn(&PathBuf, &mut Window, &mut App)>,
    on_rename_file: &Arc<dyn Fn(&PathBuf, &mut Window, &mut App)>,
    on_close_doc: &Arc<dyn Fn(&DocKey, &mut Window, &mut App)>,
    out: &mut Vec<AnyElement>,
) {
    let q_lower = search_query.to_lowercase();
    let tooltip_colors = theme.tooltip_colors();
    let mut order: Vec<(usize, &FileTreeNode)> = nodes.iter().enumerate().collect();
    // Pinned entries lead their folder in pin order; the rest keep folders-then-files scan order.
    order.sort_by_key(|(_, node)| pin_rank(&params.pinned_paths, &node.path));
    for (node_idx, node) in order {
        if params.hidden_paths.iter().any(|p| node.path.starts_with(p)) { continue; }
        let row_pl = TREE_BASE_PL + (depth as f32 + 1.0) * TREE_DEPTH_INDENT;
        if node.is_dir {
            if !search_query.is_empty() && !dir_matches_search(node, &q_lower) {
                continue;
            }
            let p = node.path.clone();
            let on_toggle = on_toggle_folder.clone();
            let icon_handler = params.on_row.clone();
            let icon_key = DocKey::Path(node.path.clone());
            let is_expanded = node.is_expanded;
            let sample = params
                .folder_motions
                .get(&node.path)
                .copied()
                .unwrap_or(crate::views::motion::SpringSample {
                    value: if is_expanded { 1.0 } else { 0.0 },
                    velocity: 0.0,
                    running: false,
                });
            let folder_name = node.name.clone();
            let tooltip_folder = folder_name.clone();
            let tooltip_mtime = node.mtime.clone();
            let short_date = node.mtime.as_deref().and_then(format_short_month_day).map(str::to_string);
            let key = DocKey::Path(node.path.clone());
            let select_directory = params.on_select_directory.clone();
            let name_handler = params.on_row.clone();
            let select_path = node.path.clone();
            let toggle_selector = format!("drawer_dir_toggle:{}", node.path.display());
            let name_selector = format!("drawer_dir_name:{}", node.path.display());

            let folder_icon = if is_expanded {
                "icons/folder-open.svg"
            } else {
                "icons/folder.svg"
            };
            let is_dimmed = !node.has_notes;
            let closed_icon_color = if is_dimmed {
                theme.text_muted.opacity(0.55)
            } else {
                theme.text_primary.opacity(0.62)
            };
            let open_icon_color = if is_dimmed {
                theme.text_muted.opacity(0.55)
            } else {
                theme.text_primary.opacity(0.76)
            };
            let dir_icon_color = crate::views::motion::lerp_hsla(
                closed_icon_color,
                open_icon_color,
                sample.value,
            );
            let mut dir_folder_svg = svg()
                .path(folder_icon)
                .size(ui_rem(14.))
                .flex_shrink_0()
                .text_color(dir_icon_color);
            let overshoot = (sample.value - 1.0).max(0.0);
            if sample.running && overshoot > 0.001 {
                let scale = 1.0 + (overshoot * 1.4).min(0.10);
                dir_folder_svg =
                    dir_folder_svg.with_transformation(Transformation::scale(size(scale, scale)));
            }
            let (dir_text_color, dir_font_weight) = if is_dimmed {
                (theme.text_muted.opacity(0.78), FontWeight::NORMAL)
            } else {
                (theme.text_primary, FontWeight::MEDIUM)
            };

            let dir_date_color = if is_dimmed {
                theme.text_muted.opacity(0.62)
            } else {
                theme.text_muted.opacity(0.82)
            };

            let title_row = div()
                .flex()
                .items_center()
                .gap_1p5()
                .w_full()
                .min_w(ui_rem(0.))
                .h(ui_rem(20.))
                .line_height(ui_rem(20.))
                .child(
                    div().id(SharedString::from(toggle_selector.clone())).debug_selector(move || toggle_selector.clone())
                        .size(ui_rem(16.)).flex_shrink_0().flex().items_center().justify_center()
                        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                            cx.stop_propagation();
                            if let Some(handler) = &icon_handler { handler(&icon_key, event, false, window, cx); }
                            else { on_toggle(root_idx, &p, window, cx); }
                        })
                        .child(dir_folder_svg),
                )
                .child(
                    inline_rename(&key, params).unwrap_or_else(|| div()
                        .id(SharedString::from(name_selector.clone())).debug_selector(move || name_selector.clone())
                        .flex_1().w_full().min_w(ui_rem(0.)).truncate()
                        .text_size(ui_rem(13.))
                        .text_color(dir_text_color)
                        .font_weight(dir_font_weight)
                        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                            cx.stop_propagation();
                            if let Some(handler) = &name_handler { handler(&DocKey::Path(select_path.clone()), event, true, window, cx); }
                                                else if let Some(select) = &select_directory { select(&select_path, event.click_count == 2, window, cx); }
                        }).child(folder_name).into_any_element()),
                );

            let mut left_part = div()
                .flex()
                .flex_col()
                .justify_center()
                .gap(ui_rem(2.))
                .min_w(ui_rem(0.))
                .flex_1()
                .overflow_hidden()
                .child(title_row);

            if let Some(mm_dd) = short_date {
                left_part = left_part.child(
                    div()
                        .w_full()
                        .min_w(ui_rem(0.))
                        .pl(ui_rem(22.))
                        .truncate()
                        .text_size(ui_rem(12.))
                        .line_height(ui_rem(16.))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(dir_date_color)
                        .child(mm_dd),
                );
            }

            let on_new_file_dir = on_new_file_in_dir.clone();
            let dir_path = node.path.clone();
            let is_pinned = params.pinned_paths.contains(&node.path);
            let is_renaming = params.rename_target.as_ref() == Some(&key);
            let btn_hover_bg = theme.text_primary.opacity(0.10);
            let dir_hover_actions = div()
                .flex()
                .items_center()
                .gap_1()
                .child(path_actions(node.path.clone(), params, theme, strings))
                .child(
                    div()
                        .id(SharedString::from(format!("btn_new_file_dir_{}_{}_{}", root_idx, depth, node_idx)))
                        .w(ui_rem(16.))
                        .h(ui_rem(16.))
                        .rounded(ui_rem(3.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(ui_rem(12.))
                        .text_color(theme.text_muted)
                        .hover(move |s| s.bg(btn_hover_bg).text_color(theme.text_primary))
                        .tooltip(move |_window, cx| {
                            let t = strings.new_file.to_string();
                            cx.new(|_| TooltipView::new(t, tooltip_colors)).into()
                        })
                        .on_mouse_down(MouseButton::Left, move |_e, window, cx| {
                            cx.stop_propagation();
                            on_new_file_dir(&dir_path, window, cx);
                        })
                        .child("+"),
                );

            let row_handler = params.on_row.clone();
            let row_key = key.clone();
            let hover_bg = theme.hover_bg();
            let mut dir_group = div().flex().flex_col();
            dir_group = dir_group.child(
                path_context_menu(div().relative()
                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                        if let Some(handler) = &row_handler { handler(&row_key, event, false, window, cx); }
                    })
                    .id(SharedString::from(format!("drawer_tree_dir_{}_{}_{}", root_idx, depth, node_idx)))
                    .group("drawer_dir_row")
                    .w_full()
                    .h(ui_rem(TREE_DIR_ROW_H))
                    .pl(ui_rem(row_pl))
                    .pr_2()
                    .rounded(ui_rem(6.))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(ui_rem(13.))
                    .font_weight(dir_font_weight)
                    .text_color(dir_text_color)
                    .hover(move |s| s.bg(hover_bg))
                    .tooltip(move |_window, cx| {
                        let t = tooltip_folder.clone();
                        let sub = tooltip_mtime.clone();
                        cx.new(|_| TooltipView::with_subtitle(t, sub, tooltip_colors)).into()
                    })
                    .child(left_part)
                    .when(is_pinned, |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .flex_shrink_0()
                                .child(pin_badge(&node.path, params, theme, strings)),
                        )
                    })
                    .when(!is_renaming, |el| {
                        el.child(hover_actions_overlay(
                            "drawer_dir_row",
                            dir_hover_actions,
                            is_pinned,
                            false,
                            theme,
                        ))
                    }), node.path.clone(), true, params, theme, strings),
            );

            let mut closing_params = params.clone();
            if !is_expanded {
                if let Some(file) = retained_file(&node.children, &node.path, params) {
                    let mut retained = Vec::new();
                    render_file_tree_nodes(std::slice::from_ref(&file), depth + 1, root_idx, open_docs, active_key,
                        theme, strings, search_query, params, on_toggle_folder, on_new_file_in_dir,
                        on_select_file, on_rename_file, on_close_doc, &mut retained);
                    if !retained.is_empty() {
                        dir_group = dir_group.child(div().pt_1().flex().flex_col().gap_1().children(retained));
                    }
                    closing_params.hidden_paths.push(file.path);
                }
            }
            if is_expanded || sample.running || sample.value > 0.0 {
                let mut children = Vec::new();
                render_file_tree_nodes(
                    &node.children,
                    depth + 1,
                    root_idx,
                    open_docs,
                    active_key,
                    theme,
                    strings,
                    search_query,
                    &closing_params,
                    on_toggle_folder,
                    on_new_file_in_dir,
                    on_select_file,
                    on_rename_file,
                    on_close_doc,
                    &mut children,
                );
                if !children.is_empty() {
                    dir_group = dir_group.child(fading_children(
                        div().flex().flex_col().gap_1().children(children),
                        is_expanded,
                        sample,
                        node.path.clone(),
                        params.drawer_width,
                        params.max_reveal_height,
                    ));
                }
            }
            out.push(dir_group.into_any_element());
        } else {
            if !search_query.is_empty() && !node.name.to_lowercase().contains(&q_lower) {
                continue;
            }
            let p = node.path.clone();
            let target_key = DocKey::Path(p.clone());
            let is_active = active_key == Some(&target_key);

            let file_name = node.name.clone();
            let tooltip_name = file_name.clone();
            let tooltip_mtime = node.mtime.clone();
            let short_date = node.mtime.as_deref().and_then(format_short_month_day).map(str::to_string);
            let on_select = on_select_file.clone();
            let on_rename = on_rename_file.clone();
            let on_close = on_close_doc.clone();
            let rename_path = p.clone();
            let selector = format!("drawer_file:{}", p.display());
            let close_key = target_key.clone();

            let row_handler = params.on_row.clone();
            let row_key = target_key.clone();
            let hover_bg = theme.hover_bg();
            let btn_hover_bg = theme.text_primary.opacity(0.10);
            let mut item = div().relative()
                .child(crate::views::sidebar_selection::row_anchor(params.selection.clone(), target_key.clone()))
                .id(SharedString::from(format!("drawer_tree_file:{}", p.display())))
                .debug_selector(move || selector.clone())
                .group("drawer_file_row")
                .w_full()
                .h(ui_rem(TREE_FILE_ROW_H))
                .pl(ui_rem(row_pl))
                .pr_2()
                .rounded(ui_rem(6.))
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_between()
                .text_size(ui_rem(13.))
                .font_weight(FontWeight::NORMAL)
                .when(!is_active, |el| el.hover(move |s| s.bg(hover_bg)))
                .tooltip(move |_window, cx| {
                    let t = tooltip_name.clone();
                    let sub = tooltip_mtime.clone();
                    cx.new(|_| TooltipView::with_subtitle(t, sub, tooltip_colors)).into()
                })
                .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    if let Some(handler) = &row_handler {
                        handler(&row_key, event, true, window, cx);
                    } else if event.click_count == 2 {
                        cx.stop_propagation();
                        on_rename(&rename_path, window, cx);
                    } else {
                        on_select(&p, window, cx);
                    }
                });

            if is_active {
                item = item
                    .text_color(theme.selection_text())
                    .font_weight(FontWeight::NORMAL);
            } else {
                item = item
                    .text_color(theme.text_primary);
            }

            let title_el = inline_rename(&target_key, params).unwrap_or_else(|| div()
                .flex_1().w_full().min_w(ui_rem(0.)).truncate().text_size(ui_rem(13.)).child(file_name).into_any_element());

            let file_icon_color = if is_active {
                theme.selection_text()
            } else {
                theme.text_muted.opacity(0.72)
            };
            let file_date_color = if is_active {
                theme.text_muted
            } else {
                theme.text_muted.opacity(0.82)
            };
            let title_row = div()
                .flex()
                .items_center()
                .gap_1p5()
                .w_full()
                .min_w(ui_rem(0.))
                .h(ui_rem(20.))
                .line_height(ui_rem(20.))
                .overflow_hidden()
                .child(div().size(ui_rem(16.)).flex_shrink_0().flex().items_center().justify_center()
                    .child(svg().path("icons/file.svg").size(ui_rem(14.)).flex_shrink_0().text_color(file_icon_color)))
                .child(title_el);
            let mut file_content = div()
                .flex()
                .flex_col()
                .justify_center()
                .gap(ui_rem(2.))
                .flex_1()
                .min_w(ui_rem(0.))
                .overflow_hidden()
                .child(title_row);
            if let Some(mm_dd) = short_date {
                file_content = file_content.child(
                    div()
                        .w_full()
                        .min_w(ui_rem(0.))
                        .pl(ui_rem(22.))
                        .truncate()
                        .text_size(ui_rem(12.))
                        .line_height(ui_rem(16.))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(file_date_color)
                        .child(mm_dd),
                );
            }

            let is_pinned = params.pinned_paths.contains(&node.path);
            let is_renaming = params.rename_target.as_ref() == Some(&target_key);
            let file_hover_actions = if params.on_trash_directory.is_some() {
                path_actions(node.path.clone(), params, theme, strings)
            } else {
                div().flex().items_center().gap_1().child(
                    div()
                        .id(SharedString::from(format!("btn_close_file:{}", node.path.display())))
                        .w(ui_rem(16.))
                        .h(ui_rem(16.))
                        .rounded(ui_rem(3.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(ui_rem(12.))
                        .text_color(theme.text_muted)
                        .tooltip(move |_, cx| cx.new(|_| TooltipView::new(strings.trash_file.to_string(), tooltip_colors)).into())
                        .hover(move |s| s.bg(btn_hover_bg).text_color(theme.text_primary))
                        .on_mouse_down(MouseButton::Left, move |_e, window, cx| {
                            cx.stop_propagation();
                            on_close(&close_key, window, cx);
                        })
                        .child("×"),
                )
            };

            let row_el = item
                .child(file_content)
                .when(is_pinned, |el| {
                    el.child(
                        div()
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            .child(pin_badge(&node.path, params, theme, strings)),
                    )
                })
                .when(!is_renaming, |el| {
                    el.child(hover_actions_overlay(
                        "drawer_file_row",
                        file_hover_actions,
                        is_pinned,
                        is_active,
                        theme,
                    ))
                });
            out.push(path_context_menu(row_el, node.path.clone(), false, params, theme, strings).into_any_element());
        }
    }
}

fn fading_outline_children(
    children: Div,
    expanded: bool,
    sample: crate::views::motion::SpringSample,
    key: &OutlineNodeKey,
    width_hint: f32,
) -> AnyElement {
    let wrapped = div().w_full().pt_0p5().child(children.w_full());
    if expanded && !sample.running {
        return wrapped.into_any_element();
    }
    let width_hint = if width_hint > 0.0 { width_hint } else { 240.0 };
    let animated = wrapped
        .flex_shrink_0()
        .opacity(crate::views::motion::folder_content_opacity(sample.value, expanded));
    div()
        .relative()
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .child(crate::views::motion::FolderReveal::new(
            SharedString::from(format!(
                "outline-reveal:{}:{}:{}",
                key.level, key.occurrence, key.text
            )),
            sample.value,
            width_hint,
            None,
            animated,
        ))
        .when(!expanded, |el| {
            el.child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation()),
            )
        })
        .into_any_element()
}

fn render_outline_nodes(
    nodes: &[OutlineTreeNode],
    min_level: u8,
    theme: &ThemeColors,
    tooltip_colors: crate::theme::TooltipColors,
    params: &DrawerSearchParams,
    on_select_heading: &Arc<dyn Fn(usize, &mut Window, &mut App)>,
    out: &mut Vec<AnyElement>,
) {
    let hover_bg = theme.hover_bg();
    let accent = theme.accent;
    let chevron_color = theme.text_muted.opacity(0.68);
    let chevron_hover_bg = theme.text_primary.opacity(0.08);

    for node in nodes {
        let block_idx = node.block_index;
        let on_jump = on_select_heading.clone();
        let indent = ((node.level.saturating_sub(min_level) as f32) * 12.0).min(48.0);
        let (font_weight, text_color) = match node.level {
            1 => (FontWeight::BOLD, theme.text_primary),
            2 => (FontWeight::NORMAL, theme.text_primary),
            _ => (FontWeight::NORMAL, theme.text_muted),
        };

        let has_children = !node.children.is_empty();
        let is_expanded = !params.collapsed_outline.contains(&node.key);
        let sample = params
            .outline_motions
            .get(&node.key)
            .copied()
            .unwrap_or(crate::views::motion::SpringSample {
                value: if is_expanded { 1.0 } else { 0.0 },
                velocity: 0.0,
                running: false,
            });

        let heading_text = node.text.clone();
        let tooltip_heading = heading_text.clone();

        let disclosure = if has_children {
            let toggle_key = node.key.clone();
            let on_toggle = params.on_toggle_outline.clone();
            let toggle_selector = format!("drawer_heading_toggle:{}", node.index);
            let angle = std::f32::consts::FRAC_PI_2 * sample.value.clamp(-0.05, 1.18);
            div()
                .id(("drawer_heading_toggle", node.index))
                .debug_selector(move || toggle_selector.clone())
                .w(ui_rem(16.))
                .h(ui_rem(16.))
                .rounded(ui_rem(4.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(chevron_hover_bg))
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    if let Some(cb) = &on_toggle {
                        cb(&toggle_key, window, cx);
                    }
                })
                .child(
                    svg()
                        .path("icons/chevron-right.svg")
                        .size(ui_rem(12.))
                        .flex_shrink_0()
                        .text_color(chevron_color)
                        .with_transformation(Transformation::rotate(radians(angle))),
                )
                .into_any_element()
        } else {
            div()
                .w(ui_rem(16.))
                .h(ui_rem(16.))
                .flex_shrink_0()
                .into_any_element()
        };

        let mut outline_group = div().flex().flex_col();
        outline_group = outline_group.child(
            div()
                .id(("drawer_heading_item", node.index))
                .w_full()
                .min_w(ui_rem(0.))
                .pl(ui_rem(indent + 4.0))
                .pr_2()
                .py_1()
                .rounded_md()
                .flex()
                .items_center()
                .gap_1()
                .text_size(ui_rem(13.))
                .line_height(ui_rem(20.))
                .font_weight(font_weight)
                .text_color(text_color)
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg).text_color(accent))
                .tooltip(move |_window, cx| {
                    let t = tooltip_heading.clone();
                    cx.new(|_| TooltipView::new(t, tooltip_colors)).into()
                })
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    on_jump(block_idx, window, cx);
                })
                .child(disclosure)
                .child(
                    div()
                        .flex_1()
                        .w_full()
                        .min_w(ui_rem(0.))
                        .truncate()
                        .child(heading_text),
                ),
        );

        if has_children && (is_expanded || sample.running || sample.value > 0.0) {
            let mut child_elements = Vec::new();
            render_outline_nodes(
                &node.children,
                min_level,
                theme,
                tooltip_colors,
                params,
                on_select_heading,
                &mut child_elements,
            );
            outline_group = outline_group.child(fading_outline_children(
                div().flex().flex_col().gap_0p5().children(child_elements),
                is_expanded,
                sample,
                &node.key,
                params.drawer_width,
            ));
        }
        out.push(outline_group.into_any_element());
    }
}

/// Hover-only action overlay anchored at the right edge of a sidebar row so action buttons
/// never reserve horizontal width or prematurely truncate titles.
fn hover_actions_overlay(
    group: &'static str,
    actions: Div,
    has_pin_badge: bool,
    is_active: bool,
    theme: &ThemeColors,
) -> Div {
    let overlay_bg = if is_active {
        theme.bg.blend(theme.control_selection_bg())
    } else {
        theme.bg.blend(theme.hover_bg())
    };
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .right(ui_rem(if has_pin_badge { 24. } else { 4. }))
        .flex()
        .items_center()
        .gap_1()
        .pl(ui_rem(8.))
        .pr(ui_rem(2.))
        .rounded(ui_rem(6.))
        .bg(overlay_bg)
        .opacity(0.0)
        .group_hover(group, |s| s.opacity(1.0))
        .child(actions)
}

fn render_icon_btn<F>(
    id: impl Into<ElementId>,
    tooltip_text: &str,
    icon_path: &'static str,
    active: bool,
    theme: &ThemeColors,
    handler: F,
) -> impl IntoElement
where
    F: Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
{
    let text = tooltip_text.to_string();
    let tooltip_colors = theme.tooltip_colors();
    let base = div()
        .id(id)
        .tooltip(move |_window, cx| {
            let t = text.clone();
            cx.new(|_| TooltipView::new(t, tooltip_colors)).into()
        })
        .w(ui_rem(28.))
        .h(ui_rem(28.))
        .rounded_md()
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(MouseButton::Left, handler);

    let color = if active { theme.selection_text() } else { theme.text_muted };
    let icon_el = svg().path(icon_path).size(ui_rem(16.)).text_color(color);

    if active {
        // The background is the sliding thumb behind the tab pair (see `SlideThumb`); a
        // lone active button such as an action stays unfilled.
        base.rounded(ui_rem(6.)).child(icon_el)
    } else {
        base.rounded(ui_rem(6.))

            .child(icon_el)
    }
}

/// Sort key that puts pinned paths first, in the order they were pinned.
fn pin_rank(pinned: &[PathBuf], path: &std::path::Path) -> usize {
    pinned.iter().position(|p| p == path).unwrap_or(usize::MAX)
}

/// Pinned marker; clicking it unpins without opening the row.
fn pin_badge(path: &std::path::Path, params: &DrawerSearchParams, theme: &ThemeColors, strings: &'static I18nStrings) -> Stateful<Div> {
    let icon = svg().path("icons/pin.svg").size(ui_rem(12.)).flex_shrink_0().text_color(theme.text_muted);
    let mut badge = div().id(SharedString::from(format!("sidebar_unpin:{}", path.display())))
        .size(ui_rem(16.)).flex().flex_shrink_0().items_center().justify_center().rounded(ui_rem(3.))
        .child(icon);
    if let Some(callback) = params.on_toggle_pin.clone() {
        let target = path.to_path_buf();
        let hover = theme.hover_bg();
        let tooltip_colors = theme.tooltip_colors();
        badge = badge.cursor_pointer().hover(move |s| s.bg(hover))
            .tooltip(move |_, cx| cx.new(|_| TooltipView::new(strings.unpin.to_string(), tooltip_colors)).into())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, window, cx| { cx.stop_propagation(); callback(&target, window, cx); });
    }
    badge
}

fn path_actions(path: PathBuf, params: &DrawerSearchParams, theme: &ThemeColors, strings: &'static I18nStrings) -> Div {
    let mut actions = div().flex().items_center().gap_1().flex_shrink_0();
    let btn_hover_bg = theme.text_primary.opacity(0.10);
    let tooltip_colors = theme.tooltip_colors();
    for (suffix, label, title, callback) in [
        ("remove", "−", strings.remove_from_sidebar, params.on_remove_path.clone()),
    ] {
        if let Some(callback) = callback {
            let target = path.clone();
            actions = actions.child(div().id(SharedString::from(format!("sidebar_{suffix}:{}", path.display())))
                .size(ui_rem(16.)).flex().items_center().justify_center().rounded(ui_rem(3.)).cursor_pointer().text_size(ui_rem(12.))
                .text_color(theme.text_muted)
                .hover(move |s| s.bg(btn_hover_bg).text_color(theme.text_primary))
                .tooltip(move |_,cx| cx.new(|_| TooltipView::new(title.to_string(), tooltip_colors)).into())
                .on_mouse_down(MouseButton::Left,move |_,window,cx| {cx.stop_propagation();callback(&target,window,cx);}).child(label));
        }
    }
    actions
}

fn path_context_menu<E: InteractiveElement + ParentElement + Styled + IntoElement + 'static>(
    element: E, path: PathBuf, is_dir: bool, params: &DrawerSearchParams, theme: &ThemeColors, strings: &'static I18nStrings,
) -> impl IntoElement {
    let pin = params.on_toggle_pin.clone();
    let is_pinned = params.pinned_paths.contains(&path);
    let remove = params.on_remove_path.clone();
    let trash = params.on_trash_directory.clone();
    let danger = theme.destructive_text();
    let new_file = params.on_new_file.clone().filter(|_| is_dir);
    let new_folder = params.on_new_folder.clone().filter(|_| is_dir);
    element.context_menu(move |mut menu, _, _| {
        if let Some(callback) = &new_file {
            let callback = callback.clone(); let path = path.clone();
            menu = menu.item(PopupMenuItem::new(strings.new_file)
                .on_click(move |_,window,cx| callback(&path,window,cx)));
        }
        if let Some(callback) = &new_folder {
            let callback = callback.clone(); let path = path.clone();
            menu = menu.item(PopupMenuItem::new(strings.new_folder)
                .on_click(move |_,window,cx| callback(&path,window,cx)));
        }
        if new_file.is_some() || new_folder.is_some() {
            menu = menu.separator();
        }
        if let Some(callback) = &pin {
            let callback = callback.clone(); let path = path.clone();
            menu = menu.item(PopupMenuItem::new(if is_pinned { strings.unpin } else { strings.pin_to_top })
                .on_click(move |_,window,cx| callback(&path,window,cx)));
        }
        if let Some(callback) = &remove {
            let callback = callback.clone(); let path = path.clone();
            menu = menu.item(PopupMenuItem::new(strings.remove_from_sidebar)
                .on_click(move |_,window,cx| callback(&path,window,cx)));
        }
        {
            let path = path.clone();
            menu = menu.item(PopupMenuItem::new(strings.reveal_in_folder)
                .on_click(move |_, _, cx| crate::platform::reveal_in_folder(&path, cx)));
        }
        if let Some(callback) = &trash {
            let callback = callback.clone(); let path = path.clone();
            menu = menu.item(PopupMenuItem::element(move |_,_| div().text_color(danger).child(strings.trash_file))
                .on_click(move |_,window,cx| callback(&path,window,cx)));
        }
        menu
    })
}

#[cfg(test)]
mod collapsed_selection_tests {
    use super::{retained_file, DocKey, DrawerSearchParams, FileTreeNode, PathBuf};

    #[test]
    fn collapsed_projection_preserves_identity_and_respects_selection_and_hidden_paths() {
        let file = FileTreeNode {
            path: PathBuf::from("root/nested/note.md"), name: "note.md".into(),
            is_dir: false, is_expanded: false, children: vec![], mtime: Some("today".into()),
            has_notes: false,
        };
        let tree = vec![FileTreeNode {
            path: PathBuf::from("root/nested"), name: "nested".into(),
            is_dir: true, is_expanded: false, children: vec![file.clone()], mtime: None,
            has_notes: true,
        }];
        let mut params = DrawerSearchParams::default();
        params.selection.lock().unwrap().click(DocKey::Path(file.path.clone()), false, false);
        let projected = retained_file(&tree, std::path::Path::new("root"), &params).unwrap();
        assert_eq!(projected.name, PathBuf::from("nested").join("note.md").to_string_lossy());
        assert_eq!(projected.path, file.path);
        assert_eq!(projected.mtime, file.mtime);
        assert_eq!(tree[0].children[0], file);
        params.hidden_paths.push(PathBuf::from("root/nested"));
        assert!(retained_file(&tree, std::path::Path::new("root"), &params).is_none());
        params.hidden_paths.clear();
        params.selection.lock().unwrap().click(DocKey::Path("other.md".into()), false, true);
        assert!(retained_file(&tree, std::path::Path::new("root"), &params).is_none());
    }
}

#[cfg(test)]
mod outline_tree_tests {
    use super::{build_outline_tree, outline_descendant_count};
    use zmark_core::ast::HeadingItem;

    #[test]
    fn outline_tree_nests_skipped_levels_and_tracks_duplicates() {
        let headings = vec![
            HeadingItem { level: 3, text: "Intro".into(), block_index: 0 },
            HeadingItem { level: 1, text: "Chapter".into(), block_index: 1 },
            HeadingItem { level: 3, text: "Section".into(), block_index: 2 },
            HeadingItem { level: 4, text: "Detail".into(), block_index: 3 },
            HeadingItem { level: 2, text: "Section".into(), block_index: 4 },
            HeadingItem { level: 3, text: "Section".into(), block_index: 5 },
        ];
        let tree = build_outline_tree(&headings);
        assert_eq!(tree.len(), 2);
        assert_eq!(tree[0].text, "Intro");
        assert!(tree[0].children.is_empty());

        assert_eq!(tree[1].text, "Chapter");
        assert_eq!(outline_descendant_count(&tree[1]), 4);
        assert_eq!(tree[1].children.len(), 2);
        assert_eq!(tree[1].children[0].key.occurrence, 0);
        assert_eq!(tree[1].children[0].children[0].text, "Detail");
        assert_eq!(tree[1].children[1].level, 2);
        assert_eq!(tree[1].children[1].children[0].key.occurrence, 1);
        assert!(build_outline_tree(&[]).is_empty());
    }

    #[test]
    fn short_month_day_extracts_mm_dd_and_handles_fallbacks() {
        assert_eq!(super::super::format_short_month_day("2026/12/09 15:49"), Some("12/09"));
        assert_eq!(super::super::format_short_month_day("1970/01/01 00:00"), Some("01/01"));
        assert_eq!(super::super::format_short_month_day("today"), Some("today"));
        assert_eq!(super::super::format_short_month_day(""), None);
    }
}
