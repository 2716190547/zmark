/// Clamps the default width and height of an SVG to a texture budget (max_dimension),
/// while preserving the full viewBox coordinate fidelity and aspect ratio.
pub fn apply_texture_budget(svg: &str, max_dimension: f64) -> String {
    let Some((_, _, root_tag)) = find_root_svg_tag(svg) else {
        return svg.to_string();
    };
    let parse_dim = |name: &str| -> Option<f64> {
        let val = get_tag_attr(root_tag, name)?;
        if val.contains('%') {
            return None;
        }
        let num = val.trim().trim_end_matches("px").trim().parse::<f64>().ok()?;
        (num.is_finite() && num > 0.0).then_some(num)
    };
    if let (Some(w), Some(h)) = (parse_dim("width"), parse_dim("height")) {
        let max_side = w.max(h);
        if max_side > max_dimension && max_dimension > 0.0 {
            let ratio = max_dimension / max_side;
            return apply_texture_pixel_budget(svg, w * ratio, h * ratio);
        }
    }
    svg.to_string()
}


pub(super) fn apply_svg_bounds(svg: &str, bounds: (f64, f64, f64, f64), padding: f64) -> String {
    let (min_x, min_y, max_x, max_y) = bounds;
    if !min_x.is_finite()
        || !min_y.is_finite()
        || !max_x.is_finite()
        || !max_y.is_finite()
        || max_x < min_x
        || max_y < min_y
    {
        return svg.to_string();
    }

    let g_start_tag = match svg.find("<g transform=\"translate(") {
        Some(idx) => idx,
        None => return svg.to_string(),
    };
    let g_tag_end = match svg[g_start_tag..].find('>') {
        Some(idx) => g_start_tag + idx + 1,
        None => return svg.to_string(),
    };
    let header_end = match svg.find('>') {
        Some(idx) => idx + 1,
        None => return svg.to_string(),
    };
    if g_start_tag < header_end {
        return svg.to_string();
    }

    let pad = if padding.is_finite() && padding > 0.0 { padding } else { 20.0 };
    let content_w = max_x - min_x;
    let content_h = max_y - min_y;
    let new_w = (content_w + pad * 2.0).max(1.0);
    let new_h = (content_h + pad * 2.0).max(1.0);
    let new_tx = pad - min_x;
    let new_ty = pad - min_y;

    let new_header = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {:.2} {:.2}" width="{:.2}" height="{:.2}">"#,
        new_w, new_h, new_w, new_h
    );
    let prefix_before_g = &svg[header_end..g_start_tag];
    let new_g_tag = format!(r#"<g transform="translate({:.2}, {:.2})">"#, new_tx, new_ty);
    let suffix = &svg[g_tag_end..];

    format!("{}{}{}{}", new_header, prefix_before_g, new_g_tag, suffix)
}

/// Maps a window scale factor (e.g. 1.0, 1.25, 2.0) into discrete bucket IDs.
/// Bucketing avoids cache thrashing across minute resolution fluctuations.
pub fn scale_factor_to_bucket(scale_factor: f32) -> u8 {
    let sf = if scale_factor <= 0.0 || !scale_factor.is_finite() {
        1.0
    } else {
        scale_factor
    };
    (sf.clamp(1.0, 3.0) * 2.0).round() as u8
}

/// GPUI 0.2.2's `ImageAssetLoader` rasterizes SVGs via Resvg at `SMOOTH_SVG_SCALE_FACTOR = 2.0`.
pub const GPUI_SVG_DECODER_SCALE: f64 = 2.0;

/// Calculates HiDPI logical target dimensions subject to a strict 16MP / 4000px physical pixel budget
/// for the actual decoded `RenderImage` produced by GPUI's SVG decoder.
pub fn calculate_hidpi_dimensions(orig_w: f64, orig_h: f64, scale_factor: f32) -> (f64, f64) {
    let sf = if scale_factor <= 0.0 || !scale_factor.is_finite() {
        1.0
    } else {
        scale_factor
    };

    let (w, h) = if orig_w <= 0.0 || orig_h <= 0.0 || !orig_w.is_finite() || !orig_h.is_finite() {
        (1000.0, 600.0)
    } else {
        (orig_w, orig_h)
    };

    let effective_scale = scale_factor_to_bucket(sf) as f64 / 2.0;
    // The budget is a ceiling, not a target. GPUI decodes this SVG at a fixed 2x.
    let wanted_w = w * effective_scale;
    let wanted_h = h * effective_scale;
    const MAX_PHYSICAL_PIXELS: f64 = 16_000_000.0;
    const MAX_PHYSICAL_SIDE: f64 = 4000.0;
    let ratio = (MAX_PHYSICAL_PIXELS / (wanted_w * wanted_h)).sqrt()
        .min(MAX_PHYSICAL_SIDE / wanted_w.max(wanted_h)).min(1.0);
    let target_w = (wanted_w * ratio / GPUI_SVG_DECODER_SCALE).floor().max(1.0);
    let target_h = (wanted_h * ratio / GPUI_SVG_DECODER_SCALE).floor().max(1.0);
    let decoded_w = target_w * GPUI_SVG_DECODER_SCALE;
    let decoded_h = target_h * GPUI_SVG_DECODER_SCALE;

    assert!(
        decoded_w * decoded_h <= MAX_PHYSICAL_PIXELS + 1e-4,
        "decoded physical pixels {} exceed 16MP budget",
        decoded_w * decoded_h
    );
    assert!(
        decoded_w.max(decoded_h) <= MAX_PHYSICAL_SIDE + 1e-4,
        "decoded physical max side {} exceeds 4000 budget",
        decoded_w.max(decoded_h)
    );

    (target_w, target_h)
}

