use super::*;
use crate::views::drawer::{render_input, search_field, SEARCH_HEIGHT, SEARCH_TEXT_INSET};
use gpui_component::input::{InputEvent, InputState};
use std::ops::Range;
use std::time::Instant;

const ROW_HEIGHT: f32 = 28.;
const PANEL_PADDING: f32 = 8.;
const RESULT_GAP: f32 = 4.;

#[derive(Default)]
struct FindMotion {
    height: f32,
    from: f32,
    target: f32,
    started: Option<Instant>,
}

impl FindMotion {
    fn sample(&mut self, target: f32, window: &mut Window, cx: &App) -> f32 {
        if self.started.is_none() && target == self.target {
            return self.height;
        }
        let now = cx.background_executor().now();
        if target != self.target {
            self.from = self.height;
            self.target = target;
            self.started = Some(now);
        }
        if let Some(start) = self.started {
            let duration = if target > self.from { 0.18 } else { 0.14 };
            let t = now.saturating_duration_since(start).as_secs_f32() / duration;
            if cx.reduce_motion() || t >= 1. || self.from == target {
                self.started = None;
                self.height = target;
            } else {
                self.height = self.from + (target - self.from) * (1. - (1. - t).powi(3));
                window.request_animation_frame();
            }
        }
        self.height
    }
}

#[derive(Default)]
pub(super) struct FindState {
    pub open: bool,
    motion: FindMotion,
    pub input: Option<Entity<InputState>>,
    pub(super) preview_target: bool,
    pub(super) preview_selection: Option<crate::views::preview::PreviewSelection>,
    query: String,
    revision: Option<usize>,
    parsed_revision: Option<u64>,
    preview_blocks: Vec<PreviewBlockSpan>,
    matches: Arc<FindMatches>,
    scroll: UniformListScrollHandle,
    current: usize,
}

// Keep one immutable revision and a bounded index instead of storing every match range and line.
const MAX_FIND_CHECKPOINTS: usize = 1024;
type PreviewBlockSpan = (usize, usize, usize);

#[derive(Default)]
struct FindMatches {
    text: Arc<String>,
    text_chars: usize,
    query: String,
    query_chars: usize,
    checkpoints: Vec<FindCheckpoint>,
    stride: usize,
    count: usize,
}
struct FindCheckpoint {
    byte: usize,
    chars: usize,
    line: usize,
}
struct FindMatch {
    byte: usize,
    range: Range<usize>,
    line: usize,
}

impl FindMatches {
    fn new(text: impl Into<Arc<String>>, query: &str) -> Self {
        let text = text.into();
        if query.is_empty() {
            return Self::default();
        }
        let mut checkpoints = Vec::new();
        let (mut stride, mut count) = (1, 0);
        let (mut byte, mut chars, mut line) = (0, 0, 0);
        for (index, (start, _)) in text.match_indices(query).enumerate() {
            count = index + 1;
            if index % stride != 0 {
                continue;
            }
            if checkpoints.len() == MAX_FIND_CHECKPOINTS {
                let mut position = 0;
                checkpoints.retain(|_| {
                    let keep = position % 2 == 0;
                    position += 1;
                    keep
                });
                stride *= 2;
                if index % stride != 0 {
                    continue;
                }
            }
            let prefix = &text[byte..start];
            chars += prefix.chars().count();
            line += prefix.bytes().filter(|&b| b == b'\n').count();
            byte = start;
            checkpoints.push(FindCheckpoint { byte, chars, line });
        }
        let text_chars = chars + text[byte..].chars().count();
        Self {
            text,
            text_chars,
            query: query.to_owned(),
            query_chars: query.chars().count(),
            checkpoints,
            stride,
            count,
        }
    }

    fn get(&self, index: usize) -> Option<FindMatch> {
        if index >= self.count {
            return None;
        }
        let checkpoint = &self.checkpoints[index / self.stride];
        let text = &self.text[checkpoint.byte..];
        let (start, _) = text.match_indices(&self.query).nth(index % self.stride)?;
        let prefix = &text[..start];
        let chars = checkpoint.chars + prefix.chars().count();
        Some(FindMatch {
            byte: checkpoint.byte + start,
            range: chars..chars + self.query_chars,
            line: checkpoint.line + prefix.bytes().filter(|&b| b == b'\n').count(),
        })
    }

