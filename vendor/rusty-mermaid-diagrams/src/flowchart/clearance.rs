use kurbo::{BezPath, PathEl};
use rusty_mermaid_core::{BBox, CurveType, PathSegment, Point, TextMeasure, Theme, interpolate};

use super::bridge::{EdgeLayout, SubgraphLayout};
use super::{SUBGRAPH_LABEL_OFFSET_X, SUBGRAPH_LABEL_OFFSET_Y, subgraph_label_style};
use crate::common::layout::NodeLayout;

const CLEARANCE: f64 = 4.0;

pub(super) fn clear_titles_and_labels(
    edges: &mut [EdgeLayout],
    nodes: &[NodeLayout],
    groups: &[SubgraphLayout],
    measurer: &impl TextMeasure,
) {
    let style = subgraph_label_style(&Theme::light());
    let titles: Vec<_> = groups
        .iter()
        .filter_map(|g| {
            let size = measurer.measure(g.label.as_deref()?, &style);
            let x = g.x - g.width / 2.0 + SUBGRAPH_LABEL_OFFSET_X + size.width / 2.0;
            let y = g.y - g.height / 2.0 + SUBGRAPH_LABEL_OFFSET_Y;
            Some(BBox::new(
                x,
                y,
                size.width + 2.0 * CLEARANCE,
                size.height + 2.0 * CLEARANCE,
            ))
        })
        .collect();
    let mut occupied = titles.clone();
    occupied.extend(nodes.iter().map(|n| BBox::new(n.x, n.y, n.width, n.height)));

    for edge in edges {
        let mut route = Vec::new();
        for title in &titles {
            // A basis spline stays within the bounding box of its control points.
            if edge.points.iter().all(|p| p.x < title.left())
                || edge.points.iter().all(|p| p.x > title.right())
                || edge.points.iter().all(|p| p.y < title.top())
                || edge.points.iter().all(|p| p.y > title.bottom())
            {
                continue;
            }
            if route.is_empty() {
                route = flatten(edge);
            }
            if let Some(detour) = bypass(&route, title) {
                edge.points.clone_from(&detour);
                edge.curve = CurveType::Linear;
                route = detour;
            }
        }
        if edge.label.is_none() {
            continue;
        }
        let b = &mut edge.label_box;
        let blocked = |b: &BBox| {
            occupied.iter().any(|other| {
                b.left() < other.right() + 2.0
                    && b.right() > other.left() - 2.0
                    && b.top() < other.bottom() + 2.0
                    && b.bottom() > other.top() - 2.0
            })
        };
        if blocked(b) {
            let original = *b;
            if route.is_empty() {
                route = flatten(edge);
            }
            // Try points on the actual visible line, closest to the reserved position first.
            let mut best = f64::INFINITY;
            for pair in route.windows(2) {
                let (a, end) = (pair[0], pair[1]);
                let steps = (a.distance_to(end) / 8.0).ceil().clamp(1.0, 128.0) as usize;
                for i in 0..=steps {
                    let p = lerp(a, end, i as f64 / steps as f64);
                    let distance = (p.x - original.x).hypot(p.y - original.y);
                    let candidate = BBox {
                        x: p.x,
                        y: p.y,
                        ..original
                    };
                    if distance < best && !blocked(&candidate) {
                        edge.label_box = candidate;
                        best = distance;
                    }
                }
            }
        }
        occupied.push(edge.label_box);
    }
}

