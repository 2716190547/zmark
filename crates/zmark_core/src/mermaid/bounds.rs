use super::replace_br_tags;

#[derive(Debug, Clone, Copy)]
struct Affine2D {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Affine2D {
    fn identity() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 0.0,
            f: 0.0,
        }
    }

    fn mul(self, rhs: Self) -> Self {
        Self {
            a: self.a * rhs.a + self.c * rhs.b,
            b: self.b * rhs.a + self.d * rhs.b,
            c: self.a * rhs.c + self.c * rhs.d,
            d: self.b * rhs.c + self.d * rhs.d,
            e: self.a * rhs.e + self.c * rhs.f + self.e,
            f: self.b * rhs.e + self.d * rhs.f + self.f,
        }
    }

    fn translate(tx: f64, ty: f64) -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: tx,
            f: ty,
        }
    }

    fn scale(sx: f64, sy: f64) -> Self {
        Self {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            e: 0.0,
            f: 0.0,
        }
    }

    fn rotate(degrees: f64, cx: f64, cy: f64) -> Self {
        let rad = degrees.to_radians();
        let (sin, cos) = rad.sin_cos();
        let rot = Self {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            e: 0.0,
            f: 0.0,
        };
        Self::translate(cx, cy)
            .mul(rot)
            .mul(Self::translate(-cx, -cy))
    }

    fn compose(self, t: rusty_mermaid_core::Transform) -> Self {
        match t {
            rusty_mermaid_core::Transform::Identity => self,
            rusty_mermaid_core::Transform::Translate(tx, ty) => self.mul(Self::translate(tx, ty)),
            rusty_mermaid_core::Transform::Scale(sx, sy) => self.mul(Self::scale(sx, sy)),
            rusty_mermaid_core::Transform::Rotate { degrees, cx, cy } => {
                self.mul(Self::rotate(degrees, cx, cy))
            }
        }
    }

    fn apply(self, p: rusty_mermaid_core::Point) -> rusty_mermaid_core::Point {
        rusty_mermaid_core::Point::new(
            self.a * p.x + self.c * p.y + self.e,
            self.b * p.x + self.d * p.y + self.f,
        )
    }

    fn max_scale(self) -> f64 {
        self.a.hypot(self.b).max(self.c.hypot(self.d))
    }
}

pub(super) struct Bounds {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl Bounds {
    pub(super) fn new() -> Self {
        Self {
            min_x: f64::INFINITY,
            min_y: f64::INFINITY,
            max_x: f64::NEG_INFINITY,
            max_y: f64::NEG_INFINITY,
        }
    }

    pub(super) fn include_point(&mut self, p: rusty_mermaid_core::Point) {
        if p.x.is_finite() && p.y.is_finite() {
            self.min_x = self.min_x.min(p.x);
            self.min_y = self.min_y.min(p.y);
            self.max_x = self.max_x.max(p.x);
            self.max_y = self.max_y.max(p.y);
        }
    }

    fn include_point_margin(&mut self, p: rusty_mermaid_core::Point, margin: f64) {
        if p.x.is_finite() && p.y.is_finite() {
            let m = if margin.is_finite() && margin > 0.0 {
                margin
            } else {
                0.0
            };
            self.min_x = self.min_x.min(p.x - m);
            self.min_y = self.min_y.min(p.y - m);
            self.max_x = self.max_x.max(p.x + m);
            self.max_y = self.max_y.max(p.y + m);
        }
    }

    fn include_rect_xf(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, xf: Affine2D) {
        use rusty_mermaid_core::Point;
        for pt in [
            Point::new(x0, y0),
            Point::new(x1, y0),
            Point::new(x0, y1),
            Point::new(x1, y1),
        ] {
            self.include_point(xf.apply(pt));
        }
    }

