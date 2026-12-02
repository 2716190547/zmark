use kurbo::{BezPath, PathEl};
use rusty_mermaid_core::{BBox, CurveType, PathSegment, Point, interpolate};

use super::bridge::{EdgeLayout, SubgraphLayout};
use crate::common::layout::NodeLayout;

/// Move colliding edge captions along their own route. The route itself is read-only.
pub(super) fn place_edge_labels(
    edges: &mut [EdgeLayout],
    nodes: &[NodeLayout],
    groups: &[SubgraphLayout],
) {
    let mut occupied: Vec<_> = groups
        .iter()
        .filter_map(|g| {
            let (w, h) = g.title_size?;
            Some(BBox::new(
                g.x + (w - g.width) / 2.0,
                g.y + (h - g.height) / 2.0,
                w,
                h,
            ))
        })
        .collect();
    occupied.extend(nodes.iter().map(|n| BBox::new(n.x, n.y, n.width, n.height)));

    for edge in edges.iter_mut().filter(|e| e.label.is_some()) {
        let original = edge.label_box;
        let blocked = |b: &BBox| {
            occupied.iter().any(|r| {
                b.left() < r.right() + 2.0
                    && b.right() > r.left() - 2.0
                    && b.top() < r.bottom() + 2.0
                    && b.bottom() > r.top() - 2.0
            })
        };
        if blocked(&original) {
            let mut best = f64::INFINITY;
            for pair in flatten(&edge.points).windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let steps = (a.distance_to(b) / 8.0).ceil().clamp(1.0, 128.0) as usize;
                for i in 0..=steps {
                    let t = i as f64 / steps as f64;
                    let x = a.x + (b.x - a.x) * t;
                    let y = a.y + (b.y - a.y) * t;
                    let distance = (x - original.x).hypot(y - original.y);
                    let candidate = BBox { x, y, ..original };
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

fn flatten(points: &[Point]) -> Vec<Point> {
    let mut path = BezPath::new();
    for segment in interpolate(points, CurveType::Basis) {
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
