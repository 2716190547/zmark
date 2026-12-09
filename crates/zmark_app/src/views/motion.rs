//! Small, shared motion helpers.
//!
//! GPUI 0.2.2 has no CSS transforms on `div`; motion here is limited to opacity
//! and small size/layout changes. When the user enables "Reduce motion" the
//! animation wrapper is skipped entirely instead of using a zero duration,
//! which would make `elapsed / duration` undefined.

use std::time::{Duration, Instant};

use gpui::{
    ease_out_quint, point, px, relative, size, Animation, AnimationExt, AnyElement, App,
    AvailableSpace, Bounds, ContentMask, Element, ElementId, GlobalElementId, Hsla,
    InspectorElementId, IntoElement, LayoutId, Pixels, SharedString, Style, Window,
};

/// Advances the dirty pulse only on a clean -> dirty transition.
pub fn advance_dirty_generation(was_dirty: bool, is_dirty: bool, generation: u64) -> (u64, bool) {
    let generation = if is_dirty && !was_dirty {
        generation.wrapping_add(1)
    } else {
        generation
    };
    (generation, is_dirty)
}

/// Applies a one-shot `ease_out_quint` animation, or returns the element as-is
/// when reduced motion is requested.
pub fn animated<E: IntoElement + 'static>(
    element: E,
    reduce_motion: bool,
    id: impl Into<SharedString>,
    duration_ms: u64,
    animator: impl Fn(E, f32) -> E + 'static,
) -> AnyElement {
    if reduce_motion {
        element.into_any_element()
    } else {
        element
            .with_animation(
                ElementId::Name(id.into()),
                Animation::new(Duration::from_millis(duration_ms)).with_easing(ease_out_quint()),
                animator,
            )
            .into_any_element()
    }
}

