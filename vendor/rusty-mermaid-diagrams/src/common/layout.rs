use std::borrow::Cow;

use rusty_mermaid_core::{
    Point, Shape, SimpleTextMeasure, Style, TextMeasure, TextSize, TextStyle, parse_inline_markdown,
};

/// Text measurer that preserves literal `<` / `>` characters (e.g. `score < 0.60`)
/// while still resolving `<br>` line breaks and inline markdown markers.
#[derive(Debug, Clone, Copy, Default)]
pub struct SafeTextMeasure;

pub(crate) fn normalize_br_tags(s: &str) -> Cow<'_, str> {
    if !s.contains('<') {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let is_br = tail.get(..3).is_some_and(|p| p.eq_ignore_ascii_case("<br"));
        let close = is_br.then(|| tail.find('>')).flatten();
        match close {
            Some(end) if tail[3..end].trim().trim_start_matches('/').trim().is_empty() => {
                out.push('\n');
                rest = &tail[end + 1..];
            }
            _ => {
                out.push('<');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    Cow::Owned(out)
}

impl TextMeasure for SafeTextMeasure {
    fn measure(&self, text: &str, style: &TextStyle) -> TextSize {
        let normalized = normalize_br_tags(text);
        let mut max_width: f64 = 0.0;
        let mut line_count: usize = 0;
        for line in normalized.split('\n') {
            line_count += 1;
            let width = if let Some(spans) = parse_inline_markdown(line) {
                let mut visible = String::with_capacity(line.len());
                for span in spans {
                    visible.push_str(&span.text);
                }
                SimpleTextMeasure::measure_raw(&visible, style).width
            } else {
                SimpleTextMeasure::measure_raw(line, style).width
            };
            max_width = max_width.max(width);
        }
        let line_height = SimpleTextMeasure::measure_raw("", style).height;
        TextSize {
            width: max_width,
            height: line_count as f64 * line_height,
        }
    }
}

/// Edge stroke type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StrokeType {
    #[default]
    Normal,
    Thick,
    Dotted,
}

/// Arrow endpoint marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArrowEnd {
    #[default]
    Arrow,
    Circle,
    Cross,
    None,
}

#[derive(Debug)]
pub struct NodeLayout {
    pub id: String,
    pub label: String,
    pub shape: Shape,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub is_compound: bool,
    /// Resolved style from classDef, class, style, and :::class.
    pub custom_style: Option<Style>,
    pub label_color: Option<rusty_mermaid_core::Color>,
    /// Number of concurrent regions (0 = not concurrent).
    pub region_count: usize,
}

#[derive(Debug)]
pub struct EdgeLayout {
    pub src: String,
    pub dst: String,
    pub points: Vec<Point>,
    pub label: Option<String>,
    /// Measured label dimensions (width, height) for background rect.
    pub label_size: Option<(f64, f64)>,
    pub stroke: StrokeType,
    pub start_arrow: ArrowEnd,
    pub end_arrow: ArrowEnd,
    /// Resolved style from linkStyle statements.
    pub custom_style: Option<Style>,
}
