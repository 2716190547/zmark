use crate::state::DocKey;
use gpui::{prelude::*, *};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::Instant,
};

#[derive(Default)]
pub struct SidebarSelection {
    pub selected: HashSet<DocKey>,
    pub initialized: bool,
    pub focus: Option<DocKey>,
    anchor: Option<DocKey>,
    pub rows: HashMap<DocKey, Bounds<Pixels>>,
    pub row_clips: HashMap<DocKey, Bounds<Pixels>>,
    pub batch_bounds: Option<Bounds<Pixels>>,
    painted_key: Option<DocKey>,
    current: Option<Bounds<Pixels>>,
    from: Option<Bounds<Pixels>>,
    started: Option<Instant>,
    last_relative_y: Option<Pixels>,
}
pub type SharedSelection = Arc<Mutex<SidebarSelection>>;
impl SidebarSelection {
    pub fn remap(&mut self, old: &std::path::Path, new: &std::path::Path) {
        let map = |key: DocKey| match key {
            DocKey::Path(path) => {
                DocKey::Path(zmark_core::file_ops::remap_path(&path, old, new).unwrap_or(path))
            }
            other => other,
        };
        self.selected = self.selected.drain().map(map).collect();
        self.focus = self.focus.take().map(map);
        self.anchor = self.anchor.take().map(map);
    }
    pub fn clear(&mut self) {
        self.initialized = true;
        self.selected.clear();
        self.focus = None;
        self.anchor = None;
    }
    pub fn click(&mut self, key: DocKey, shift: bool, additive: bool) {
        self.initialized = true;
        let is_file = matches!(key, DocKey::Path(_));
        let shift = shift && is_file;
        let additive = additive && is_file;
        if shift || additive {
            self.selected.retain(|key| matches!(key, DocKey::Path(_)));
        }
        let mut visible: Vec<_> = self
            .rows
            .iter()
            .filter(|(key, _)| matches!(key, DocKey::Path(_)))
            .map(|(k, b)| (k.clone(), b.origin.y))
            .collect();
        visible.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        if shift {
            if let (Some(start), Some(end)) = (
                visible
                    .iter()
                    .position(|(k, _)| Some(k) == self.anchor.as_ref()),
                visible.iter().position(|(k, _)| k == &key),
            ) {
                if !additive {
                    self.selected.clear();
                }
                for (k, _) in &visible[start.min(end)..=start.max(end)] {
                    self.selected.insert(k.clone());
                }
            } else {
                self.selected.insert(key.clone());
                self.anchor = Some(key.clone());
            }
        } else if additive {
            if !self.selected.remove(&key) {
                self.selected.insert(key.clone());
            }
            self.anchor = Some(key.clone());
        } else {
            self.selected.clear();
            self.selected.insert(key.clone());
            self.anchor = Some(key.clone());
        }
        self.focus = if self.selected.contains(&key) {
            Some(key)
        } else {
            self.selected.iter().next().cloned()
        };
    }
}

pub fn row_anchor(state: SharedSelection, key: DocKey) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            let clip = window.content_mask().bounds;
            let mut state = state.lock().unwrap();
            state.rows.insert(key.clone(), bounds);
            state.row_clips.insert(key.clone(), clip);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

