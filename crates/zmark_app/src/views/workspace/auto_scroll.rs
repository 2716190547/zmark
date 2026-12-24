use super::*;
use std::time::{Duration, Instant};
use zmark_core::config::{Preferences, ShortcutActionId as Shortcut};

/// Independent of selection autoscroll and split-pane synchronization.
pub(super) struct AutoScroll {
    document: crate::state::DocKey,
    last_frame: Instant,
    motion: ScrollMotion,
    speed_hint_until: Option<Instant>,
}

/// Track the unrounded position independently of the screen's pixel grid.
/// A new rate starts at the current position, including the fractional part.
struct ScrollMotion {
    position: f64,
    last_output: f32,
    sampled_at: Instant,
}

impl ScrollMotion {
    fn new(offset: f32, now: Instant) -> Self {
        Self {
            position: f64::from(offset),
            last_output: offset,
            sampled_at: now,
        }
    }

    fn advance(&mut self, now: Instant, line_height: f32, speed: u16) {
        let elapsed = now.duration_since(self.sampled_at);
        self.sampled_at = now;
        // Keep normal slow frames intact, but never catch up after suspension.
        if elapsed <= Duration::from_millis(500) {
            let lines_per_second = (f64::from(speed) / 10.) / 4.;
            self.position += elapsed.as_secs_f64() * f64::from(line_height) * lines_per_second;
        }
    }

    fn output(&mut self, offset: f32, end: f32, scale: f32) -> f32 {
        // A remeasured block may move the viewport anchor. Preserve that correction.
        self.position += f64::from(offset) - f64::from(self.last_output);
        let scale = f64::from(scale);
        let pixels = (self.position * scale).round() / scale;
        self.last_output = (pixels as f32).clamp(offset.min(end), end);
        self.last_output
    }
}

