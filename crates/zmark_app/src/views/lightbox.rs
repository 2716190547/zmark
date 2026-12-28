use gpui::prelude::*;
use gpui::*;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use zmark_core::i18n::I18nStrings;

use crate::theme::ThemeColors;
use crate::views::workspace::WorkspaceView;

const LIGHTBOX_MARGIN_X: f32 = 24.0;
const LIGHTBOX_MARGIN_Y: f32 = 40.0;
const LIGHTBOX_PADDING: f32 = 16.0;
const LIGHTBOX_HUD_SPACE: f32 = 88.0;
const DEFAULT_IMAGE_SIZE: (f32, f32) = (800.0, 640.0);

#[inline]
fn is_svg_path(path: &std::path::Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

#[cfg(any(test, debug_assertions))]
pub static TEST_RELEASE_CALL_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

#[cfg(any(test, debug_assertions))]
pub static TEST_DROP_IMAGE_COUNT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Removes GPU texture from sprite atlas and increments test drop counter in test/debug builds.
#[inline]
pub fn drop_image_from_atlas(
    cx: &mut App,
    render_image: Arc<gpui::RenderImage>,
    window: &mut Window,
) {
    cx.drop_image(render_image, Some(window));
    #[cfg(any(test, debug_assertions))]
    TEST_DROP_IMAGE_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// Unified release function for exclusive lightbox images:
/// 1. Retrieves cached `RenderImage` via `window.get_asset::<ImgResourceLoader>`.
/// 2. If present, calls `drop_image_from_atlas(cx, render, window)` to remove GPU texture from sprite atlas.
/// 3. Purges from loading assets cache via `cx.remove_asset`.
pub fn release_lightbox_image(path: &std::path::Path, window: &mut Window, cx: &mut App) {
    #[cfg(any(test, debug_assertions))]
    TEST_RELEASE_CALL_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

    let resource = gpui::Resource::Path(std::sync::Arc::from(path));
    if let Some(Ok(render_image)) = window.get_asset::<gpui::ImgResourceLoader>(&resource, cx) {
        drop_image_from_atlas(cx, render_image, window);
    }
    cx.remove_asset::<gpui::ImgResourceLoader>(&resource);
}

#[derive(Debug, Clone, PartialEq)]
pub struct LightboxState {
    pub is_open: bool,
    pub svg_path: Option<PathBuf>,
    pub diagram_palette: Option<zmark_core::mermaid::DiagramStyle>,
    pub code_hash: Option<u64>,
    pub zoom: f32,
    /// Original logical size, independent of the displayed texture's pixel budget.
    pub natural_size: (f32, f32),
    pub is_fitted: bool,
    fit_zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub is_dragging: bool,
    pub drag_start_mouse: Option<(f32, f32)>,
    pub drag_start_pan: (f32, f32),
    /// Window size from the last render, to locate the card's resting center.
    viewport: (f32, f32),
}

impl Default for LightboxState {
    fn default() -> Self {
        Self::new()
    }
}

impl LightboxState {
    pub fn new() -> Self {
        Self {
            is_open: false,
            svg_path: None,
            diagram_palette: None,
            code_hash: None,
            zoom: 1.0,
            natural_size: DEFAULT_IMAGE_SIZE,
            is_fitted: false,
            fit_zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            is_dragging: false,
            drag_start_mouse: None,
            drag_start_pan: (0.0, 0.0),
            viewport: (0.0, 0.0),
        }
    }

    pub fn displayed_path(&self) -> Option<&PathBuf> {
        self.svg_path.as_ref()
    }

    // Only the path-only raster branch in render_lightbox loads an unowned asset.
    // Removing the cache entry lets GPUI reap its texture after the last painted frame.
    pub(super) fn release_raster_path(&self, cx: &mut App) {
        if let Some(path) = self.svg_path.as_deref().filter(|path| !is_svg_path(path)) {
            cx.remove_asset::<ImgResourceLoader>(&Resource::Path(Arc::from(path)));
        }
    }

    /// Opens the lightbox with the given image/SVG path.
    pub fn open(&mut self, svg_path: PathBuf, code_hash: u64) {
        let size = lightbox_image_size(&svg_path);
        self.open_with_size(svg_path, code_hash, size);
    }

    pub fn open_with_size(&mut self, svg_path: PathBuf, code_hash: u64, size: (f32, f32)) {
        self.natural_size = size;
        self.is_open = true;
        self.svg_path = Some(svg_path);
        self.code_hash = Some(code_hash);
        self.fit_zoom = 1.0;
        self.fit();
    }

    /// Closes the lightbox and resets view state.
    pub fn close(&mut self) {
        self.is_open = false;
        self.svg_path = None;
        self.diagram_palette = None;
        self.code_hash = None;
        self.natural_size = DEFAULT_IMAGE_SIZE;
        self.fit_zoom = 1.0;
        self.reset();
    }

    pub fn zoom_in(&mut self) {
        self.set_zoom(self.zoom + 0.25);
    }

    pub fn zoom_out(&mut self) {
        self.set_zoom(self.zoom - 0.25);
    }

    pub fn reset(&mut self) {
        self.zoom = 1.0;
        self.is_fitted = false;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.is_dragging = false;
        self.drag_start_mouse = None;
        self.drag_start_pan = (0.0, 0.0);
    }

    pub fn fit(&mut self) {
        self.reset();
        self.is_fitted = true;
    }

    pub fn update_viewport(&mut self, viewport: Size<Pixels>) {
        let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
        self.viewport = (width, height);
        if !self.is_fitted || !width.is_finite() || !height.is_finite() {
            return;
        }
        let available_width = (width - 2.0 * (LIGHTBOX_MARGIN_X + LIGHTBOX_PADDING)).max(1.0);
        let available_height =
            (height - LIGHTBOX_HUD_SPACE - 2.0 * (LIGHTBOX_MARGIN_Y + LIGHTBOX_PADDING)).max(1.0);
        self.fit_zoom =
            (available_width / self.natural_size.0).min(available_height / self.natural_size.1);
        self.zoom = self.fit_zoom;
    }

    pub fn set_zoom(&mut self, new_zoom: f32) {
        if !new_zoom.is_finite() {
            return;
        }
        // Keep fit reachable, even when intrinsic dimensions put it outside 20–500%.
        self.zoom = new_zoom.clamp(0.2 * self.fit_zoom.min(1.0), 5.0 * self.fit_zoom.max(1.0));
        self.is_fitted = false;
    }

    pub fn apply_scroll_zoom(&mut self, delta_y: f32) {
        self.apply_scroll_zoom_at(delta_y, None);
    }

    /// Wheel zoom that keeps the point under `cursor` (window coordinates) in place.
    pub fn apply_scroll_zoom_at(&mut self, delta_y: f32, cursor: Option<(f32, f32)>) {
        if !delta_y.is_finite() || delta_y == 0.0 {
            return;
        }
        // Reciprocal steps avoid drift and negative factors on large wheel events.
        let factor = 1.1_f32.powf((delta_y / 50.0).clamp(-8.0, 8.0));
        self.zoom_to_at(self.zoom * factor, cursor);
    }

    /// Pinch zoom around `cursor` (window coordinates), like a map.
    pub fn apply_pinch_zoom_at(&mut self, delta: f32, cursor: Option<(f32, f32)>) {
        if !delta.is_finite() || delta == 0.0 {
            return;
        }
        self.zoom_to_at(self.zoom * (1.0 + delta).clamp(0.5, 2.0), cursor);
    }

    /// Sets the zoom and shifts the pan so the image point under `cursor` stays
    /// under it. Without a cursor (or before the first render) zooms around the center.
    fn zoom_to_at(&mut self, new_zoom: f32, cursor: Option<(f32, f32)>) {
        let old_zoom = self.zoom;
        let pan_before = (self.pan_x, self.pan_y);
        self.set_zoom(new_zoom);
        let Some((x, y)) = cursor.filter(|(x, y)| x.is_finite() && y.is_finite()) else {
            return;
        };
        if self.viewport.0 <= 0.0 || old_zoom <= 0.0 || self.is_dragging {
            return;
        }
        let ratio = self.zoom / old_zoom;
        // The card rests centered in the area above the HUD; pan moves that center.
        let rest = (
            self.viewport.0 / 2.0,
            (self.viewport.1 - LIGHTBOX_HUD_SPACE) / 2.0,
        );
        let from_center = (x - rest.0 - pan_before.0, y - rest.1 - pan_before.1);
        self.pan_x = x - rest.0 - from_center.0 * ratio;
        self.pan_y = y - rest.1 - from_center.1 * ratio;
    }

    /// Two-finger trackpad scroll. macOS has already applied the user's
    /// scroll-direction setting, so the image follows the deltas as given.
    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() || (dx == 0.0 && dy == 0.0) || self.is_dragging {
            return;
        }
        self.pan_x += dx;
        self.pan_y += dy;
        self.is_fitted = false;
    }

    pub fn start_drag(&mut self, mouse_x: f32, mouse_y: f32) {
        self.is_dragging = true;
        self.drag_start_mouse = Some((mouse_x, mouse_y));
        self.drag_start_pan = (self.pan_x, self.pan_y);
    }

    pub fn update_drag(&mut self, mouse_x: f32, mouse_y: f32) {
        if let Some((start_x, start_y)) = self.drag_start_mouse {
            if self.is_dragging {
                let pan = (
                    self.drag_start_pan.0 + (mouse_x - start_x),
                    self.drag_start_pan.1 + (mouse_y - start_y),
                );
                if pan != (self.pan_x, self.pan_y) {
                    self.is_fitted = false;
                }
                (self.pan_x, self.pan_y) = pan;
            }
        }
    }

    pub fn end_drag(&mut self) {
        self.is_dragging = false;
        self.drag_start_mouse = None;
    }
}

fn lightbox_image_size(path: &std::path::Path) -> (f32, f32) {
    let (w, h) = if is_svg_path(path) {
        std::fs::read_to_string(path)
            .map(|svg| zmark_core::mermaid::extract_svg_dimensions(&svg))
            .map(|(w, h)| (w as f32, h as f32))
            .unwrap_or(DEFAULT_IMAGE_SIZE)
    } else {
        image::image_dimensions(path)
            .map(|(w, h)| (w as f32, h as f32))
            .unwrap_or(DEFAULT_IMAGE_SIZE)
    };
    if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
        (w.max(1.0), h.max(1.0))
    } else {
        DEFAULT_IMAGE_SIZE
    }
}