/// Inspects root `<svg ...>` tag and extracts width and height, falling back to viewBox or default (1000.0, 600.0).
pub fn extract_svg_dimensions(svg: &str) -> (f64, f64) {
    let root_tag = match find_root_svg_tag(svg) {
        Some((_, _, tag)) => tag,
        None => return (1000.0, 600.0),
    };

    let w_attr = get_tag_attr(root_tag, "width");
    let h_attr = get_tag_attr(root_tag, "height");

    if let (Some(w_str), Some(h_str)) = (w_attr, h_attr) {
        if !w_str.contains('%') && !h_str.contains('%') {
            let w_val = w_str.trim().trim_end_matches("px").trim().parse::<f64>();
            let h_val = h_str.trim().trim_end_matches("px").trim().parse::<f64>();
            if let (Ok(w), Ok(h)) = (w_val, h_val) {
                if w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite() {
                    return (w, h);
                }
            }
        }
    }

    // Fallback to viewBox
    let vb_attr = get_tag_attr(root_tag, "viewBox").or_else(|| get_tag_attr(root_tag, "viewbox"));
    if let Some(vb) = vb_attr {
        let parts: Vec<&str> = vb
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .collect();
        if parts.len() == 4 {
            let vb_w = parts[2].trim().parse::<f64>();
            let vb_h = parts[3].trim().parse::<f64>();
            if let (Ok(w), Ok(h)) = (vb_w, vb_h) {
                if w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite() {
                    return (w, h);
                }
            }
        }
    }

    (1000.0, 600.0)
}

/// Rewrites root `<svg ...>` dimensions to target_w and target_h while strictly preserving
/// vector viewBox coordinate fidelity and inner vector graphics.
pub fn apply_texture_pixel_budget(svg: &str, target_w: f64, target_h: f64) -> String {
    let (tag_start, tag_end, root_tag) = match find_root_svg_tag(svg) {
        Some(res) => res,
        None => return svg.to_string(),
    };

    let orig_num_w = get_tag_attr(root_tag, "width").and_then(|val| {
        if val.contains('%') {
            None
        } else {
            val.trim().trim_end_matches("px").trim().parse::<f64>().ok()
        }
    });
    let orig_num_h = get_tag_attr(root_tag, "height").and_then(|val| {
        if val.contains('%') {
            None
        } else {
            val.trim().trim_end_matches("px").trim().parse::<f64>().ok()
        }
    });

    let has_viewbox = find_attr_range(root_tag, "viewBox").is_some()
        || find_attr_range(root_tag, "viewbox").is_some();

    let mut new_tag = root_tag.to_string();

    // Preserve viewBox intact if present; synthesize if missing
    if !has_viewbox {
        let vb_val = if let (Some(w), Some(h)) = (orig_num_w, orig_num_h) {
            if w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite() {
                format!("0 0 {:.2} {:.2}", w, h)
            } else {
                format!("0 0 {:.2} {:.2}", target_w, target_h)
            }
        } else {
            format!("0 0 {:.2} {:.2}", target_w, target_h)
        };
        new_tag = set_or_insert_attr(&new_tag, "viewBox", &vb_val);
    }

    // Set or replace width and height
    new_tag = set_or_insert_attr(&new_tag, "width", &format!("{:.2}", target_w));
    new_tag = set_or_insert_attr(&new_tag, "height", &format!("{:.2}", target_h));

    format!("{}{}{}", &svg[..tag_start], new_tag, &svg[tag_end..])
}

