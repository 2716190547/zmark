//! Cross-platform text accessibility bridge (macOS Accessibility API & Windows UIA)
//! built on GPUI's AccessKit integration.
//!
//! When no assistive client is active (`!window.is_a11y_active()`), building the
//! bridge returns `None` immediately with zero allocations and zero layout work.
//! When active, it exposes the currently active pane (`Role::Document` for preview,
//! `Role::MultilineTextInput` for source and inline block edit) as the focused
//! AccessKit descendant with `Role::TextRun` synthetic children, physical-pixel
//! bounds/character metrics, and the live `TextSelection`.

use super::{SourceRow, WorkspaceView};
use crate::state::ViewMode;
use crate::views::preview::{serialize_preview_selection, TextLayoutRegion};
use gpui::{
    accesskit::{Node, NodeId, Rect, Role, TextDirection, TextPosition, TextSelection},
    prelude::*,
    AnyElement, Bounds, Context, Pixels, Window,
};

/// AccessKit stores per-run character lengths/positions/widths in `u8`-indexed slices.
const MAX_A11Y_RUN_CHARS: usize = u8::MAX as usize;

/// Upper bound on fallback selection text copied into AccessKit for huge documents.
const MAX_A11Y_FALLBACK_BYTES: usize = 1024 * 1024;

struct A11yRun {
    text: String,
    lengths: Vec<u8>,
    /// Physical-pixel bounds relative to the window client area (top-left, Y-down).
    bounds: Option<Rect>,
    /// Physical-pixel character start offsets relative to `bounds.x0`.
    positions: Option<Vec<f32>>,
    /// Physical-pixel character advance widths.
    widths: Option<Vec<f32>>,
    previous_on_line: Option<usize>,
    next_on_line: Option<usize>,
}

struct A11yTextSnapshot {
    id: &'static str,
    role: Role,
    label: String,
    bounds: Bounds<Pixels>,
    runs: Vec<A11yRun>,
    /// `(anchor, focus)` as `(run_index, char_index_in_run)`.
    selection: Option<((usize, usize), (usize, usize))>,
}

#[derive(Clone, Copy)]
struct LogicalChar {
    ch: char,
    /// Logical X offset relative to the visual subline origin.
    x0: f32,
    width: f32,
}

fn push_chunked_line_runs(
    runs: &mut Vec<A11yRun>,
    chars: &[LogicalChar],
    line_left: f32,
    line_top: f32,
    line_height: f32,
    scale: f32,
) -> Vec<(usize, usize)> {
    // Returns `(run_idx, char_count)` for each pushed chunk so callers can map offsets.
    if chars.is_empty() {
        return Vec::new();
    }

    let mut pushed = Vec::new();
    let mut start = 0;
    let mut prev_run_idx: Option<usize> = None;

    while start < chars.len() {
        let end = (start + MAX_A11Y_RUN_CHARS).min(chars.len());
        let chunk = &chars[start..end];

        let mut text = String::with_capacity(chunk.len() * 2);
        let mut lengths = Vec::with_capacity(chunk.len());
        let mut positions = Vec::with_capacity(chunk.len());
        let mut widths = Vec::with_capacity(chunk.len());

        let chunk_origin_x = chunk[0].x0;
        let mut max_right = chunk_origin_x;

        let mut skipped = false;
        for c in chunk {
            let byte_len = c.ch.len_utf8();
            if byte_len > usize::from(u8::MAX) {
                skipped = true;
                continue;
            }
            text.push(c.ch);
            lengths.push(byte_len as u8);
            let rel_x = (c.x0 - chunk_origin_x).max(0.0);
            let w = c.width.max(0.0);
            positions.push(rel_x * scale);
            widths.push(w * scale);
            max_right = max_right.max(c.x0 + w);
        }

        if !skipped || !lengths.is_empty() {
            let run_idx = runs.len();
            let rect = Rect {
                x0: f64::from((line_left + chunk_origin_x) * scale),
                y0: f64::from(line_top * scale),
                x1: f64::from((line_left + max_right) * scale),
                y1: f64::from((line_top + line_height.max(0.0)) * scale),
            };
            if let Some(prev) = prev_run_idx {
                runs[prev].next_on_line = Some(run_idx);
            }
            runs.push(A11yRun {
                text,
                lengths,
                bounds: Some(rect),
                positions: Some(positions),
                widths: Some(widths),
                previous_on_line: prev_run_idx,
                next_on_line: None,
            });
            pushed.push((run_idx, end - start));
            prev_run_idx = Some(run_idx);
        }

        start = end;
    }

    pushed
}

