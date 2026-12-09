pub mod drawer;
pub mod editor;
pub mod lightbox;
pub mod motion;
pub mod preview;
pub mod settings;
pub mod workspace;

pub mod sidebar_selection;
pub mod sidebar_view;
pub mod slide_thumb;
pub mod tooltip;

pub(crate) use tooltip::TooltipView;

pub(crate) const BASE_REM_SIZE: f32 = 16.0;

/// Convert a design dimension in logical pixels at 100% to a scalable length.
pub(crate) fn ui_rem(at_default_zoom: f32) -> gpui::Rems {
    gpui::rems(at_default_zoom / BASE_REM_SIZE)
}

pub(crate) fn ui_px(at_default_zoom: f32, window: &gpui::Window) -> gpui::Pixels {
    ui_rem(at_default_zoom).to_pixels(window.rem_size())
}