    // Use the same snapshot as the match index. Bound both sides even on huge single lines.
    fn snippet(&self, byte: usize) -> (String, Range<usize>) {
        let before = &self.text[..byte];
        let start = before
            .char_indices()
            .rev()
            .take(32)
            .take_while(|&(_, ch)| ch != '\n')
            .last()
            .map_or(byte, |(i, _)| i);
        let mut text = String::new();
        if start > 0 && self.text.as_bytes()[start - 1] != b'\n' {
            text.push('…');
        }
        text.push_str(before[start..].trim_start());
        let hit = text.len();
        text.extend(
            self.text[byte..]
                .chars()
                .take(224)
                .take_while(|&ch| ch != '\n' && ch != '\r'),
        );
        let end = text.len().min(hit + self.query.len());
        (text, hit..end)
    }
}

impl FindState {
    pub fn invalidate(&mut self) {
        self.revision = None;
        self.parsed_revision = None;
        self.current = 0;
        self.matches = Arc::default();
        self.preview_selection = None;
        self.preview_blocks = Vec::new();
    }
}

fn preview_plain_text_and_spans(
    parsed: &zmark_core::ast::ParsedDocument,
) -> (String, Vec<PreviewBlockSpan>) {
    let mut out = String::new();
    let mut blocks = Vec::new();
    let mut char_offset = 0;
    for (block_ix, block) in parsed.blocks.iter().enumerate() {
        let block_text = block.to_plain_text();
        if block_text.is_empty() {
            continue;
        }
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
            char_offset += 1;
        }
        let start = char_offset;
        char_offset += block_text.chars().count();
        out.push_str(&block_text);
        blocks.push((block_ix, start, char_offset));
    }
    (out, blocks)
}

#[cfg(test)]
fn preview_block_spans(parsed: &zmark_core::ast::ParsedDocument) -> Vec<PreviewBlockSpan> {
    preview_plain_text_and_spans(parsed).1
}

fn preview_selection_for_range(
    blocks: &[PreviewBlockSpan],
    text_len: usize,
    range: Range<usize>,
) -> Option<crate::views::preview::PreviewSelection> {
    if range.start >= range.end || range.end > text_len {
        return None;
    }

    let start = blocks
        .iter()
        .find(|(_, block_start, block_end)| range.start >= *block_start && range.start < *block_end)
        .or_else(|| {
            blocks
                .iter()
                .find(|(_, _, block_end)| range.start == *block_end)
        })
        .map(|(block_ix, block_start, _)| {
            crate::views::preview::PreviewCharPosition::new(*block_ix, range.start - block_start)
        })?;
    let end = blocks
        .iter()
        .find(|(_, block_start, block_end)| range.end > *block_start && range.end <= *block_end)
        .or_else(|| {
            blocks
                .iter()
                .find(|(_, block_start, _)| range.end == *block_start)
        })
        .map(|(block_ix, block_start, _)| {
            crate::views::preview::PreviewCharPosition::new(*block_ix, range.end - block_start)
        })?;

    Some(crate::views::preview::PreviewSelection::new(start, end))
}