fn rect_from_bounds(bounds: Bounds<Pixels>, scale: f32) -> Rect {
    let x0 = f32::from(bounds.origin.x);
    let y0 = f32::from(bounds.origin.y);
    let w = f32::from(bounds.size.width).max(0.0);
    let h = f32::from(bounds.size.height).max(0.0);
    Rect {
        x0: f64::from(x0 * scale),
        y0: f64::from(y0 * scale),
        x1: f64::from((x0 + w) * scale),
        y1: f64::from((y0 + h) * scale),
    }
}

fn union_bounds(acc: &mut Option<Bounds<Pixels>>, next: Bounds<Pixels>) {
    *acc = Some(match *acc {
        Some(existing) => existing.union(&next),
        None => next,
    });
}

fn truncate_utf8_boundary(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn build_fallback_runs(
    raw_text: &str,
    bounds: Option<Bounds<Pixels>>,
    scale: f32,
) -> (Vec<A11yRun>, (usize, usize)) {
    let text = truncate_utf8_boundary(raw_text, MAX_A11Y_FALLBACK_BYTES);
    let rect = bounds.map(|b| rect_from_bounds(b, scale));
    let mut runs: Vec<A11yRun> = Vec::new();
    let mut last_end = (0usize, 0usize);

    let mut line_start = 0usize;
    let bytes = text.as_bytes();
    while line_start < bytes.len() || runs.is_empty() {
        let rel_nl = text[line_start..].find('\n');
        let line_end = match rel_nl {
            Some(off) => line_start + off + 1,
            None => text.len(),
        };
        let slice = &text[line_start..line_end];
        let mut chars = slice.chars().peekable();
        let mut prev_run_idx: Option<usize> = None;

        while chars.peek().is_some() {
            let mut chunk_text = String::new();
            let mut lengths = Vec::new();
            for _ in 0..MAX_A11Y_RUN_CHARS {
                let Some(ch) = chars.next() else { break };
                let len = ch.len_utf8();
                if len <= usize::from(u8::MAX) {
                    chunk_text.push(ch);
                    lengths.push(len as u8);
                }
            }
            if lengths.is_empty() {
                break;
            }
            let run_idx = runs.len();
            if let Some(prev) = prev_run_idx {
                runs[prev].next_on_line = Some(run_idx);
            }
            let (positions, widths) = if let Some(r) = rect {
                let n = lengths.len();
                let total_w = (r.x1 - r.x0).max(0.0) as f32;
                let step = if n > 0 { total_w / (n as f32) } else { 0.0 };
                let pos = (0..n).map(|i| (i as f32) * step).collect();
                let wid = vec![step; n];
                (Some(pos), Some(wid))
            } else {
                (None, None)
            };
            last_end = (run_idx, lengths.len());
            runs.push(A11yRun {
                text: chunk_text,
                lengths,
                bounds: rect,
                positions,
                widths,
                previous_on_line: prev_run_idx,
                next_on_line: None,
            });
            prev_run_idx = Some(run_idx);
        }

        if line_end >= text.len() {
            break;
        }
        line_start = line_end;
    }

    (runs, last_end)
}

fn emit_a11y_snapshot(snapshot: A11yTextSnapshot, builder: &mut gpui::A11ySubtreeBuilder) {
    let parent = builder.parent_node();
    parent.set_label(snapshot.label);
    if snapshot.role == Role::Document {
        parent.set_read_only();
    }

    let node_ids: Vec<NodeId> = (0..snapshot.runs.len())
        .map(|i| builder.synthetic_node_id(i))
        .collect();

    for (i, run) in snapshot.runs.into_iter().enumerate() {
        let mut node = Node::new(Role::TextRun);
        node.set_value(run.text);
        node.set_text_direction(TextDirection::LeftToRight);
        node.set_character_lengths(run.lengths);
        if let Some(rect) = run.bounds {
            node.set_bounds(rect);
        }
        if let (Some(positions), Some(widths)) = (run.positions, run.widths) {
            node.set_character_positions(positions);
            node.set_character_widths(widths);
        }
        if let Some(prev) = run.previous_on_line.and_then(|idx| node_ids.get(idx)) {
            node.set_previous_on_line(*prev);
        }
        if let Some(next) = run.next_on_line.and_then(|idx| node_ids.get(idx)) {
            node.set_next_on_line(*next);
        }
        builder.push_child(node_ids[i], node);
    }

    if let Some(((anchor_run, anchor_char), (focus_run, focus_char))) = snapshot.selection {
        if let (Some(&anchor_node), Some(&focus_node)) =
            (node_ids.get(anchor_run), node_ids.get(focus_run))
        {
            builder.parent_node().set_text_selection(TextSelection {
                anchor: TextPosition {
                    node: anchor_node,
                    character_index: anchor_char,
                },
                focus: TextPosition {
                    node: focus_node,
                    character_index: focus_char,
                },
            });
        }
    }
}

/// Maps a local character offset inside a single `TextLayoutRegion` or `SourceRow`
/// onto the `(run_idx, char_idx)` pair within `pushed` chunks.
fn map_local_offset(
    pushed: &[(usize, usize)],
    local_start: usize,
    offset: usize,
    total_chars: usize,
) -> Option<(usize, usize)> {
    if offset < local_start || offset > local_start + total_chars {
        return None;
    }
    let mut remaining = offset - local_start;
    for &(run_idx, count) in pushed {
        if remaining <= count {
            return Some((run_idx, remaining));
        }
        remaining -= count;
    }
    pushed.last().map(|&(run_idx, count)| (run_idx, count))
}

fn build_preview_runs(
    regions: &[TextLayoutRegion],
    selection: Option<crate::views::preview::PreviewSelection>,
    scale: f32,
) -> (
    Vec<A11yRun>,
    Option<((usize, usize), (usize, usize))>,
    Option<Bounds<Pixels>>,
    String,
) {
    let mut runs: Vec<A11yRun> = Vec::new();
    let mut anchor_pos: Option<(usize, usize)> = None;
    let mut head_pos: Option<(usize, usize)> = None;
    let mut visible_sel_bounds: Option<Bounds<Pixels>> = None;
    let mut collected_selected = String::new();

    let sel_norm = selection.map(|s| s.normalized());

    for (region_ix, region) in regions.iter().enumerate() {
        let next_diff_block = regions
            .get(region_ix + 1)
            .is_some_and(|next| next.block_ix != region.block_ix);

        let lines = &region.layout.lines;
        let line_height = f32::from(region.layout.line_height).max(0.0);
        let base_x = f32::from(region.layout.bounds.origin.x);
        let mut hard_line_y = f32::from(region.layout.bounds.origin.y);

        let full_text: &str = &region.text;
        let hard_lines: Vec<&str> = full_text.split('\n').collect();
        let region_char_start = region.flat_char_offset;
        let mut cursor_char = region_char_start;

        for (hard_idx, wrapped) in lines.iter().enumerate() {
            let hard_str = hard_lines.get(hard_idx).copied().unwrap_or("");
            let unwrapped = &wrapped.unwrapped_layout;
            let hard_len = wrapped.len();
            let wrap_bounds = wrapped.wrap_boundaries();
            let sub_count = wrap_bounds.len() + 1;

            for sub_ix in 0..sub_count {
                let (sub_byte_start, sub_x_start) = if sub_ix == 0 {
                    (0usize, 0.0f32)
                } else {
                    let b = &wrap_bounds[sub_ix - 1];
                    let g = &unwrapped.runs[b.run_ix].glyphs[b.glyph_ix];
                    (g.index, f32::from(g.position.x))
                };
                let (sub_byte_end, sub_x_end) = if sub_ix + 1 == sub_count {
                    (hard_len, f32::from(unwrapped.width))
                } else {
                    let b = &wrap_bounds[sub_ix];
                    let g = &unwrapped.runs[b.run_ix].glyphs[b.glyph_ix];
                    (g.index, f32::from(g.position.x))
                };

                let clamped_start = sub_byte_start.min(hard_str.len());
                let clamped_end = sub_byte_end.min(hard_str.len());
                let slice_start = if hard_str.is_char_boundary(clamped_start) {
                    clamped_start
                } else {
                    0
                };
                let slice_end = if hard_str.is_char_boundary(clamped_end) {
                    clamped_end
                } else {
                    slice_start
                };
                let sub_str = &hard_str[slice_start..slice_end];

                let mut logical_chars: Vec<LogicalChar> = Vec::with_capacity(sub_str.len() + 1);
                let sub_line_char_start = cursor_char;
                let mut sub_char_count = 0usize;

                for (rel_byte, ch) in sub_str.char_indices() {
                    let abs_byte = slice_start + rel_byte;
                    let next_byte = (abs_byte + ch.len_utf8()).min(hard_len);
                    let x0 = (f32::from(unwrapped.x_for_index(abs_byte)) - sub_x_start).max(0.0);
                    let x1 = if next_byte >= sub_byte_end {
                        (sub_x_end - sub_x_start).max(x0)
                    } else {
                        (f32::from(unwrapped.x_for_index(next_byte)) - sub_x_start).max(x0)
                    };
                    logical_chars.push(LogicalChar {
                        ch,
                        x0,
                        width: (x1 - x0).max(0.0),
                    });
                    sub_char_count += 1;
                }

                let is_last_sub = sub_ix + 1 == sub_count;
                let has_internal_nl = is_last_sub && hard_idx + 1 < lines.len();
                let append_nl = has_internal_nl || (is_last_sub && next_diff_block);

                let end_x = logical_chars
                    .last()
                    .map_or(0.0, |c| c.x0 + c.width)
                    .max(0.0);
                if append_nl {
                    logical_chars.push(LogicalChar {
                        ch: '\n',
                        x0: end_x,
                        width: 0.0,
                    });
                }

                let sub_y = hard_line_y + line_height * (sub_ix as f32);
                let pushed = push_chunked_line_runs(
                    &mut runs,
                    &logical_chars,
                    base_x,
                    sub_y,
                    line_height,
                    scale,
                );

                // Record selection endpoints and visible selected text / bounds.
                let logical_total = sub_char_count + usize::from(append_nl);
                if let (Some(sel), Some((sel_start, sel_end))) = (selection, sel_norm) {
                    let block_ix = region.block_ix;
                    if anchor_pos.is_none() && sel.anchor.block_ix == block_ix {
                        let allow_end = is_last_sub && hard_idx + 1 == lines.len();
                        let limit = if allow_end {
                            sub_char_count
                        } else {
                            sub_char_count.saturating_sub(usize::from(!append_nl))
                        };
                        if sel.anchor.char_offset >= sub_line_char_start
                            && sel.anchor.char_offset <= sub_line_char_start + limit
                        {
                            anchor_pos = map_local_offset(
                                &pushed,
                                sub_line_char_start,
                                sel.anchor.char_offset,
                                logical_total,
                            );
                        }
                    }
                    if head_pos.is_none() && sel.head.block_ix == block_ix {
                        let allow_end = is_last_sub && hard_idx + 1 == lines.len();
                        let limit = if allow_end {
                            sub_char_count
                        } else {
                            sub_char_count.saturating_sub(usize::from(!append_nl))
                        };
                        if sel.head.char_offset >= sub_line_char_start
                            && sel.head.char_offset <= sub_line_char_start + limit
                        {
                            head_pos = map_local_offset(
                                &pushed,
                                sub_line_char_start,
                                sel.head.char_offset,
                                logical_total,
                            );
                        }
                    }

                    // Track visible selected slice bounds and text to verify against `Cmd+C`.
                    let row_end = sub_line_char_start + sub_char_count;
                    if block_ix >= sel_start.block_ix && block_ix <= sel_end.block_ix {
                        let s = if block_ix == sel_start.block_ix {
                            sel_start.char_offset.max(sub_line_char_start)
                        } else {
                            sub_line_char_start
                        };
                        let e = if block_ix == sel_end.block_ix {
                            sel_end.char_offset.min(row_end)
                        } else {
                            row_end
                        };
                        if s < e {
                            let local_s = s - sub_line_char_start;
                            let local_e = (e - sub_line_char_start).min(sub_char_count);
                            let x0 = logical_chars.get(local_s).map_or(0.0, |c| c.x0);
                            let x1 = if local_e > 0 {
                                logical_chars
                                    .get(local_e - 1)
                                    .map_or(x0, |c| c.x0 + c.width)
                            } else {
                                x0
                            };
                            union_bounds(
                                &mut visible_sel_bounds,
                                Bounds::from_corners(
                                    gpui::point(gpui::px(base_x + x0), gpui::px(sub_y)),
                                    gpui::point(
                                        gpui::px(base_x + x1.max(x0)),
                                        gpui::px(sub_y + line_height),
                                    ),
                                ),
                            );
                            for c in &logical_chars[local_s..local_e] {
                                collected_selected.push(c.ch);
                            }
                        }
                        if append_nl
                            && (block_ix < sel_end.block_ix
                                || (block_ix == sel_end.block_ix
                                    && has_internal_nl
                                    && row_end < sel_end.char_offset))
                        {
                            collected_selected.push('\n');
                        }
                    }
                }

                cursor_char += sub_char_count;
            }

            hard_line_y += line_height * (sub_count as f32);
            cursor_char += 1; // hard newline inside region text
        }
    }

    let mapped_selection = match (anchor_pos, head_pos) {
        (Some(a), Some(h)) if a != h => Some((a, h)),
        _ => None,
    };

    (
        runs,
        mapped_selection,
        visible_sel_bounds,
        collected_selected,
    )
}

fn build_source_runs(
    rows: &[SourceRow],
    selection: Option<(usize, usize)>,
    selection_reversed: bool,
    caret_offset: usize,
    total_lines: usize,
    scale: f32,
) -> (
    Vec<A11yRun>,
    Option<((usize, usize), (usize, usize))>,
    Option<Bounds<Pixels>>,
    String,
) {
    let mut runs: Vec<A11yRun> = Vec::new();
    let mut anchor_pos: Option<(usize, usize)> = None;
    let mut head_pos: Option<(usize, usize)> = None;
    let mut caret_pos: Option<(usize, usize)> = None;
    let mut visible_sel_bounds: Option<Bounds<Pixels>> = None;
    let mut collected_selected = String::new();

    let (sel_start, sel_end, raw_anchor, raw_head) = match selection {
        Some((s, e)) if s < e => {
            if selection_reversed {
                (Some(s), Some(e), Some(e), Some(s))
            } else {
                (Some(s), Some(e), Some(s), Some(e))
            }
        }
        _ => (None, None, None, None),
    };

    for (ix, row) in rows.iter().enumerate() {
        let mut row_text = String::new();
        for tok in &row.tokens {
            row_text.push_str(&tok.text);
        }

        let row_left = f32::from(row.bounds.origin.x);
        let row_top = f32::from(row.bounds.origin.y);
        let row_height = f32::from(row.bounds.size.height).max(0.0);

        let mut logical_chars: Vec<LogicalChar> = Vec::with_capacity(row_text.len() + 1);
        let mut char_count = 0usize;
        for ch in row_text.chars() {
            let x0 = row
                .positions
                .get(char_count)
                .copied()
                .unwrap_or(0.0)
                .max(0.0);
            let x1 = row
                .positions
                .get(char_count + 1)
                .copied()
                .unwrap_or(x0)
                .max(x0);
            logical_chars.push(LogicalChar {
                ch,
                x0,
                width: (x1 - x0).max(0.0),
            });
            char_count += 1;
        }

        let next_diff_line = rows
            .get(ix + 1)
            .is_some_and(|next| next.visual.physical_line_idx != row.visual.physical_line_idx);
        let is_last_visible_eof =
            ix + 1 == rows.len() && row.visual.physical_line_idx + 1 >= total_lines;
        let append_nl = next_diff_line || (ix + 1 == rows.len() && !is_last_visible_eof);

        let end_x = logical_chars
            .last()
            .map_or(0.0, |c| c.x0 + c.width)
            .max(0.0);
        if append_nl {
            logical_chars.push(LogicalChar {
                ch: '\n',
                x0: end_x,
                width: 0.0,
            });
        }

        let pushed = push_chunked_line_runs(
            &mut runs,
            &logical_chars,
            row_left,
            row_top,
            row_height,
            scale,
        );

        let row_start = row.offset;
        let row_end = row_start + char_count;
        let logical_total = char_count + usize::from(append_nl);
        let max_offset = if append_nl { row_end + 1 } else { row_end };

        if caret_pos.is_none() && caret_offset >= row_start && caret_offset <= row_end {
            caret_pos = map_local_offset(&pushed, row_start, caret_offset, logical_total);
        }
        if let Some(a) = raw_anchor {
            if anchor_pos.is_none() && a >= row_start && a <= max_offset {
                anchor_pos = map_local_offset(&pushed, row_start, a, logical_total);
            }
        }
        if let Some(h) = raw_head {
            if head_pos.is_none() && h >= row_start && h <= max_offset {
                head_pos = map_local_offset(&pushed, row_start, h, logical_total);
            }
        }

        if let (Some(ss), Some(se)) = (sel_start, sel_end) {
            let s = ss.max(row_start);
            let e = se.min(row_end);
            if s < e {
                let local_s = s - row_start;
                let local_e = e - row_start;
                let x0 = logical_chars.get(local_s).map_or(0.0, |c| c.x0);
                let x1 = logical_chars
                    .get(local_e - 1)
                    .map_or(x0, |c| c.x0 + c.width);
                union_bounds(
                    &mut visible_sel_bounds,
                    Bounds::from_corners(
                        gpui::point(gpui::px(row_left + x0), gpui::px(row_top)),
                        gpui::point(
                            gpui::px(row_left + x1.max(x0)),
                            gpui::px(row_top + row_height),
                        ),
                    ),
                );
                for c in &logical_chars[local_s..local_e] {
                    collected_selected.push(c.ch);
                }
            }
            if append_nl && ss <= row_end && se > row_end {
                collected_selected.push('\n');
            }
        }
    }

    let mapped = match (anchor_pos, head_pos) {
        (Some(a), Some(h)) if a != h => Some((a, h)),
        _ => caret_pos.map(|c| (c, c)),
    };

    (runs, mapped, visible_sel_bounds, collected_selected)
}

impl WorkspaceView {
    fn a11y_document_label(&self) -> String {
        self.state
            .doc()
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "ZMark".to_string())
    }

    fn build_preview_a11y_snapshot(&self, window: &Window) -> Option<A11yTextSnapshot> {
        let bounds = self.preview_content_bounds?;
        let scale = window.scale_factor();
        let mut regions = self.rendered_regions.lock().unwrap().clone();
        regions.sort_by_key(|r| (r.block_ix, r.flat_char_offset));

        let selection = self.preview_selection;
        let canonical = selection
            .map(|sel| serialize_preview_selection(&self.state.doc().parsed, sel))
            .filter(|s| !s.is_empty());

        let (mut runs, mut mapped_sel, visible_sel_bounds, collected) =
            build_preview_runs(&regions, selection, scale);

        if let Some(ref exact_text) = canonical {
            let exact_match = mapped_sel.is_some() && collected == *exact_text;
            if !exact_match {
                let fallback_bounds = visible_sel_bounds.or(Some(bounds));
                let (fallback_runs, end_pos) =
                    build_fallback_runs(exact_text, fallback_bounds, scale);
                let reversed = selection.is_some_and(|s| s.head < s.anchor);
                runs = fallback_runs;
                mapped_sel = if reversed {
                    Some((end_pos, (0, 0)))
                } else {
                    Some(((0, 0), end_pos))
                };
            }
        } else {
            mapped_sel = None;
        }

        if runs.is_empty() {
            return None;
        }

        Some(A11yTextSnapshot {
            id: "zmark-active-text-preview",
            role: Role::Document,
            label: self.a11y_document_label(),
            bounds,
            runs,
            selection: mapped_sel,
        })
    }

    fn build_source_a11y_snapshot(&self, window: &Window) -> Option<A11yTextSnapshot> {
        let bounds = if self.block_edit.is_some() {
            self.preview_content_bounds.or(self.editor_content_bounds)?
        } else {
            self.editor_content_bounds?
        };
        let scale = window.scale_factor();
        let mut rows = self.active_source_rows().lock().unwrap().clone();
        rows.sort_by_key(|r| r.index);

        let selection = self.state.editor.selection();
        let reversed = self.state.editor.selection_reversed();
        let caret = self
            .state
            .editor
            .offset_for_position(self.state.editor.cursor());
        let total_lines = self.source_display_lines().len();

        let canonical = selection
            .filter(|(s, e)| s < e)
            .and_then(|_| self.state.editor.selected_text())
            .filter(|s| !s.is_empty());

        let (mut runs, mut mapped_sel, visible_sel_bounds, collected) =
            build_source_runs(&rows, selection, reversed, caret, total_lines, scale);

        if let Some(ref exact_text) = canonical {
            let truncated = truncate_utf8_boundary(exact_text, MAX_A11Y_FALLBACK_BYTES);
            let exact_match = mapped_sel.is_some()
                && collected == truncated
                && mapped_sel.is_some_and(|(a, b)| a != b);
            if !exact_match {
                let fallback_bounds = visible_sel_bounds.or(Some(bounds));
                let (fallback_runs, end_pos) =
                    build_fallback_runs(truncated, fallback_bounds, scale);
                runs = fallback_runs;
                mapped_sel = if reversed {
                    Some((end_pos, (0, 0)))
                } else {
                    Some(((0, 0), end_pos))
                };
            }
        }

        if runs.is_empty() {
            return None;
        }

        Some(A11yTextSnapshot {
            id: "zmark-active-text-editor",
            role: Role::MultilineTextInput,
            label: self.a11y_document_label(),
            bounds,
            runs,
            selection: mapped_sel,
        })
    }

    pub(super) fn render_a11y_text_bridge(
        &self,
        window: &Window,
        _cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        crate::platform::install_macos_a11y_focus_forwarder();
        if !window.is_a11y_active() || self.state.active.is_none() || self.lightbox.is_open {
            return None;
        }

        let preview_active = self.state.view_mode == ViewMode::Preview
            || (self.state.view_mode == ViewMode::Split
                && self.preview_focused
                && self.block_edit.is_none());

        let snapshot = if preview_active {
            self.build_preview_a11y_snapshot(window)
        } else {
            self.build_source_a11y_snapshot(window)
        }?;

        let claim_focus = self.focus_handle.is_focused(window)
            && !self.search_focused
            && self.state.pending_close.is_none()
            && self.state.pending_remove_root.is_none();

        let id = snapshot.id;
        let role = snapshot.role;
        let bounds = snapshot.bounds;

        Some(
            gpui::div()
                .id(id)
                .role(role)
                .absolute()
                .left(bounds.origin.x)
                .top(bounds.origin.y)
                .w(bounds.size.width)
                .h(bounds.size.height)
                .when(claim_focus, |el| el.aria_active_descendant())
                .a11y_synthetic_children(move |builder| emit_a11y_snapshot(snapshot, builder))
                .into_any_element(),
        )
    }
}