pub fn selection_layer(
    state: SharedSelection,
    color: Hsla,
    reduce_motion: bool,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |layer_bounds, _, window, _| {
            let mut state = state.lock().unwrap();
            let old_len = state.selected.len();
            let visible: HashSet<_> = state.rows.keys().cloned().collect();
            state.selected.retain(|key| visible.contains(key));
            if old_len != state.selected.len() {
                window.request_animation_frame();
            }
            if state.selected.len() > 1 {
                for key in &state.selected {
                    if let Some(bounds) = state.rows.get(key) {
                        let clip = state.row_clips.get(key).copied();
                        if let Some(clip_bounds) = clip {
                            if clip_bounds.intersect(bounds).size.height <= px(0.) {
                                continue;
                            }
                        }
                        window.with_content_mask(
                            clip.map(|bounds| ContentMask { bounds }),
                            |window| {
                                window.paint_quad(fill(*bounds, color).corner_radii(px(6.)));
                            },
                        );
                    }
                }
                state.current = state
                    .focus
                    .as_ref()
                    .and_then(|key| state.rows.get(key))
                    .copied();
                state.painted_key = state.focus.clone();
                state.started = None;
                state.from = None;
                state.last_relative_y = state.current.map(|b| b.origin.y - layer_bounds.origin.y);
                return;
            }
            if !state
                .focus
                .as_ref()
                .is_some_and(|key| state.selected.contains(key))
            {
                state.focus = state.selected.iter().next().cloned();
            }
            let target = state
                .focus
                .as_ref()
                .and_then(|key| state.rows.get(key))
                .copied();
            let Some(target) = target else {
                state.current = None;
                state.painted_key = None;
                state.last_relative_y = None;
                return;
            };
            let relative_y = target.origin.y - layer_bounds.origin.y;
            let key_changed = state.painted_key != state.focus;
            let jumped_in_tree = !key_changed
                && state
                    .last_relative_y
                    .is_some_and(|prev| (relative_y - prev).abs() >= px(36.0));
            if key_changed || jumped_in_tree {
                state.from = state.current;
                state.started = Some(Instant::now());
                state.painted_key = state.focus.clone();
            }
            state.last_relative_y = Some(relative_y);
            let delta = if reduce_motion {
                1.0
            } else {
                state
                    .started
                    .map(|t| (t.elapsed().as_secs_f32() / 0.24).min(1.0))
                    .unwrap_or(1.0)
            };
            let value = 1.0 - (1.0 - delta).powi(3);
            let bounds = if let Some(from) = state.from.filter(|_| delta < 1.0) {
                Bounds::new(
                    point(
                        from.origin.x + (target.origin.x - from.origin.x) * value,
                        from.origin.y + (target.origin.y - from.origin.y) * value,
                    ),
                    size(
                        from.size.width + (target.size.width - from.size.width) * value,
                        from.size.height + (target.size.height - from.size.height) * value,
                    ),
                )
            } else {
                target
            };
            state.current = Some(bounds);
            let target_clip = if delta >= 1.0 {
                state
                    .focus
                    .as_ref()
                    .and_then(|key| state.row_clips.get(key).copied())
            } else {
                None
            };
            if let Some(clip_bounds) = target_clip {
                if clip_bounds.intersect(&bounds).size.height <= px(0.) {
                    if delta < 1.0 {
                        window.request_animation_frame();
                    }
                    return;
                }
            }
            window.with_content_mask(target_clip.map(|bounds| ContentMask { bounds }), |window| {
                window.paint_quad(fill(bounds, color).corner_radii(px(6.)));
            });
            if delta < 1.0 {
                window.request_animation_frame();
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::{point, px, size, Bounds, DocKey, HashSet, SidebarSelection};

    #[test]
    fn modifier_selection_excludes_drafts_and_shift_uses_file_rows() {
        let mut state = SidebarSelection::default();
        let draft = DocKey::Scratch(1);
        let a = DocKey::Path("a.md".into());
        let b = DocKey::Path("b.md".into());
        for (index, key) in [a.clone(), draft.clone(), b.clone()]
            .into_iter()
            .enumerate()
        {
            state.rows.insert(
                key,
                Bounds::new(
                    point(px(0.), px(index as f32 * 30.)),
                    size(px(100.), px(28.)),
                ),
            );
        }
        state.click(a.clone(), false, false);
        state.click(b.clone(), true, false);
        assert_eq!(state.selected, HashSet::from([a.clone(), b]));
        state.click(draft.clone(), false, true);
        assert_eq!(state.selected, HashSet::from([draft]));
        state.click(a.clone(), false, true);
        assert_eq!(state.selected, HashSet::from([a]));
    }
}