const FOLDER_EASING: gpui_base::motion::Easing = gpui_base::motion::Easing::CubicBezier {
    x1: 0.32,
    y1: 0.72,
    x2: 0.0,
    y2: 1.0,
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpringSample {
    pub value: f32,
    pub velocity: f32,
    pub running: bool,
}

#[derive(Clone, Copy, Debug)]
struct FolderSpringInner {
    from: f32,
    target: f32,
    started_at: Instant,
    duration: Duration,
    last_value: f32,
    running: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FolderSpring {
    inner: Option<FolderSpringInner>,
}

fn folder_transition_duration(target: f32, rows: usize) -> Duration {
    let ms = if target >= 0.5 {
        (175 + rows as u64 * 4).clamp(190, 260)
    } else {
        (145 + rows as u64 * 3).clamp(155, 220)
    };
    Duration::from_millis(ms)
}

impl FolderSpring {
    pub fn is_running(&self) -> bool {
        self.inner.is_some_and(|inner| inner.running)
    }

    pub fn seed_position(&mut self, position: f32, now: Instant) {
        let clamped = position.clamp(0.0, 1.0);
        self.inner = Some(FolderSpringInner {
            from: clamped,
            target: clamped,
            started_at: now,
            duration: Duration::ZERO,
            last_value: clamped,
            running: false,
        });
    }

    pub fn sample(
        &mut self,
        target: f32,
        rows: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> SpringSample {
        let now = cx.background_executor().now();
        let target = target.clamp(0.0, 1.0);
        let Some(inner) = &mut self.inner else {
            self.inner = Some(FolderSpringInner {
                from: target,
                target,
                started_at: now,
                duration: Duration::ZERO,
                last_value: target,
                running: false,
            });
            return SpringSample {
                value: target,
                velocity: 0.0,
                running: false,
            };
        };

        if cx.reduce_motion() {
            inner.from = target;
            inner.target = target;
            inner.started_at = now;
            inner.duration = Duration::ZERO;
            inner.last_value = target;
            inner.running = false;
            return SpringSample {
                value: target,
                velocity: 0.0,
                running: false,
            };
        }

        let eval = |state: &FolderSpringInner| -> (f32, bool) {
            if !state.running || state.duration.is_zero() {
                return (state.target, false);
            }
            let elapsed = now.saturating_duration_since(state.started_at);
            if elapsed >= state.duration {
                return (state.target, false);
            }
            let t = (elapsed.as_secs_f32() / state.duration.as_secs_f32()).clamp(0.0, 1.0);
            let k = FOLDER_EASING.sample(t).clamp(0.0, 1.0);
            (state.from + (state.target - state.from) * k, true)
        };

        let (current, still_running) = eval(inner);
        if (inner.target - target).abs() > 1e-4 {
            let distance = (target - current).abs().clamp(0.25, 1.0);
            let base = folder_transition_duration(target, rows);
            inner.from = current;
            inner.target = target;
            inner.started_at = now;
            inner.duration = base.mul_f32(distance);
            inner.last_value = current;
            inner.running = (target - current).abs() > 1e-4;
            if inner.running {
                window.request_animation_frame();
            }
            return SpringSample {
                value: current,
                velocity: 0.0,
                running: inner.running,
            };
        }

        inner.last_value = current;
        inner.running = still_running;
        if still_running {
            window.request_animation_frame();
        } else {
            inner.from = target;
            inner.duration = Duration::ZERO;
        }
        SpringSample {
            value: current,
            velocity: 0.0,
            running: still_running,
        }
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn folder_content_opacity(value: f32, expanded: bool) -> f32 {
    if expanded {
        smoothstep(0.0, 0.55, value)
    } else {
        smoothstep(0.05, 0.72, value)
    }
}

pub fn lerp_hsla(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let t = t.clamp(0.0, 1.0);
    Hsla {
        h: a.h + (b.h - a.h) * t,
        s: a.s + (b.s - a.s) * t,
        l: a.l + (b.l - a.l) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

/// Measured vertical reveal that computes child height in `request_layout` so
/// frame 0 never collapses to 0px, with a subtle vertical slide offset.
pub struct FolderReveal {
    id: ElementId,
    progress: f32,
    width_hint: f32,
    max_animated_height: Option<f32>,
    child: AnyElement,
}

impl FolderReveal {
    pub fn new(
        id: impl Into<ElementId>,
        progress: f32,
        width_hint: f32,
        max_animated_height: Option<f32>,
        child: impl IntoElement,
    ) -> Self {
        Self {
            id: id.into(),
            progress,
            width_hint,
            max_animated_height,
            child: child.into_any_element(),
        }
    }
}

impl IntoElement for FolderReveal {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for FolderReveal {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let width = self.width_hint.max(120.0);
        let measured = self.child.layout_as_root(
            size(
                AvailableSpace::Definite(px(width)),
                AvailableSpace::MinContent,
            ),
            window,
            cx,
        );
        let natural_h = f32::from(measured.height);
        let effective_h = self
            .max_animated_height
            .map_or(natural_h, |cap| natural_h.min(cap));
        let progress = self.progress.clamp(0.0, 1.0);
        let displayed_h = (effective_h * progress).max(0.0);
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = px(displayed_h).into();
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.child.layout_as_root(
            size(
                AvailableSpace::Definite(bounds.size.width),
                AvailableSpace::MinContent,
            ),
            window,
            cx,
        );
        let progress = self.progress.clamp(0.0, 1.0);
        let y_offset = px(-6.0 * (1.0 - progress));
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.child.prepaint_at(
                point(bounds.origin.x, bounds.origin.y + y_offset),
                window,
                cx,
            );
        });
    }

    fn paint(
        &mut self,
        _global_id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            self.child.paint(window, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_pulse_only_advances_on_clean_to_dirty() {
        assert_eq!(advance_dirty_generation(false, true, 4), (5, true));
        assert_eq!(advance_dirty_generation(true, true, 5), (5, true));
        assert_eq!(advance_dirty_generation(true, false, 5), (5, false));
        assert_eq!(advance_dirty_generation(false, true, 5), (6, true));
    }
}