/// Physical pixel ceiling for a whole-SVG sharp rasterization in the lightbox.
/// Kept at 3MP (max side 2560px) so CPU + GPU memory stays ~<= 24MB.
const SHARP_MAX_SIDE: f32 = 2560.0;
const SHARP_MAX_PIXELS: f32 = 3_000_000.0;

/// Physical pixel size to re-rasterize the open SVG at, or (0, 0) when no re-render applies
/// (raster image, nothing open). Uses 64px steps up to 1024px and 256px steps above so
/// zooming avoids allocating dozens of distinct large backing buffers.
pub fn sharp_target_px(state: &LightboxState, scale_factor: f32) -> (u32, u32) {
    let is_svg = state.svg_path.as_deref().is_some_and(is_svg_path);
    if !state.is_open || !is_svg || !scale_factor.is_finite() || scale_factor <= 0.0 {
        return (0, 0);
    }
    let (w, h) = state.natural_size;
    let long = w.max(h);
    let requested = long * state.zoom * scale_factor;
    let step = if requested <= 1024.0 { 64.0 } else { 256.0 };
    let stepped = (requested / step).ceil() * step;
    // Apply both limits after rounding the long side to a reusable texture size.
    let scale = (stepped.min(SHARP_MAX_SIDE) / long).min((SHARP_MAX_PIXELS / (w * h)).sqrt());
    let pixels = |v: f32| ((v * scale).floor() as u32).max(1);
    (pixels(w), pixels(h))
}