impl WorkspaceView {
    pub(super) fn supports_auto_scroll(&self) -> bool {
        self.state.preferences.auto_scroll_enabled
            && self.state.active.is_some()
            && match self.state.view_mode {
                ViewMode::Preview => true,
                ViewMode::Source => self
                    .state
                    .doc()
                    .path
                    .as_deref()
                    .and_then(Path::extension)
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("txt")),
                ViewMode::Split => false,
            }
    }

    fn can_auto_scroll(&self) -> bool {
        self.supports_auto_scroll()
            && !self.sidebar_busy
            && !self.find.open
            && !self.is_renaming
            && !self.lightbox.is_open
            && self.state.pending_close.is_none()
            && self.state.pending_remove_root.is_none()
            && self.block_edit.is_none()
            && self.source_composition.is_none()
            && self.source_drag.is_none()
            && !self.is_preview_selecting
            && !self.editor_scrollbar_dragging.get()
            && !self.preview_list.is_scrollbar_dragging()
    }

    /// Flush a pending speed change even when a document or window is closing.
    pub(super) fn finish_auto_scroll(&mut self) {
        if self
            .auto_scroll
            .take()
            .is_some_and(|run| run.speed_hint_until.is_some())
        {
            self.state.save_preferences();
        }
    }

    pub(super) fn stop_auto_scroll(&mut self, cx: &mut Context<Self>) {
        if self.auto_scroll.is_some() {
            self.finish_auto_scroll();
            cx.notify();
        }
    }

    fn toggle_auto_scroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.auto_scroll.is_some() {
            self.stop_auto_scroll(cx);
            return;
        }
        if !self.can_auto_scroll() {
            return;
        }
        let Some(document) = self.state.active.clone() else {
            return;
        };
        self.cancel_pending_preview_seek();
        self.cancel_synced_scroll();
        window.focus(&self.focus_handle, cx);
        let now = Instant::now();
        self.auto_scroll = Some(AutoScroll {
            document,
            last_frame: now,
            motion: ScrollMotion::new(
                if self.state.view_mode == ViewMode::Preview {
                    self.preview_list.offset()
                } else {
                    self.editor_scroll_metrics().0
                },
                now,
            ),
            speed_hint_until: None,
        });
        Self::schedule_auto_scroll(now, window, cx);
        cx.notify();
    }

    fn schedule_auto_scroll(last: Instant, window: &Window, cx: &Context<Self>) {
        let view = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = view.update(cx, |this, cx| {
                // A queued frame from a previous run must not start a second loop.
                if this
                    .auto_scroll
                    .as_ref()
                    .is_some_and(|run| run.last_frame == last)
                {
                    this.advance_auto_scroll(window, cx);
                }
            });
        });
    }

    fn reading_line_height(&self) -> f32 {
        let prefs = &self.state.preferences;
        if self.state.view_mode == ViewMode::Preview {
            self.editor_font_size()
                * crate::platform::preview_reading_line_height(prefs.reading_mode)
        } else {
            crate::views::editor::calculate_line_row_height(
                self.editor_font_size(),
                prefs.line_height,
            )
        }
    }

    fn advance_auto_scroll(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !window.is_window_active()
            || !self.focus_handle.is_focused(window)
            || !self.can_auto_scroll()
            || self.state.active.as_ref() != self.auto_scroll.as_ref().map(|run| &run.document)
        {
            self.stop_auto_scroll(cx);
            return;
        }
        let preview = self.state.view_mode == ViewMode::Preview;
        let line = self.reading_line_height();
        let (offset, end) = if preview {
            (self.preview_list.offset(), self.preview_list.max_scroll())
        } else {
            let (offset, end, _) = self.editor_scroll_metrics();
            (offset, end)
        };
        let now = Instant::now();
        let Some(run) = self.auto_scroll.as_mut() else {
            return;
        };
        run.last_frame = now;
        run.motion
            .advance(now, line, self.state.preferences.auto_scroll_speed);
        let next = run.motion.output(offset, end, window.scale_factor());
        let hide_hint = run.speed_hint_until.is_some_and(|until| now >= until);
        if hide_hint {
            // Batch consecutive speed changes into one write when the speed hint fades.
            run.speed_hint_until = None;
            self.state.save_preferences();
        }
        if next != offset {
            if preview {
                self.preview_list.set_scroll_offset(next);
            } else {
                let scroll = &self.editor_scroll_handle.0.borrow().base_handle;
                scroll.set_offset(point(scroll.offset().x, px(-next)));
            }
        }
        if next >= end {
            self.stop_auto_scroll(cx);
            return;
        }
        if next != offset || hide_hint {
            self.canvas_view.update(cx, |_, cx| cx.notify());
        }
        Self::schedule_auto_scroll(now, window, cx);
    }

    fn change_auto_scroll_speed(&mut self, faster: bool, fine: bool, cx: &mut Context<Self>) {
        let line = self.reading_line_height();
        let Some(run) = &mut self.auto_scroll else {
            return;
        };
        let speed = &mut self.state.preferences.auto_scroll_speed;
        let next = Preferences::step_auto_scroll_speed(*speed, faster, fine);
        if next != *speed {
            // Settle the old rate at the input timestamp, not the next repaint.
            let now = Instant::now();
            run.motion.advance(now, line, *speed);
            *speed = next;
            run.speed_hint_until = Some(now + Duration::from_millis(1500));
            cx.notify();
        }
    }

    pub(super) fn auto_scroll_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.can_auto_scroll()
            || event.prefer_character_input
            || !self.focus_handle.is_focused(window)
        {
            return false;
        }
        let key = &event.keystroke;
        let matches = |action| {
            crate::actions::parse_shortcut_spec(
                self.state.preferences.shortcut_spec(action),
                cx.platform_info().os,
            )
            .is_some_and(|spec| crate::actions::same_keystroke(&spec, key))
        };
        if matches(Shortcut::ToggleAutoScroll)
            || (self.state.view_mode == ViewMode::Preview
                && matches(Shortcut::TogglePreviewAutoScroll))
        {
            if !event.is_held {
                self.toggle_auto_scroll(window, cx);
            }
            return true;
        }
        if self.auto_scroll.is_none() {
            return false;
        }
        // Explicit shortcuts win over Shift + a plain speed arrow.
        let fine_arrow = |action| {
            key.modifiers.shift
                && !key.modifiers.control
                && !key.modifiers.platform
                && !key.modifiers.alt
                && matches!(key.key.as_str(), "up" | "down")
                && self.state.preferences.shortcut_spec(action) == key.key
        };
        let faster = matches(Shortcut::AutoScrollFaster);
        if faster || matches(Shortcut::AutoScrollSlower) {
            if !event.is_held {
                self.change_auto_scroll_speed(faster, false, cx);
            }
        } else if fine_arrow(Shortcut::AutoScrollFaster) || fine_arrow(Shortcut::AutoScrollSlower) {
            self.change_auto_scroll_speed(fine_arrow(Shortcut::AutoScrollFaster), true, cx);
        } else if key.key == "escape" {
            self.stop_auto_scroll(cx);
        } else {
            if self.state.view_mode == ViewMode::Source
                || matches!(
                    key.key.as_str(),
                    "up" | "down" | "left" | "right" | "pageup" | "pagedown" | "home" | "end"
                )
            {
                self.stop_auto_scroll(cx);
            }
            return false;
        }
        true
    }

    fn speed_label(&self) -> String {
        let level = Preferences::auto_scroll_level(self.state.preferences.auto_scroll_speed);
        format!("{}×", f32::from(level) / 10.)
    }

    pub(super) fn render_auto_scroll_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.state.theme;
        let running = self.auto_scroll.is_some();
        let os = cx.platform_info().os;
        let tip = |action| {
            crate::actions::label_with_shortcut(
                zmark_core::i18n::localize_shortcut_action(action, self.state.strings),
                &self.state.preferences,
                action,
                os,
            )
        };
        let speed_button = |id: &'static str, action, icon, faster| {
            render_icon_button(
                id,
                tip(action),
                false,
                theme,
                svg()
                    .path(icon)
                    .size(ui_rem(14.))
                    .text_color(theme.text_muted),
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.change_auto_scroll_speed(faster, event.modifiers.shift, cx)
                }),
            )
        };
        // Expand toward the title so playback, view and document buttons stay put.
        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .mr(ui_rem(4.))
            .when(running, |el| {
                el.rounded(ui_rem(7.))
                    .bg(theme
                        .text_primary
                        .opacity(if theme.is_dark { 0.09 } else { 0.055 }))
                    .child(speed_button(
                        "auto_scroll_slower",
                        Shortcut::AutoScrollSlower,
                        "icons/minus.svg",
                        false,
                    ))
                    .child(
                        div()
                            .w(ui_rem(32.))
                            .text_center()
                            .text_size(ui_rem(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
                            .text_color(theme.text_primary)
                            .child(self.speed_label()),
                    )
                    .child(speed_button(
                        "auto_scroll_faster",
                        Shortcut::AutoScrollFaster,
                        "icons/plus.svg",
                        true,
                    ))
                    .child(
                        div()
                            .w(px(1.))
                            .h(ui_rem(14.))
                            .bg(theme.text_primary.opacity(0.15)),
                    )
            })
            .child(render_icon_button(
                "auto_scroll_toggle",
                tip(Shortcut::ToggleAutoScroll),
                false,
                theme,
                render_toolbar_icon(
                    if running {
                        "icons/pause.svg"
                    } else {
                        "icons/play.svg"
                    },
                    if running {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    },
                ),
                cx.listener(|this, _, window, cx| this.toggle_auto_scroll(window, cx)),
            ))
    }

    pub(super) fn auto_scroll_hint(&self) -> Option<Div> {
        self.auto_scroll.as_ref()?.speed_hint_until?;
        let theme = &self.state.theme;
        Some(
            div()
                .absolute()
                .bottom(ui_rem(24.))
                .w_full()
                .flex()
                .justify_center()
                .child(
                    div()
                        .rounded_full()
                        .bg(theme.text_primary)
                        .text_color(theme.bg)
                        .px(ui_rem(14.))
                        .py(ui_rem(5.))
                        .text_size(ui_rem(13.))
                        .child(self.speed_label()),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, Instant, ScrollMotion};

    #[test]
    fn speed_controls_distance_at_different_frame_intervals_and_scales() {
        for (frames, scale) in [(5, 1.), (60, 2.), (120, 2.)] {
            for (speed, distance) in [
                (5, 4.),
                (10, 8.),
                (20, 16.),
                (50, 40.),
                (80, 64.),
                (120, 96.),
                (100, 80.),
                (200, 160.),
                (300, 240.),
            ] {
                let start = Instant::now();
                let mut y = 1_000_000.;
                let mut motion = ScrollMotion::new(y, start);
                for frame in 1..=frames {
                    let t = Duration::from_secs_f64(f64::from(frame) / f64::from(frames));
                    motion.advance(start + t, 32., speed);
                    y = motion.output(y, 2_000_000., scale);
                }
                assert_eq!(y - 1_000_000., distance);
            }
        }
    }

    #[test]
    fn a_rate_change_between_frames_keeps_fractional_travel_and_layout_adjustments() {
        let start = Instant::now();
        let mut motion = ScrollMotion::new(100., start);
        // The first 50 ms at 1× contribute 0.4 px, then 100 ms at 2× add 1.6 px.
        motion.advance(start + Duration::from_millis(50), 32., 10);
        motion.advance(start + Duration::from_millis(150), 32., 20);
        assert_eq!(motion.output(100., 200., 2.), 102.);
        motion.advance(start + Duration::from_millis(400), 32., 20);
        // Reflow moved the anchor by 10 px. Keep the additional 4 px of reading.
        assert_eq!(motion.output(112., 200., 2.), 116.);
        motion.advance(start + Duration::from_secs(5), 32., 20);
        assert_eq!(motion.output(116., 200., 2.), 116.);
    }
}