    pub(super) fn finish(self) -> Option<(f64, f64, f64, f64)> {
        if self.min_x.is_finite()
            && self.min_y.is_finite()
            && self.max_x.is_finite()
            && self.max_y.is_finite()
            && self.max_x >= self.min_x
            && self.max_y >= self.min_y
        {
            Some((self.min_x, self.min_y, self.max_x, self.max_y))
        } else {
            None
        }
    }
}

fn include_quad_bezier_xf(
    bounds: &mut Bounds,
    p0: rusty_mermaid_core::Point,
    cp: rusty_mermaid_core::Point,
    to: rusty_mermaid_core::Point,
    xf: Affine2D,
    margin: f64,
) {
    let q0 = xf.apply(p0);
    let q1 = xf.apply(cp);
    let q2 = xf.apply(to);
    bounds.include_point_margin(q0, margin);
    bounds.include_point_margin(q2, margin);

    let eval = |t: f64| {
        let u = 1.0 - t;
        rusty_mermaid_core::Point::new(
            u * u * q0.x + 2.0 * u * t * q1.x + t * t * q2.x,
            u * u * q0.y + 2.0 * u * t * q1.y + t * t * q2.y,
        )
    };
    for (c0, c1, c2) in [(q0.x, q1.x, q2.x), (q0.y, q1.y, q2.y)] {
        let denom = c0 - 2.0 * c1 + c2;
        if denom.abs() > 1e-12 {
            let t = (c0 - c1) / denom;
            if t > 0.0 && t < 1.0 {
                bounds.include_point_margin(eval(t), margin);
            }
        }
    }
}

fn include_cubic_bezier_xf(
    bounds: &mut Bounds,
    p0: rusty_mermaid_core::Point,
    cp1: rusty_mermaid_core::Point,
    cp2: rusty_mermaid_core::Point,
    to: rusty_mermaid_core::Point,
    xf: Affine2D,
    margin: f64,
) {
    let q0 = xf.apply(p0);
    let q1 = xf.apply(cp1);
    let q2 = xf.apply(cp2);
    let q3 = xf.apply(to);
    bounds.include_point_margin(q0, margin);
    bounds.include_point_margin(q3, margin);

    let eval = |t: f64| {
        let u = 1.0 - t;
        let u2 = u * u;
        let t2 = t * t;
        rusty_mermaid_core::Point::new(
            u2 * u * q0.x + 3.0 * u2 * t * q1.x + 3.0 * u * t2 * q2.x + t2 * t * q3.x,
            u2 * u * q0.y + 3.0 * u2 * t * q1.y + 3.0 * u * t2 * q2.y + t2 * t * q3.y,
        )
    };
    for (c0, c1, c2, c3) in [(q0.x, q1.x, q2.x, q3.x), (q0.y, q1.y, q2.y, q3.y)] {
        let a = -c0 + 3.0 * c1 - 3.0 * c2 + c3;
        let b = c0 - 2.0 * c1 + c2;
        let c = c1 - c0;
        if a.abs() < 1e-12 {
            if b.abs() > 1e-12 {
                let t = -c / (2.0 * b);
                if t > 0.0 && t < 1.0 {
                    bounds.include_point_margin(eval(t), margin);
                }
            }
        } else {
            let disc = b * b - a * c;
            if disc >= 0.0 {
                let s = disc.sqrt();
                for t in [(-b - s) / a, (-b + s) / a] {
                    if t > 0.0 && t < 1.0 {
                        bounds.include_point_margin(eval(t), margin);
                    }
                }
            }
        }
    }
}

fn include_svg_arc_xf(
    bounds: &mut Bounds,
    from: rusty_mermaid_core::Point,
    rx_in: f64,
    ry_in: f64,
    rotation_deg: f64,
    large_arc: bool,
    sweep: bool,
    to: rusty_mermaid_core::Point,
    xf: Affine2D,
    margin: f64,
) {
    bounds.include_point_margin(xf.apply(from), margin);
    bounds.include_point_margin(xf.apply(to), margin);

    let mut rx = rx_in.abs();
    let mut ry = ry_in.abs();
    if rx <= 1e-9 || ry <= 1e-9 || ((from.x - to.x).abs() <= 1e-9 && (from.y - to.y).abs() <= 1e-9)
    {
        return;
    }

    let phi = rotation_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx2 = (from.x - to.x) * 0.5;
    let dy2 = (from.y - to.y) * 0.5;
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;

    let mut rx_sq = rx * rx;
    let mut ry_sq = ry * ry;
    let x1p_sq = x1p * x1p;
    let y1p_sq = y1p * y1p;
    let lambda = x1p_sq / rx_sq + y1p_sq / ry_sq;
    if lambda > 1.0 {
        let scale = lambda.sqrt();
        rx *= scale;
        ry *= scale;
        rx_sq = rx * rx;
        ry_sq = ry * ry;
    }

    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let num = (rx_sq * ry_sq - rx_sq * y1p_sq - ry_sq * x1p_sq).max(0.0);
    let den = rx_sq * y1p_sq + ry_sq * x1p_sq;
    let coef = if den > 1e-12 {
        sign * (num / den).sqrt()
    } else {
        0.0
    };
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * -(ry * x1p / rx);
    let cx = cos_phi * cxp - sin_phi * cyp + (from.x + to.x) * 0.5;
    let cy = sin_phi * cxp + cos_phi * cyp + (from.y + to.y) * 0.5;

    let vec_angle = |ux: f64, uy: f64, vx: f64, vy: f64| -> f64 {
        (ux * vy - uy * vx).atan2(ux * vx + uy * vy)
    };
    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = vec_angle(1.0, 0.0, ux, uy);
    let mut dtheta = vec_angle(ux, uy, vx, vy);
    let tau = std::f64::consts::TAU;
    if !sweep && dtheta > 0.0 {
        dtheta -= tau;
    } else if sweep && dtheta < 0.0 {
        dtheta += tau;
    }

    let tx = (-ry * sin_phi).atan2(rx * cos_phi);
    let ty = (ry * cos_phi).atan2(rx * sin_phi);
    let pi = std::f64::consts::PI;
    for cand in [tx, tx + pi, ty, ty + pi] {
        let on_arc = if dtheta >= 0.0 {
            let off = (cand - theta1).rem_euclid(tau);
            off <= dtheta + 1e-9 || off >= tau - 1e-9
        } else {
            let off = (theta1 - cand).rem_euclid(tau);
            off <= (-dtheta) + 1e-9 || off >= tau - 1e-9
        };
        if on_arc {
            let (sin_t, cos_t) = cand.sin_cos();
            let px = cx + cos_phi * rx * cos_t - sin_phi * ry * sin_t;
            let py = cy + sin_phi * rx * cos_t + cos_phi * ry * sin_t;
            bounds.include_point_margin(xf.apply(rusty_mermaid_core::Point::new(px, py)), margin);
        }
    }
}

fn text_visible_width(line: &str, style: &rusty_mermaid_core::TextStyle) -> f64 {
    if let Some(spans) = rusty_mermaid_core::parse_inline_markdown(line) {
        let mut visible = String::with_capacity(line.len());
        for span in spans {
            visible.push_str(&span.text);
        }
        rusty_mermaid_core::SimpleTextMeasure::measure_raw(&visible, style).width
    } else {
        rusty_mermaid_core::SimpleTextMeasure::measure_raw(line, style).width
    }
}

fn accumulate_primitive(
    prim: &rusty_mermaid_core::Primitive,
    xf: Affine2D,
    theme: &rusty_mermaid::Theme,
    bounds: &mut Bounds,
) {
    use rusty_mermaid_core::{PathSegment, Point, Primitive, TextAnchor};

    match prim {
        Primitive::Rect { bbox, style, .. } => {
            let half_sw = if style.has_explicit_stroke() {
                style.resolved_stroke_width(theme) * 0.5
            } else {
                0.0
            };
            bounds.include_rect_xf(
                bbox.left() - half_sw,
                bbox.top() - half_sw,
                bbox.right() + half_sw,
                bbox.bottom() + half_sw,
                xf,
            );
        }
        Primitive::Circle {
            center,
            radius,
            style,
        } => {
            let half_sw = if style.has_explicit_stroke() {
                style.resolved_stroke_width(theme) * 0.5
            } else {
                0.0
            };
            let r = radius.abs() + half_sw;
            bounds.include_rect_xf(center.x - r, center.y - r, center.x + r, center.y + r, xf);
        }
        Primitive::Ellipse {
            center,
            rx,
            ry,
            style,
        } => {
            let half_sw = if style.has_explicit_stroke() {
                style.resolved_stroke_width(theme) * 0.5
            } else {
                0.0
            };
            let erx = rx.abs() + half_sw;
            let ery = ry.abs() + half_sw;
            bounds.include_rect_xf(
                center.x - erx,
                center.y - ery,
                center.x + erx,
                center.y + ery,
                xf,
            );
        }
        Primitive::Polygon { points, style } => {
            let margin = if style.has_explicit_stroke() {
                style.resolved_stroke_width(theme)
            } else {
                0.0
            } * xf.max_scale();
            for p in points {
                bounds.include_point_margin(xf.apply(*p), margin);
            }
        }
        Primitive::Path {
            segments,
            style,
            marker_start,
            marker_end,
        } => {
            let sw = if style.stroke.is_some() || style.stroke_width.is_some() {
                style.resolved_stroke_width(theme)
            } else {
                theme.default_stroke_width
            };
            let half_sw = (sw * 0.5) * xf.max_scale();
            let mut cur = Point::new(0.0, 0.0);
            let mut subpath_start = cur;
            for seg in segments {
                match *seg {
                    PathSegment::MoveTo(p) => {
                        bounds.include_point_margin(xf.apply(p), half_sw);
                        cur = p;
                        subpath_start = p;
                    }
                    PathSegment::LineTo(p) => {
                        bounds.include_point_margin(xf.apply(cur), half_sw);
                        bounds.include_point_margin(xf.apply(p), half_sw);
                        cur = p;
                    }
                    PathSegment::QuadTo { cp, to } => {
                        include_quad_bezier_xf(bounds, cur, cp, to, xf, half_sw);
                        cur = to;
                    }
                    PathSegment::CubicTo { cp1, cp2, to } => {
                        include_cubic_bezier_xf(bounds, cur, cp1, cp2, to, xf, half_sw);
                        cur = to;
                    }
                    PathSegment::ArcTo {
                        rx,
                        ry,
                        rotation,
                        large_arc,
                        sweep,
                        to,
                    } => {
                        include_svg_arc_xf(
                            bounds, cur, rx, ry, rotation, large_arc, sweep, to, xf, half_sw,
                        );
                        cur = to;
                    }
                    PathSegment::Close => {
                        cur = subpath_start;
                    }
                }
            }
            let marker_pad = (sw * 6.0).max(8.0) * xf.max_scale();
            if marker_start.is_some() {
                if let Some(PathSegment::MoveTo(p)) = segments.first() {
                    bounds.include_point_margin(xf.apply(*p), marker_pad);
                }
            }
            if marker_end.is_some() {
                if let Some(p) = segments.iter().rev().find_map(|s| s.endpoint()) {
                    bounds.include_point_margin(xf.apply(p), marker_pad);
                }
            }
        }
        Primitive::Arc {
            center,
            inner_r,
            outer_r,
            start_angle,
            end_angle,
            style,
        } => {
            let sw = style.stroke_width.unwrap_or(theme.default_stroke_width);
            let half_sw = (sw * 0.5) * xf.max_scale();
            let lo = start_angle.min(*end_angle);
            let hi = start_angle.max(*end_angle);
            let k_start = (lo / std::f64::consts::FRAC_PI_2).ceil() as i64;
            let k_end = (hi / std::f64::consts::FRAC_PI_2).floor() as i64;
            for r in [*outer_r, *inner_r] {
                if r <= 0.0 {
                    continue;
                }
                for angle in [*start_angle, *end_angle] {
                    let pt = Point::new(center.x + r * angle.cos(), center.y + r * angle.sin());
                    bounds.include_point_margin(xf.apply(pt), half_sw);
                }
                for k in k_start..=k_end {
                    let angle = (k as f64) * std::f64::consts::FRAC_PI_2;
                    if angle > lo && angle < hi {
                        let pt = Point::new(center.x + r * angle.cos(), center.y + r * angle.sin());
                        bounds.include_point_margin(xf.apply(pt), half_sw);
                    }
                }
            }
        }
        Primitive::Text {
            position,
            content,
            anchor,
            style,
        } => {
            let normalized = if content.contains('<') {
                std::borrow::Cow::Owned(replace_br_tags(content))
            } else {
                std::borrow::Cow::Borrowed(content.as_str())
            };
            let lines: Vec<&str> = normalized.split('\n').collect();
            let max_w = lines
                .iter()
                .map(|line| text_visible_width(line, style))
                .fold(0.0_f64, f64::max);
            let factor = if matches!(style.font_weight, rusty_mermaid_core::FontWeight::Bold) {
                1.12
            } else {
                1.06
            };
            let text_w = max_w * factor + 4.0;
            let (x0, x1) = match anchor {
                TextAnchor::Start => (position.x - 2.0, position.x + text_w),
                TextAnchor::Middle => (position.x - text_w * 0.5, position.x + text_w * 0.5),
                TextAnchor::End => (position.x - text_w, position.x + 2.0),
            };
            let lines_n = lines.len().max(1);
            let lh = style.font_size * 1.2;
            let total_h = lh * (lines_n - 1) as f64;
            let half_glyph = style.font_size * 0.75 + 2.0;
            let y0 = position.y - total_h * 0.5 - half_glyph;
            let y1 = position.y + total_h * 0.5 + half_glyph;
            bounds.include_rect_xf(x0, y0, x1, y1, xf);
        }
        Primitive::Group {
            transform,
            children,
        } => {
            let child_xf = xf.compose(*transform);
            for child in children {
                accumulate_primitive(child, child_xf, theme, bounds);
            }
        }
    }
}

pub(super) fn scene_content_bounds(
    scene: &rusty_mermaid::Scene,
    theme: &rusty_mermaid::Theme,
) -> Option<(f64, f64, f64, f64)> {
    let mut bounds = Bounds::new();
    let identity = Affine2D::identity();
    for elem in scene.elements() {
        accumulate_primitive(&elem.primitive, identity, theme, &mut bounds);
    }
    bounds.finish()
}