/// The visible slice of an SVG that is too large to rasterize whole at the current zoom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SharpCrop {
    /// `(x, y, w, h)` in the diagram's natural size.
    pub region: (f32, f32, f32, f32),
    /// Physical pixel size to rasterize the region at.
    pub px: (u32, u32),
}

/// One view sample drives both pointer and trackpad gestures. Only input changes
/// extend the idle deadline, never a repaint caused by a completed raster.
#[derive(Default)]
pub(crate) struct SharpMotion {
    previous: Option<(f32, f32, f32, bool)>,
    changed: Option<Instant>,
    fast: bool,
    direction: (f32, f32),
    pub last_start: Option<Instant>,
    pub wake: Option<Instant>,
}

impl SharpMotion {
    pub fn sample(&mut self, state: &LightboxState, now: Instant) {
        let view = (state.pan_x, state.pan_y, state.zoom, state.is_dragging);
        let Some((x, y, zoom, dragging)) = self.previous.replace(view) else {
            return;
        };
        if dragging && !state.is_dragging {
            self.changed = None;
        } else if (x, y, zoom) != (view.0, view.1, view.2) {
            let elapsed = self.changed.map_or(1. / 60., |t| {
                now.saturating_duration_since(t)
                    .as_secs_f32()
                    .clamp(0.004, 0.05)
            });
            self.fast = zoom != view.2 || (x - view.0).hypot(y - view.1) > 900. * elapsed;
            // The viewport travels opposite to the card. Bias the existing
            // overscan margin without increasing its total size.
            self.direction = if zoom == view.2 {
                ((x - view.0).clamp(-1., 1.), (y - view.1).clamp(-1., 1.))
            } else {
                (0., 0.)
            };
            self.changed = Some(now);
        }
    }

    pub fn idle_deadline(&self, now: Instant) -> Option<Instant> {
        self.changed
            .map(|t| t + Duration::from_millis(100))
            .filter(|t| *t > now)
    }

    pub fn next_refresh(&self, now: Instant) -> Instant {
        let interval = Duration::from_millis(if self.fast { 120 } else { 80 });
        self.last_start.map_or(now, |start| start + interval)
    }

