//! Display-synced loops for workspace scroll animations.
//!
//! Each loop runs one step per presented frame via `Window::on_next_frame`, so it
//! follows the display refresh rate. Steps receive the real time since the
//! previous frame and must scale their motion by it.

use super::*;
use std::rc::Weak;
use std::time::{Duration, Instant};

/// Frame length the per-step constants were tuned for (the old 16ms timer).
const REFERENCE_FRAME: Duration = Duration::from_millis(16);

/// A longer gap (hidden window, stalled main thread) counts as one slow frame
/// instead of jumping to catch up.
const MAX_FRAME_GAP: Duration = Duration::from_millis(100);

/// Owner handle of a running frame loop. Dropping it stops the loop before its
/// next step, the same way dropping a `Task` cancelled the old timer loops.
pub struct FrameLoop(#[allow(dead_code)] Rc<()>);

/// How many reference frames `dt` covers. Multiply per-frame steps by this.
pub(super) fn frame_scale(dt: Duration) -> f32 {
    dt.as_secs_f32() / REFERENCE_FRAME.as_secs_f32()
}

/// Turns a per-reference-frame easing fraction into one for `dt`, so the chase
/// converges at the same speed at 60Hz and 120Hz: `1 - (1 - k)^(dt/16ms)`.
pub(super) fn frame_ease(k: f32, dt: Duration) -> f32 {
    1.0 - (1.0 - k).powf(frame_scale(dt))
}

type Step =
    Box<dyn FnMut(&mut WorkspaceView, Duration, &mut Window, &mut Context<WorkspaceView>) -> bool>;

impl WorkspaceView {
    /// Runs `step` once per frame until it returns `false`, the returned handle
    /// is dropped, the view is released, or the window closes. `step` gets the
    /// time since the previous step (clamped to `MAX_FRAME_GAP`).
    pub(super) fn frame_loop(
        window: AnyWindowHandle,
        cx: &mut Context<Self>,
        step: impl FnMut(&mut Self, Duration, &mut Window, &mut Context<Self>) -> bool + 'static,
    ) -> FrameLoop {
        let token = Rc::new(());
        let alive = Rc::downgrade(&token);
        let view = cx.weak_entity();
        let start = cx.background_executor().now();
        let step: Step = Box::new(step);
        // Callers may only hold a `Context`, and the window is borrowed while it
        // dispatches events, so register the first frame once that finishes.
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, _| {
                schedule_frame(window, alive, view, start, step)
            });
        });
        FrameLoop(token)
    }
}

fn schedule_frame(
    window: &Window,
    alive: Weak<()>,
    view: WeakEntity<WorkspaceView>,
    last: Instant,
    mut step: Step,
) {
    if alive.strong_count() == 0 {
        return;
    }
    window.on_next_frame(move |window, cx| {
        if alive.strong_count() == 0 {
            return;
        }
        let now = cx.background_executor().now();
        let dt = now.saturating_duration_since(last).min(MAX_FRAME_GAP);
        let keep = view
            .update(cx, |this, cx| step(this, dt, window, cx))
            .unwrap_or(false);
        if keep {
            schedule_frame(window, alive, view, now, step);
        }
    });
}