fn lerp(a: Point, b: Point, t: f64) -> Point {
    Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

fn flatten(edge: &EdgeLayout) -> Vec<Point> {
    if edge.curve == CurveType::Linear {
        return edge.points.clone();
    }
    let mut path = BezPath::new();
    for segment in interpolate(&edge.points, edge.curve) {
        match segment {
            PathSegment::MoveTo(p) => path.move_to((p.x, p.y)),
            PathSegment::LineTo(p) => path.line_to((p.x, p.y)),
            PathSegment::CubicTo { cp1, cp2, to } => {
                path.curve_to((cp1.x, cp1.y), (cp2.x, cp2.y), (to.x, to.y))
            }
            _ => unreachable!("basis curves contain only lines and cubics"),
        }
    }
    let mut points = Vec::new();
    kurbo::flatten(path, 0.2, |el| {
        if let PathEl::MoveTo(p) | PathEl::LineTo(p) = el {
            points.push(Point::new(p.x, p.y));
        }
    });
    points
}

/// Portion of a segment strictly inside the protected rectangle.
fn clipped(a: Point, b: Point, r: &BBox) -> Option<(f64, f64)> {
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    for (p, delta, lo, hi) in [
        (a.x, b.x - a.x, r.left(), r.right()),
        (a.y, b.y - a.y, r.top(), r.bottom()),
    ] {
        if delta.abs() < 1e-10 {
            if p <= lo || p >= hi {
                return None;
            }
        } else {
            let (t, u) = ((lo - p) / delta, (hi - p) / delta);
            enter = enter.max(t.min(u));
            leave = leave.min(t.max(u));
        }
    }
    (enter < leave).then_some((enter, leave))
}

/// Replace each excursion into the title by the shorter walk around its perimeter.
fn bypass(points: &[Point], r: &BBox) -> Option<Vec<Point>> {
    let mut result = Vec::new();
    let mut resume = 0;
    let mut entry = None;
    for (i, pair) in points.windows(2).enumerate() {
        let Some((lo, hi)) = clipped(pair[0], pair[1], r) else {
            continue;
        };
        if entry.is_none() {
            if i == 0 && r.contains(pair[0]) {
                return None;
            }
            result.extend_from_slice(&points[resume..=i]);
            let start = lerp(pair[0], pair[1], lo);
            result.push(start);
            entry = Some(start);
        }
        if hi < 1.0
            || !r.contains(pair[1])
            || (hi == 1.0 && i + 2 < points.len() && clipped(pair[1], points[i + 2], r).is_none())
        {
            let end = lerp(pair[0], pair[1], hi);
            walk_border(entry.take().unwrap(), end, r, &mut result);
            result.push(end);
            resume = i + 1;
        }
    }
    if resume == 0 || entry.is_some() {
        return None;
    }
    result.extend_from_slice(&points[resume..]);
    result.dedup_by(|a, b| a.distance_to(*b) < 1e-8);
    Some(result)
}

fn walk_border(start: Point, end: Point, r: &BBox, out: &mut Vec<Point>) {
    let (w, h) = (r.width, r.height);
    let perimeter = 2.0 * (w + h);
    let offset = |p: Point| {
        if (p.y - r.top()).abs() < 1e-6 {
            p.x - r.left()
        } else if (p.x - r.right()).abs() < 1e-6 {
            w + p.y - r.top()
        } else if (p.y - r.bottom()).abs() < 1e-6 {
            w + h + r.right() - p.x
        } else {
            2.0 * w + h + r.bottom() - p.y
        }
    };
    let first = offset(start);
    let clockwise = (offset(end) - first).rem_euclid(perimeter);
    let reverse = clockwise > perimeter / 2.0;
    let distance = if reverse {
        perimeter - clockwise
    } else {
        clockwise
    };
    let mut corners = [
        (0.0, Point::new(r.left(), r.top())),
        (w, Point::new(r.right(), r.top())),
        (w + h, Point::new(r.right(), r.bottom())),
        (2.0 * w + h, Point::new(r.left(), r.bottom())),
    ];
    for (at, _) in &mut corners {
        *at = (if reverse { first - *at } else { *at - first }).rem_euclid(perimeter);
    }
    corners.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.extend(
        corners
            .into_iter()
            .filter(|(at, _)| *at > 0.0 && *at < distance)
            .map(|(_, p)| p),
    );
}