    fn pixel_budget(&self) -> f32 {
        if self.fast {
            1_500_000.
        } else {
            2_000_000.
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct SharpRequest {
    pub px: (u32, u32),
    pub crop: Option<SharpCrop>,
}

impl SharpRequest {
    pub fn new(state: &LightboxState, scale: f32) -> Self {
        let crop = sharp_crop(state, scale);
        let px = crop.map_or_else(|| sharp_target_px(state, scale), |c| c.px);
        Self { px, crop }
    }

    pub fn moving(mut self, state: &LightboxState, scale: f32, motion: &SharpMotion) -> Self {
        let budget = motion.pixel_budget();
        if self.crop.is_some() {
            if let Some(crop) = crop_with_budget(state, scale, budget, motion.direction) {
                self.crop = Some(crop);
                self.px = crop.px;
            }
        } else {
            let (w, h) = (self.px.0 as f32, self.px.1 as f32);
            if w * h > budget {
                let shrink = (budget / (w * h)).sqrt();
                self.px = ((w * shrink) as u32, (h * shrink) as u32);
            }
        }
        self
    }

    /// While moving, a late crop is still useful if at least half of the visible
    /// image is covered. It is always painted at its original diagram coordinates.
    pub fn overlaps_view(&self, state: &LightboxState) -> bool {
        let Some(crop) = self.crop else { return true };
        let Some(((x0, x1), (y0, y1))) = visible_display_rect(state) else {
            return false;
        };
        let (x, y, w, h) = crop.region;
        let z = state.zoom;
        let width = (x1.min((x + w) * z) - x0.max(x * z)).max(0.);
        let height = (y1.min((y + h) * z) - y0.max(y * z)).max(0.);
        width * height >= 0.5 * (x1 - x0) * (y1 - y0)
    }
}

const CROP_STEP: f32 = 128.0;
const CROP_SLACK: f32 = 0.12;

fn visible_display_rect(state: &LightboxState) -> Option<((f32, f32), (f32, f32))> {
    let (vw, vh) = state.viewport;
    let zoom = state.zoom;
    if vw <= 0.0
        || vh <= 0.0
        || !vw.is_finite()
        || !vh.is_finite()
        || !zoom.is_finite()
        || zoom <= 0.0
    {
        return None;
    }
    let (disp_w, disp_h) = (state.natural_size.0 * zoom, state.natural_size.1 * zoom);
    if !disp_w.is_finite() || !disp_h.is_finite() || disp_w <= 0.0 || disp_h <= 0.0 {
        return None;
    }
    // The card rests centered above the HUD and pan moves it, as in `zoom_to_at`.
    let origin_x = vw / 2.0 + state.pan_x - disp_w / 2.0;
    let origin_y = (vh - LIGHTBOX_HUD_SPACE) / 2.0 + state.pan_y - disp_h / 2.0;
    let visible_x = ((-origin_x).max(0.0), (vw - origin_x).min(disp_w));
    let visible_y = ((-origin_y).max(0.0), (vh - origin_y).min(disp_h));
    if visible_x.1 <= visible_x.0 || visible_y.1 <= visible_y.0 {
        return None;
    }
    Some((visible_x, visible_y))
}

/// When zoom x screen scale would exceed the crop budget, rasterizing the whole diagram
/// makes it blurry. Instead, returns the part on screen (plus slack so small pans keep it
/// covered), rasterized as densely as the budget allows. `None` when the whole diagram fits
/// the budget, is already on screen, or nothing is on screen.
pub fn sharp_crop(state: &LightboxState, scale_factor: f32) -> Option<SharpCrop> {
    crop_with_budget(state, scale_factor, SHARP_MAX_PIXELS, (0., 0.))
}

fn crop_with_budget(
    state: &LightboxState,
    scale_factor: f32,
    budget: f32,
    direction: (f32, f32),
) -> Option<SharpCrop> {
    let is_svg = state.svg_path.as_deref().is_some_and(is_svg_path);
    if !state.is_open || !is_svg || !scale_factor.is_finite() || scale_factor <= 0.0 {
        return None;
    }
    let (visible_x, visible_y) = visible_display_rect(state)?;
    let (vw, vh) = state.viewport;
    let zoom = state.zoom;
    let (disp_w, disp_h) = (state.natural_size.0 * zoom, state.natural_size.1 * zoom);
    let (full_w, full_h) = (disp_w * scale_factor, disp_h * scale_factor);
    if !(full_w.is_finite() && full_h.is_finite())
        || (full_w.max(full_h) <= SHARP_MAX_SIDE && full_w * full_h <= SHARP_MAX_PIXELS)
        || (visible_x.0 <= 0.0
            && visible_y.0 <= 0.0
            && visible_x.1 >= disp_w
            && visible_y.1 >= disp_h)
    {
        return None;
    }

    // Keep the pan margin and grid alignment only when they fit at native density.
    let (mut x0, mut x1) = visible_x;
    let (mut y0, mut y1) = visible_y;
    for fraction in [1.0, 0.5, 0.25] {
        let step = CROP_STEP * fraction;
        let expand = |(lo, hi): (f32, f32), viewport: f32, extent: f32, bias: f32| {
            let margin = viewport * CROP_SLACK * fraction;
            let start = ((lo - margin * (1. - bias)) / step).floor() * step;
            let end = ((hi + margin * (1. + bias)) / step).ceil() * step;
            (start.max(0.0), end.min(extent))
        };
        let x = expand(visible_x, vw, disp_w, direction.0);
        let y = expand(visible_y, vh, disp_h, direction.1);
        let w = (x.1 - x.0) * scale_factor;
        let h = (y.1 - y.0) * scale_factor;
        if w.max(h) <= SHARP_MAX_SIDE && w * h <= budget {
            (x0, x1) = x;
            (y0, y1) = y;
            break;
        }
    }

    let (w, h) = ((x1 - x0) * scale_factor, (y1 - y0) * scale_factor);
    let shrink = (SHARP_MAX_SIDE / w.max(h))
        .min((budget / (w * h)).sqrt())
        .min(1.0);
    Some(SharpCrop {
        region: (x0 / zoom, y0 / zoom, (x1 - x0) / zoom, (y1 - y0) / zoom),
        // Floor so rounding never lifts the slice past the pixel budget.
        px: (
            ((w * shrink).floor() as u32).max(1),
            ((h * shrink).floor() as u32).max(1),
        ),
    })
}

/// A higher density is also usable, especially when motion lowers the pixel budget.
pub fn sharp_crop_covers_viewport(
    state: &LightboxState,
    _scale_factor: f32,
    current: SharpCrop,
    wanted: SharpCrop,
) -> bool {
    let Some((visible_x, visible_y)) = visible_display_rect(state) else {
        return false;
    };
    let zoom = state.zoom;
    let (vis_x0, vis_x1) = (visible_x.0 / zoom, visible_x.1 / zoom);
    let (vis_y0, vis_y1) = (visible_y.0 / zoom, visible_y.1 / zoom);
    let (cx, cy, cw, ch) = current.region;
    let (_, _, ww, wh) = wanted.region;
    if cw <= 0.0 || ch <= 0.0 || ww <= 0.0 || wh <= 0.0 {
        return false;
    }
    let tol = 1e-3;
    let contains = cx <= vis_x0 + tol
        && cy <= vis_y0 + tol
        && cx + cw >= vis_x1 - tol
        && cy + ch >= vis_y1 - tol;
    if !contains {
        return false;
    }
    let cur_dx = current.px.0 as f32 / cw;
    let cur_dy = current.px.1 as f32 / ch;
    let want_dx = wanted.px.0 as f32 / ww;
    let want_dy = wanted.px.1 as f32 / wh;
    if want_dx <= 0.0 || want_dy <= 0.0 {
        return false;
    }
    let rx = cur_dx / want_dx;
    let ry = cur_dy / want_dy;
    rx >= 0.999 && ry >= 0.999
}

/// Returns true if an existing fallback raster already covers the actual physical display need.
pub fn fallback_covers_sharp_target(
    state: &LightboxState,
    scale_factor: f32,
    fb_px: (i32, i32),
) -> bool {
    if !state.is_open
        || !scale_factor.is_finite()
        || scale_factor <= 0.0
        || fb_px.0 <= 0
        || fb_px.1 <= 0
    {
        return false;
    }
    let (w, h) = state.natural_size;
    let raw_w = w * state.zoom * scale_factor;
    let raw_h = h * state.zoom * scale_factor;
    if !raw_w.is_finite() || !raw_h.is_finite() || raw_w <= 0.0 || raw_h <= 0.0 {
        return false;
    }
    let shrink = (SHARP_MAX_SIDE / raw_w.max(raw_h))
        .min((SHARP_MAX_PIXELS / (raw_w * raw_h)).sqrt())
        .min(1.0);
    let need_w = raw_w * shrink;
    let need_h = raw_h * shrink;
    (fb_px.0 as f32) * 1.15 >= need_w && (fb_px.1 as f32) * 1.15 >= need_h
}

pub(crate) fn clamp_filter_crop_px(
    natural: (f32, f32),
    region: (f32, f32, f32, f32),
    px: (u32, u32),
) -> (u32, u32) {
    let full_w = natural.0 * (px.0 as f32 / region.2.max(1e-3));
    let full_h = natural.1 * (px.1 as f32 / region.3.max(1e-3));
    if !full_w.is_finite() || !full_h.is_finite() || full_w <= 0.0 || full_h <= 0.0 {
        return px;
    }
    let shrink = (3000.0 / full_w.max(full_h))
        .min((4_000_000.0 / (full_w * full_h)).sqrt())
        .min(1.0);
    (
        ((px.0 as f32 * shrink).floor() as u32).max(1),
        ((px.1 as f32 * shrink).floor() as u32).max(1),
    )
}

/// Lives until the final fade-out frame so closing fades smoothly without re-decoding.
pub(crate) struct LightboxEffects {
    started: std::time::Instant,
    opacity: f32,
    exit_from: Option<f32>,
    #[cfg(target_os = "macos")]
    buttons: native::Buttons,
}

impl LightboxEffects {
    pub(crate) fn new(_window: &Window, cx: &App) -> Self {
        Self {
            #[cfg(target_os = "macos")]
            buttons: native::Buttons::for_window(_window),
            started: cx.background_executor().now(),
            opacity: 0.,
            exit_from: None,
        }
    }

    pub(crate) fn dismiss(&mut self, cx: &App) {
        if self.exit_from.is_none() {
            self.exit_from = Some(self.opacity);
            self.started = cx.background_executor().now();
        }
    }

    pub(crate) fn advance(&mut self, window: &Window, cx: &App, reduce_motion: bool) -> bool {
        if self.opacity == 1. && self.exit_from.is_none() {
            return false;
        }
        let duration = if self.exit_from.is_some() { 0.15 } else { 0.20 };
        let elapsed = cx
            .background_executor()
            .now()
            .saturating_duration_since(self.started);
        let t = if reduce_motion {
            1.
        } else {
            (elapsed.as_secs_f32() / duration).min(1.)
        };
        self.opacity = match self.exit_from {
            Some(from) => from * (1. - t * t),
            None => 1. - (1. - t).powi(3),
        };
        #[cfg(target_os = "macos")]
        self.buttons.set_factor(1. - 0.74 * self.opacity as f64);
        if t < 1. {
            window.request_animation_frame();
        }
        self.exit_from.is_some() && t >= 1.
    }
}

#[cfg(target_os = "macos")]
#[allow(unexpected_cfgs)]
mod native {
    use super::*;
    use objc::{msg_send, rc::StrongPtr, runtime::Object, sel, sel_impl};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    pub(super) struct Buttons(Vec<(StrongPtr, f64)>);

    impl Buttons {
        pub(super) fn for_window(window: &Window) -> Self {
            let mut buttons = Vec::new();
            if let Ok(handle) = HasWindowHandle::window_handle(window) {
                if let RawWindowHandle::AppKit(view) = handle.as_raw() {
                    // GPUI owns the NSView on the UI thread. Retain only its three
                    // standard controls so document switches can restore them too.
                    unsafe {
                        let view = view.ns_view.as_ptr().cast::<Object>();
                        let win: *mut Object = msg_send![view, window];
                        for kind in 0usize..3 {
                            let button: *mut Object = msg_send![win, standardWindowButton: kind];
                            if !button.is_null() {
                                let alpha: f64 = msg_send![button, alphaValue];
                                buttons.push((StrongPtr::retain(button), alpha));
                            }
                        }
                    }
                }
            }
            Self(buttons)
        }

        pub(super) fn set_factor(&self, factor: f64) {
            for (button, alpha) in &self.0 {
                unsafe {
                    let _: () = msg_send![**button, setAlphaValue: alpha * factor];
                }
            }
        }
    }

    impl Drop for Buttons {
        fn drop(&mut self) {
            self.set_factor(1.);
        }
    }
}

pub(crate) struct LightboxOverlayView {
    workspace: WeakEntity<WorkspaceView>,
}

impl LightboxOverlayView {
    pub(crate) fn new(workspace: Entity<WorkspaceView>, cx: &mut Context<Self>) -> Self {
        cx.observe(&workspace, |_, _, cx| cx.notify()).detach();
        Self {
            workspace: workspace.downgrade(),
        }
    }
}

impl Render for LightboxOverlayView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(workspace) = self.workspace.upgrade() else {
            return gpui::Empty.into_any_element();
        };
        let snapshot = workspace.update(cx, |ws, ws_cx| {
            if ws.lightbox.is_open && ws.lightbox_effects.is_none() {
                ws.lightbox_effects = Some(LightboxEffects::new(window, ws_cx));
            }
            if let Some(fx) = &mut ws.lightbox_effects {
                if fx.advance(window, ws_cx, ws.state.preferences.reduce_motion) {
                    ws.close_lightbox(window, ws_cx);
                }
            }
            if ws.lightbox.is_open || (ws.lightbox_effects.is_none() && ws.lightbox_sharp.is_some())
            {
                ws.lightbox.update_viewport(window.viewport_size());
                ws.schedule_lightbox_sharp(window, ws_cx);
            }
            ws.lightbox_effects.as_ref().map(|effects| {
                let sharp = ws
                    .lightbox_sharp
                    .as_ref()
                    .map(|(image, _)| image.clone())
                    .or_else(|| {
                        ws.lightbox_local_image
                            .as_ref()
                            .and_then(|image| image.render.clone())
                    });
                let sharp_region = sharp
                    .as_ref()
                    .and(ws.lightbox_sharp_crop)
                    .map(|crop| crop.region);
                let fallback_image = ws.lightbox_fallback.clone().or_else(|| {
                    ws.lightbox_local_image
                        .as_ref()
                        .and_then(|image| image.render.clone())
                });
                (
                    effects.opacity,
                    effects.exit_from.is_some(),
                    ws.lightbox.clone(),
                    sharp,
                    sharp_region,
                    fallback_image,
                    ws.state.theme.clone(),
                    ws.state.strings,
                )
            })
        });
        let Some((opacity, is_exiting, state, sharp, sharp_region, fallback_image, theme, strings)) =
            snapshot
        else {
            return gpui::Empty.into_any_element();
        };
        render_lightbox(
            opacity,
            is_exiting,
            &state,
            sharp,
            sharp_region,
            fallback_image,
            &theme,
            strings,
            cx,
        )
        .into_any_element()
    }
}

pub(crate) fn render_lightbox(
    opacity: f32,
    is_exiting: bool,
    state: &LightboxState,
    sharp: Option<Arc<RenderImage>>,
    sharp_region: Option<(f32, f32, f32, f32)>,
    fallback_image: Option<Arc<RenderImage>>,
    theme: &ThemeColors,
    strings: &'static I18nStrings,
    cx: &mut Context<LightboxOverlayView>,
) -> impl IntoElement {
    let (image_width, image_height) = state.natural_size;
    let pan_x = state.pan_x;
    let pan_y = state.pan_y;
    let zoom = state.zoom * (0.97 + 0.03 * opacity);
    let (vw, vh) = state.viewport;
    let left = (vw - image_width * zoom) / 2. - LIGHTBOX_PADDING + pan_x;
    let top = (vh - LIGHTBOX_HUD_SPACE - image_height * zoom) / 2. - LIGHTBOX_PADDING + pan_y;
    let is_dragging = state.is_dragging;
    let card_bg = if state.diagram_palette.is_some() {
        theme.diagram_surface()
    } else {
        theme.surface
    };
    let tooltip_colors = theme.tooltip_colors();
    let button = |id: &'static str, label: String| {
        gpui_base::Button::new(id)
            .debug_selector(move || id.into())
            .accessibility_label(label.clone())
            .focusable(false)
            .size(px(28.))
            .rounded_full()
            .cursor_pointer()
            .hover(|s| s.bg(white().opacity(0.12)))
            .active(|s| s.bg(white().opacity(0.20)))
            .tooltip(move |_, cx| {
                cx.new(|_| crate::views::TooltipView::new(label.clone(), tooltip_colors))
                    .into()
            })
    };
    let icon = |path: &'static str| svg().path(path).size(px(16.)).text_color(rgb(0xf4f4f5));
    let divider = || {
        div()
            .w(px(1.))
            .h(px(14.))
            .mx(px(3.))
            .bg(white().opacity(0.16))
    };