impl WorkspaceView {
    pub(super) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sidebar_busy
            || self.lightbox.is_open
            || self.is_renaming
            || self.state.pending_close.is_some()
            || self.state.pending_remove_root.is_some()
            || self.state.active.is_none()
        {
            return;
        }
        self.stop_auto_scroll(cx);
        self.cancel_source_composition();
        self.find.preview_target = self.state.view_mode == ViewMode::Preview
            || (self.state.view_mode == ViewMode::Split && self.preview_focused);
        self.find.preview_selection = None;
        self.find.revision = None;
        self.find.parsed_revision = None;
        if self.find.input.is_none() {
            let placeholder = self.state.strings.find_in_file;
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            cx.subscribe_in(
                &input,
                window,
                |this, input, event, window, cx| match event {
                    InputEvent::Change => {
                        this.find.query = input.read(cx).value().to_string();
                        this.find.current = 0;
                        this.refresh_find();
                        this.jump_find(0, window, cx);
                    }
                    _ => {}
                },
            )
            .detach();
            self.find.input = Some(input);
        }
        self.find.open = true;
        self.refresh_find();
        let input = self.find.input.clone().unwrap();
        input.update(cx, |input, cx| {
            input.set_placeholder(self.state.strings.find_in_file, window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub(super) fn refresh_find(&mut self) {
        if !self.find.open || self.state.active.is_none() {
            return;
        }
        // Keep the original pane in split mode, but never search a hidden pane.
        let preview_target = match self.state.view_mode {
            ViewMode::Source => false,
            ViewMode::Preview => true,
            ViewMode::Split => self.find.preview_target,
        };
        if self.find.preview_target != preview_target {
            self.find.invalidate();
            self.find.preview_target = preview_target;
        }
        let parsed_revision = self
            .find
            .preview_target
            .then(|| self.state.doc().parse_revision());
        let same_text = if self.find.preview_target {
            self.find.parsed_revision == parsed_revision
        } else {
            self.find.revision == Some(self.state.editor.revision)
        };
        if same_text && self.find.matches.query == self.find.query {
            return;
        }
        self.find.matches = if self.find.query.is_empty() {
            self.find.preview_blocks = Vec::new();
            Arc::default()
        } else {
            let text = if same_text && !self.find.matches.query.is_empty() {
                self.find.matches.text.clone()
            } else if self.find.preview_target {
                let (text, spans) = preview_plain_text_and_spans(&self.state.doc().parsed);
                self.find.preview_blocks = spans;
                Arc::new(text)
            } else {
                Arc::new(self.state.editor.to_text())
            };
            Arc::new(FindMatches::new(text, &self.find.query))
        };
        self.find.current = self
            .find
            .current
            .min(self.find.matches.count.saturating_sub(1));
        if self.find.preview_target {
            let current_range = self
                .find
                .matches
                .get(self.find.current)
                .map(|found| found.range);
            self.find.preview_selection = current_range.and_then(|range| {
                preview_selection_for_range(
                    &self.find.preview_blocks,
                    self.find.matches.text_chars,
                    range,
                )
            });
            self.find.parsed_revision = parsed_revision;
        } else {
            self.find.revision = Some(self.state.editor.revision);
        }
    }

    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find.open {
            return;
        }
        self.find.open = false;
        // Keep the outgoing rows for painting until the panel has collapsed.
        self.find.preview_selection = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(super) fn step_find(
        &mut self,
        previous: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.find.open
            || self.lightbox.is_open
            || self.is_renaming
            || self.sidebar_busy
            || self.state.pending_close.is_some()
            || self.state.pending_remove_root.is_some()
        {
            return;
        }
        self.refresh_find();
        let count = self.find.matches.count;
        if count == 0 {
            return;
        }
        let index = if previous {
            (self.find.current + count - 1) % count
        } else {
            (self.find.current + 1) % count
        };
        self.jump_find(index, window, cx);
    }

    fn jump_find(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(found) = self.find.matches.get(index) else {
            if self.find.preview_target {
                self.find.preview_selection = None;
            }
            cx.notify();
            return;
        };
        let range = found.range;
        self.cancel_source_composition();
        self.find.current = index;
        self.find
            .scroll
            .scroll_to_item(index, ScrollStrategy::Center);
        if self.find.preview_target {
            self.find.preview_selection = preview_selection_for_range(
                &self.find.preview_blocks,
                self.find.matches.text_chars,
                range,
            );
            if let Some(selection) = self.find.preview_selection {
                let (start, _) = selection.normalized();
                let target = self
                    .preview_list
                    .offset_for_block(start.block_ix, 0.0)
                    .clamp(0.0, self.preview_list.max_scroll());
                self.preview_focused = true;
                self.animate_preview_scroll_to(target, window, cx);
            }
            cx.notify();
            return;
        }
        if self.state.view_mode == ViewMode::Preview {
            self.apply_view_mode(ViewMode::Split, false, cx);
        }
        self.preview_focused = false;
        self.state
            .editor
            .set_selection_offsets(range.start, range.end, false);
        let (line, col) = self.state.editor.position_for_offset(range.start);
        let visual = self.compute_visual_lines(window);
        let row = visual
            .iter()
            .position(|v| {
                v.physical_line_idx == line
                    && col >= v.char_start
                    && col < v.char_start + v.char_len.max(1)
            })
            .unwrap_or(0);
        self.editor_scroll_handle
            .scroll_to_item_strict(row, ScrollStrategy::Top);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    pub(super) fn render_find(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let rows = self.find.matches.count.min(5);
        let bar_height = SEARCH_HEIGHT + 2. * PANEL_PADDING;
        let results_height = if rows == 0 {
            0.
        } else {
            RESULT_GAP + ROW_HEIGHT * rows as f32
        };
        let target = if self.find.open {
            bar_height + results_height
        } else {
            0.
        };
        let height = self.find.motion.sample(target, window, cx);
        if !self.find.open && height == 0. {
            if self.find.preview_target
                || self.find.revision.is_some()
                || self.find.matches.count > 0
            {
                self.find.invalidate();
                self.find.preview_target = false;
            }
            return None;
        }
        let theme = &self.state.theme;
        let strings = self.state.strings;
        let count = self.find.matches.count;
        let text_start = if self.state.view_mode == ViewMode::Preview {
            f32::from(self.title_header_padding(window) + ui_px(8., window))
        } else {
            self.editor_text_start_offset(window)
        };
        let inset = ui_px(PANEL_PADDING, window);
        let field_offset = (px(text_start) - inset - ui_px(SEARCH_TEXT_INSET, window)).max(px(0.));
        let gutter = field_offset + ui_px(SEARCH_TEXT_INSET, window);
        let hover = theme.hover_bg();
        let mut panel = div()
            .key_context("FileFind")
            .flex()
            .flex_col()
            .px(inset)
            .py(ui_rem(PANEL_PADDING))
            .gap(ui_rem(RESULT_GAP))
            .flex_shrink_0()
            .opacity((height / bar_height).min(1.));
        let mut bar = div()
            .flex()
            .w_full()
            .items_center()
            .gap_1()
            .h(ui_rem(SEARCH_HEIGHT));
        if let Some(input) = &self.find.input {
            let focus = input.read(cx).focus_handle(cx);
            let focused = focus.is_focused(window);
            let mut field = search_field(
                "find_input",
                theme,
                focused,
                div().flex_1().min_w_0().child(render_input(input, false)),
            )
            .ml(field_offset)
            .flex_1()
            .min_w_0()
            .cursor_text()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.focus(&focus, cx)
            });
            if !self.find.query.is_empty() {
                let label = if count == 0 {
                    strings.find_no_results.to_owned()
                } else {
                    format!("{} / {}", self.find.current + 1, count)
                };
                field = field.child(
                    div()
                        .text_size(ui_rem(11.))
                        .whitespace_nowrap()
                        .text_color(theme.text_muted)
                        .child(label),
                );
            }
            bar = bar.child(field);
        }
        for (id, icon, label, previous) in [
            (
                "find_previous",
                "icons/arrow-up.svg",
                format!("{} · ↑ / Shift+Enter", strings.find_previous),
                true,
            ),
            (
                "find_next",
                "icons/arrow-down.svg",
                format!("{} · ↓ / Enter", strings.find_next),
                false,
            ),
        ] {
            if count == 0 {
                bar = bar.child(
                    div()
                        .size(ui_rem(SEARCH_HEIGHT))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(render_toolbar_icon(icon, theme.text_muted.opacity(0.35))),
                );
            } else {
                bar = bar.child(render_icon_button(
                    id,
                    label,
                    false,
                    theme,
                    render_toolbar_icon(icon, theme.text_muted),
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.step_find(previous, window, cx);
                    }),
                ));
            }
        }
        bar = bar.child(render_icon_button(
            "find_close",
            format!("{} · Esc", strings.modal_cancel),
            false,
            theme,
            render_toolbar_icon("icons/x.svg", theme.text_muted),
            cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.close_find(window, cx);
            }),
        ));
        panel = panel.child(bar);
        let matches = self.find.matches.clone();
        let highlight = HighlightStyle {
            font_weight: Some(FontWeight::SEMIBOLD),
            ..Default::default()
        };
        let current = self.find.current;
        let selected = theme.control_selection_bg();
        let foreground = theme.selection_text();
        let view = cx.entity().clone();
        if count > 0 {
            panel = panel.child(
                uniform_list("find_results", count, move |range, _, _| {
                    range
                        .map(|index| {
                            let found = matches.get(index).expect("result index is within count");
                            let line = found.line;
                            let (snippet, hit) = matches.snippet(found.byte);
                            let snippet =
                                StyledText::new(snippet).with_highlights([(hit, highlight)]);
                            let view = view.clone();
                            div()
                                .id(("find_result", index))
                                .debug_selector(move || format!("find_result_{index}"))
                                .h(ui_rem(ROW_HEIGHT))
                                .w_full()
                                .pr_2()
                                .rounded(ui_rem(6.))
                                .flex()
                                .items_center()
                                .text_size(ui_rem(13.))
                                .cursor_pointer()
                                .text_color(foreground)
                                .when(index == current, |el| el.bg(selected))
                                .when(index != current, |el| el.hover(|s| s.bg(hover)))
                                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                    cx.stop_propagation();
                                    view.update(cx, |this, cx| this.jump_find(index, window, cx));
                                })
                                .child(
                                    div()
                                        .min_w(gutter)
                                        .pl_1()
                                        .text_size(ui_rem(11.))
                                        .flex_shrink_0()
                                        .pr_2()
                                        .whitespace_nowrap()
                                        .text_right()
                                        .text_color(foreground.opacity(0.65))
                                        .child((line + 1).to_string()),
                                )
                                .child(div().min_w(ui_rem(0.)).flex_1().truncate().child(snippet))
                        })
                        .collect()
                })
                .h(ui_rem(ROW_HEIGHT * rows as f32))
                .flex_shrink_0()
                .w_full()
                .track_scroll(&self.find.scroll),
            );
        }
        // Clip the full-sized list so its scroll viewport stays stable during the reveal.
        Some(
            div()
                .relative()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .overflow_hidden()
                .h(ui_px(height, window))
                .bg(theme.reading_surface())
                .child(panel)
                .when(!self.find.open, |el| {
                    el.child(div().absolute().inset_0().occlude())
                })
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        preview_block_spans, preview_selection_for_range, FindMatches, FindState,
        MAX_FIND_CHECKPOINTS,
    };
    use crate::views::preview::{PreviewCharPosition, PreviewSelection};
    use zmark_core::ast::{BlockElement, InlineGroup, InlineItem, ParsedDocument};

    fn ranges(text: &str, query: &str) -> Vec<std::ops::Range<usize>> {
        let matches = FindMatches::new(text.to_owned(), query);
        (0..matches.count)
            .map(|i| matches.get(i).unwrap().range)
            .collect()
    }

    #[test]
    fn unicode_offsets_and_literal_matching() {
        assert_eq!(ranges("中🙂a 中🙂a", "🙂a"), vec![1..3, 5..7]);
        assert_eq!(ranges("a.a", "."), vec![1..2]);
        assert!(ranges("abc", "").is_empty());
        assert_eq!(ranges("a\n中🙂\na", "中🙂\na"), vec![2..6]);
        assert!(ranges("abc", "missing").is_empty());
        assert_eq!(ranges("aaaaa", "aa"), vec![0..2, 2..4]);
    }

    #[test]
    fn dense_results_are_bounded_and_every_match_remains_reachable() {
        let matches = FindMatches::new("中🙂a\n".repeat(20_000), "🙂a\n中");
        assert_eq!(matches.count, 19_999);
        assert!(matches.checkpoints.capacity() <= MAX_FIND_CHECKPOINTS);
        for index in 0..matches.count {
            let found = matches.get(index).unwrap();
            assert_eq!(found.range, index * 4 + 1..index * 4 + 5);
            assert_eq!(found.line, index);
        }
        assert!(matches.get(matches.count).is_none());
        let dense = FindMatches::new("a".repeat(2 * 1024 * 1024), "a");
        assert_eq!(dense.count, 2 * 1024 * 1024);
        assert!(dense.checkpoints.capacity() <= MAX_FIND_CHECKPOINTS);
        assert_eq!(
            dense.get(dense.count - 1).unwrap().range,
            dense.count - 1..dense.count
        );
    }

    #[test]
    fn unmatched_query_still_shares_the_document_for_the_next_query() {
        let first = FindMatches::new("标题\n正文".to_owned(), "missing");
        let next = FindMatches::new(first.text.clone(), "正文");
        assert!(std::sync::Arc::ptr_eq(&first.text, &next.text));
        assert_eq!(next.get(0).unwrap().range, 3..5);
    }

    #[test]
    fn invalidation_releases_the_revision_and_index() {
        let mut find = FindState::default();
        find.matches = std::sync::Arc::new(FindMatches::new("a".repeat(2 * 1024 * 1024), "a"));
        let previous = std::sync::Arc::downgrade(&find.matches);
        find.invalidate();
        assert!(previous.upgrade().is_none());
        assert!(find.matches.text.is_empty());
        assert_eq!(find.matches.checkpoints.capacity(), 0);
    }

    #[test]
    fn preview_find_offsets_map_to_rendered_blocks() {
        let parsed = ParsedDocument {
            blocks: vec![
                BlockElement::Paragraph(InlineGroup(vec![InlineItem::Text("前🙂中".into())])),
                BlockElement::Rule,
                BlockElement::Paragraph(InlineGroup(vec![InlineItem::Text("目标文字".into())])),
            ],
            ..ParsedDocument::default()
        };

        assert_eq!(
            preview_selection_for_range(&preview_block_spans(&parsed), 8, 4..8),
            Some(PreviewSelection::new(
                PreviewCharPosition::new(2, 0),
                PreviewCharPosition::new(2, 4),
            ))
        );
        assert_eq!(
            preview_selection_for_range(&preview_block_spans(&parsed), 8, 1..3),
            Some(PreviewSelection::new(
                PreviewCharPosition::new(0, 1),
                PreviewCharPosition::new(0, 3),
            ))
        );
        let (text, spans) = super::preview_plain_text_and_spans(&parsed);
        assert_eq!(text, parsed.to_plain_text());
        assert_eq!(spans, preview_block_spans(&parsed));
    }

    #[test]
    fn find_snippet_and_text_chars_handle_unicode_lines() {
        let text = "第一行🙂\r\n第二行 目标\n第三行".to_string();
        let expected_chars = text.chars().count();
        let matches = FindMatches::new(text, "目标");
        assert_eq!(matches.text_chars, expected_chars);
        let found = matches.get(0).unwrap();
        assert_eq!(found.line, 1);
        let (snippet, hit) = matches.snippet(found.byte);
        assert_eq!(snippet, "第二行 目标");
        assert_eq!(&snippet[hit], "目标");
    }

    #[test]
    fn snippets_show_the_exact_occurrence_even_late_in_a_long_line() {
        let matches = FindMatches::new(format!("{}目标🙂目标后文", "中".repeat(500)), "目标");
        let (snippet, hit) = matches.snippet(matches.get(1).unwrap().byte);
        assert!(snippet.starts_with('…'));
        assert_eq!(&snippet[hit.clone()], "目标");
        assert_eq!(&snippet[hit.end..], "后文");
        let multi = FindMatches::new("  前面中\n文".to_owned(), "中\n文");
        let (snippet, hit) = multi.snippet(multi.get(0).unwrap().byte);
        assert_eq!(snippet, "前面中");
        assert_eq!(&snippet[hit], "中");
    }
}