/// Narrows an SVG to one rectangle of it so the rasterizer spends its pixel budget on
/// that part only. `region` is `(x, y, w, h)` in the diagram's natural size
/// (`natural` = `extract_svg_dimensions`), which can differ from the viewBox when a
/// texture budget rewrote width/height.
pub fn crop_svg_to_region(svg: &str, natural: (f64, f64), region: (f64, f64, f64, f64)) -> String {
    let (tag_start, tag_end, root_tag) = match find_root_svg_tag(svg) {
        Some(res) => res,
        None => return svg.to_string(),
    };
    let (nat_w, nat_h) = natural;
    let (rx, ry, rw, rh) = region;
    if !(nat_w > 0.0 && nat_h > 0.0 && rw > 0.0 && rh > 0.0) {
        return svg.to_string();
    }

    // Keep the author's viewBox, alignment and percentage geometry in the original
    // viewport. The outer SVG selects a slice in natural display coordinates.
    let inner = set_or_insert_attr(root_tag, "width", &nat_w.to_string());
    let mut inner = set_or_insert_attr(&inner, "height", &nat_h.to_string());
    for axis in ["x", "y"] {
        if find_attr_range(&inner, axis).is_some() {
            inner = set_or_insert_attr(&inner, axis, "0");
        }
    }
    if rx >= -1e-4
        && ry >= -1e-4
        && rx + rw <= nat_w + 1e-4
        && ry + rh <= nat_h + 1e-4
        && find_attr_range(&inner, "filter").is_none()
    {
        inner = set_or_insert_attr(&inner, "overflow", "visible");
    }
    format!(
        r#"{}<svg xmlns="http://www.w3.org/2000/svg" width="{rw}" height="{rh}" viewBox="{rx} {ry} {rw} {rh}">{inner}{}</svg>"#,
        &svg[..tag_start], &svg[tag_end..],
    )
}

pub(super) fn find_root_svg_tag(svg: &str) -> Option<(usize, usize, &str)> {
    let start = svg.find("<svg").or_else(|| svg.find("<SVG"))?;
    let after = &svg[start..];
    let end_rel = find_tag_end(after)?;
    let end = start + end_rel + 1;
    Some((start, end, &svg[start..end]))
}

fn find_tag_end(s: &str) -> Option<usize> {
    let mut in_quote: Option<char> = None;
    for (i, c) in s.char_indices() {
        match in_quote {
            Some(q) => {
                if c == q {
                    in_quote = None;
                }
            }
            None => {
                if c == '"' || c == '\'' {
                    in_quote = Some(c);
                } else if c == '>' {
                    return Some(i);
                }
            }
        }
    }
    None
}

pub(super) fn get_tag_attr<'a>(tag: &'a str, attr_name: &str) -> Option<&'a str> {
    let (start, end) = find_attr_range(tag, attr_name)?;
    let span = &tag[start..end];
    let eq_idx = span.find('=')?;
    let after_eq = span[eq_idx + 1..].trim();
    if after_eq.len() >= 2 {
        let first = after_eq.as_bytes()[0] as char;
        let last = after_eq.as_bytes()[after_eq.len() - 1] as char;
        if (first == '"' && last == '"') || (first == '\'' && last == '\'') {
            return Some(&after_eq[1..after_eq.len() - 1]);
        }
    }
    None
}

fn find_attr_range(tag: &str, attr_name: &str) -> Option<(usize, usize)> {
    let mut search_idx = 0;
    while let Some(rel_idx) = tag[search_idx..].find(attr_name) {
        let idx = search_idx + rel_idx;
        let valid_prefix = if idx == 0 {
            true
        } else {
            let prev = tag.as_bytes()[idx - 1];
            prev.is_ascii_whitespace() || prev == b'<'
        };

        if valid_prefix {
            let after_name = idx + attr_name.len();
            let rest = &tag[after_name..];
            let trimmed_rest = rest.trim_start();
            let ws_len = rest.len() - trimmed_rest.len();
            if let Some(after_eq) = trimmed_rest.strip_prefix('=') {
                let trimmed_after_eq = after_eq.trim_start();
                let ws_after_eq = after_eq.len() - trimmed_after_eq.len();
                if let Some(&quote) = trimmed_after_eq.as_bytes().first() {
                    if quote == b'"' || quote == b'\'' {
                        let val_start = 1;
                        if let Some(val_end) = trimmed_after_eq[val_start..].find(quote as char) {
                            let total_end = after_name
                                + ws_len
                                + 1
                                + ws_after_eq
                                + 1
                                + val_end
                                + 1;
                            return Some((idx, total_end));
                        }
                    }
                }
            }
        }
        search_idx = idx + attr_name.len();
    }
    None
}

fn set_or_insert_attr(tag: &str, attr_name: &str, new_value: &str) -> String {
    let range = find_attr_range(tag, attr_name)
        .or_else(|| find_attr_range(tag, &attr_name.to_lowercase()));
    if let Some((start, end)) = range {
        format!("{}{}=\"{}\"{}", &tag[..start], attr_name, new_value, &tag[end..])
    } else if tag.starts_with("<svg") || tag.starts_with("<SVG") {
        let prefix_len = 4;
        format!("<svg {}=\"{}\"{}", attr_name, new_value, &tag[prefix_len..])
    } else {
        tag.to_string()
    }
}