    let backdrop = div()
        .id("diagram_lightbox_backdrop")
        .debug_selector(|| "diagram_lightbox_backdrop".into())
        .absolute()
        .inset_0()
        .opacity(opacity)
        .bg(rgba(0x000000e0))
        .occlude() // block background mouse interactions
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden();
    backdrop
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                if let Some(ws) = this.workspace.upgrade() {
                    ws.update(cx, |ws, ws_cx| {
                        ws.dismiss_lightbox(window, ws_cx);
                    });
                    cx.notify();
                }
            }),
        )
        .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
            if let Some(ws) = this.workspace.upgrade() {
                let mut changed = false;
                ws.update(cx, |ws, _| {
                    if ws.lightbox.is_dragging {
                        if event.pressed_button == Some(MouseButton::Left) {
                            ws.lightbox.update_drag(
                                f32::from(event.position.x),
                                f32::from(event.position.y),
                            );
                        } else {
                            ws.lightbox.end_drag();
                        }
                        changed = true;
                    }
                });
                if changed {
                    cx.notify();
                }
            }
        }))
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, _, _window, cx| {
                if let Some(ws) = this.workspace.upgrade() {
                    let mut changed = false;
                    ws.update(cx, |ws, _| {
                        if ws.lightbox.is_dragging {
                            ws.lightbox.end_drag();
                            changed = true;
                        }
                    });
                    if changed {
                        cx.notify();
                    }
                }
            }),
        )
        .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
            let Some(ws) = this.workspace.upgrade() else {
                return;
            };
            let cursor = Some((f32::from(event.position.x), f32::from(event.position.y)));
            // A macOS trackpad (precise pixel deltas) pans with two fingers and zooms
            // by pinching or with Cmd held; a mouse wheel keeps zooming.
            ws.update(cx, |ws, _| {
                if let ScrollDelta::Pixels(p) = event.delta {
                    if cfg!(target_os = "macos")
                        && !event.modifiers.platform
                        && !event.modifiers.control
                    {
                        ws.lightbox.pan_by(f32::from(p.x), f32::from(p.y));
                        return;
                    }
                }
                let delta = match event.delta {
                    ScrollDelta::Pixels(p) => f32::from(p.y),
                    ScrollDelta::Lines(l) => l.y * 20.0,
                };
                // Zoom in when the wheel or fingers move up. With macOS natural scrolling
                // the system has already inverted the delta, so undo that first.
                let delta = if crate::platform::scroll_direction_inverted() {
                    -delta
                } else {
                    delta
                };
                ws.lightbox.apply_scroll_zoom_at(delta, cursor);
            });
            cx.stop_propagation();
            cx.notify();
        }))
        .on_pinch(cx.listener(|this, event: &PinchEvent, _window, cx| {
            if let Some(ws) = this.workspace.upgrade() {
                let cursor = Some((f32::from(event.position.x), f32::from(event.position.y)));
                ws.update(cx, |ws, _| {
                    ws.lightbox.apply_pinch_zoom_at(event.delta, cursor);
                });
                cx.stop_propagation();
                cx.notify();
            }
        }))
        .child(
            div()
                .id("lightbox_diagram_card")
                .debug_selector(|| "lightbox_diagram_card".into())
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(image_width * zoom + 2. * LIGHTBOX_PADDING))
                .h(px(image_height * zoom + 2. * LIGHTBOX_PADDING))
                .rounded(px(14.))
                .p(px(LIGHTBOX_PADDING))
                .shadow(vec![
                    BoxShadow::new(px(0.), px(12.), black().opacity(0.16)).blur_radius(px(32.)),
                    BoxShadow::new(px(0.), px(2.), black().opacity(0.08)).blur_radius(px(8.)),
                ])
                .bg(card_bg)
                .cursor(if is_dragging {
                    CursorStyle::ClosedHand
                } else {
                    CursorStyle::OpenHand
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        if let Some(ws) = this.workspace.upgrade() {
                            ws.update(cx, |ws, _| {
                                ws.lightbox.start_drag(
                                    f32::from(event.position.x),
                                    f32::from(event.position.y),
                                );
                            });
                            cx.notify();
                        }
                    }),
                )
                .children(
                    match (sharp, sharp_region, fallback_image, state.svg_path.as_ref()) {
                        // Cropped: the sharp image covers only the visible slice; reuse an
                        // already-decoded RenderImage underneath instead of loading the full
                        // SVG through GPUI's ImgResourceLoader.
                        (Some(image), Some((rx, ry, rw, rh)), fallback, _) => {
                            let crop_covers_all = rx <= 0.0
                                && ry <= 0.0
                                && rx + rw >= image_width
                                && ry + rh >= image_height;
                            Some(
                                div()
                                    .relative()
                                    .w(px(image_width * zoom))
                                    .h(px(image_height * zoom))
                                    .children(
                                        (!crop_covers_all && opacity >= 1.0)
                                            .then_some(fallback)
                                            .flatten()
                                            .map(|fb| {
                                                img(fb)
                                                    .absolute()
                                                    .top_0()
                                                    .left_0()
                                                    .w(px(image_width * zoom))
                                                    .h(px(image_height * zoom))
                                                    .object_fit(ObjectFit::Contain)
                                            }),
                                    )
                                    .child(
                                        img(image)
                                            .absolute()
                                            .left(px(rx * zoom))
                                            .top(px(ry * zoom))
                                            .w(px(rw * zoom))
                                            .h(px(rh * zoom))
                                            // Transparent edges must composite onto paper, not a magnified preview.
                                            .bg(card_bg)
                                            .object_fit(ObjectFit::Fill),
                                    )
                                    .into_any_element(),
                            )
                        }
                        (Some(image), None, _, _) => Some(
                            img(image)
                                .w(px(image_width * zoom))
                                .h(px(image_height * zoom))
                                .object_fit(ObjectFit::Contain)
                                .into_any_element(),
                        ),
                        (None, _, Some(fb), _) => Some(
                            img(fb)
                                .w(px(image_width * zoom))
                                .h(px(image_height * zoom))
                                .object_fit(ObjectFit::Contain)
                                .into_any_element(),
                        ),
                        // Non-SVG raster fallback when no decoded LocalImage is attached.
                        // SVGs wait for `lightbox_sharp` rather than triggering 2x ImgResourceLoader.
                        (None, _, None, Some(path)) if !is_svg_path(path) => Some(
                            img(path.clone())
                                .w(px(image_width * zoom))
                                .h(px(image_height * zoom))
                                .object_fit(ObjectFit::Contain)
                                .into_any_element(),
                        ),
                        (None, _, None, Some(_)) => Some(
                            div()
                                .w(px(image_width * zoom))
                                .h(px(image_height * zoom))
                                .into_any_element(),
                        ),
                        _ => None,
                    },
                ),
        )
        // Floating bottom HUD pill: [ - ] [ Current % ] [ + ] | [ 适应窗口 ] | [ 关闭 (Esc) ]
        .child(
            div()
                .id("lightbox_hud_pill")
                .debug_selector(|| "lightbox_hud_pill".into())
                .absolute()
                .bottom(px(32.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .items_center()
                .child(
                    div()
                        .px(px(6.))
                        .py(px(4.))
                        .rounded_full()
                        .bg(rgba(0x18191de8))
                        .border_1()
                        .border_color(white().opacity(0.12))
                        .shadow_md()
                        .flex()
                        .items_center()
                        .gap(px(2.))
                        .text_size(px(12.))
                        .text_color(rgb(0xf4f4f5))
                        .font_family(crate::platform::ui_font())
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            button("hud_btn_zoom_out", strings.lightbox_zoom_out.into())
                                .child(icon("icons/minus.svg"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(ws) = this.workspace.upgrade() {
                                        ws.update(cx, |ws, _| ws.lightbox.zoom_out());
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            button("hud_zoom_display", strings.lightbox_reset.into())
                                .w(px(54.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(format!("{:.0}%", state.zoom * 100.0))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(ws) = this.workspace.upgrade() {
                                        ws.update(cx, |ws, _| ws.lightbox.reset());
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(
                            button("hud_btn_zoom_in", strings.lightbox_zoom_in.into())
                                .child(icon("icons/plus.svg"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(ws) = this.workspace.upgrade() {
                                        ws.update(cx, |ws, _| ws.lightbox.zoom_in());
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(divider())
                        .child(
                            button("hud_btn_fit", strings.lightbox_fit_window.into())
                                .child(icon("icons/maximize.svg"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(ws) = this.workspace.upgrade() {
                                        ws.update(cx, |ws, _| ws.lightbox.fit());
                                        cx.notify();
                                    }
                                })),
                        )
                        .child(divider())
                        .child(
                            button("hud_btn_close", format!("{} (Esc)", strings.lightbox_close))
                                .child(icon("icons/x.svg"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(ws) = this.workspace.upgrade() {
                                        ws.update(cx, |ws, ws_cx| {
                                            ws.dismiss_lightbox(window, ws_cx);
                                        });
                                        cx.notify();
                                    }
                                })),
                        ),
                ),
        )
        .when(is_exiting, |el| {
            el.child(div().absolute().inset_0().occlude())
        })
}

#[cfg(test)]
mod pan_tests {
    use super::LightboxState;

    #[test]
    fn zoom_keeps_the_point_under_the_cursor() {
        let mut state = LightboxState::new();
        state.open_with_size(std::path::PathBuf::from("x.svg"), 1, (400.0, 200.0));
        state.update_viewport(gpui::size(gpui::px(1200.), gpui::px(888.)));
        state.set_zoom(1.0);
        // Rest center is (600, 400). A cursor 100px right of center, 50px below.
        let cursor = (700.0, 450.0);
        let image_point = |s: &LightboxState| {
            (
                (cursor.0 - 600.0 - s.pan_x) / s.zoom,
                (cursor.1 - 400.0 - s.pan_y) / s.zoom,
            )
        };
        let before = image_point(&state);
        state.apply_pinch_zoom_at(1.0, Some(cursor));
        let after = image_point(&state);
        assert!((state.zoom - 2.0).abs() < 1e-4);
        assert!(
            (before.0 - after.0).abs() < 1e-3 && (before.1 - after.1).abs() < 1e-3,
            "{before:?} -> {after:?}"
        );
        assert!((state.pan_x + 100.0).abs() < 1e-3 && (state.pan_y + 50.0).abs() < 1e-3);
    }

    #[test]
    fn two_finger_pan_moves_the_image_and_leaves_fit() {
        let mut state = LightboxState::new();
        state.pan_by(12.0, -8.0);
        assert_eq!((state.pan_x, state.pan_y), (12.0, -8.0));
        assert!(!state.is_fitted);
        state.pan_by(f32::NAN, 1.0);
        assert_eq!((state.pan_x, state.pan_y), (12.0, -8.0));
    }
}
