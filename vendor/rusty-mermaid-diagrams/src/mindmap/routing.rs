//! Resolve branch conflicts together, without moving or reordering labels.
use rusty_mermaid_core::{BBox, PathSegment, Point};

struct Curve {
    points: [Point; 4],
    visible: Vec<Point>,
    bounds: BBox,
}

impl Curve {
    fn new(from: BBox, to: BBox, port: f64, bend: f64) -> Self {
        // End inside the solid part of the capsule, never in a rounded corner.
        let start = Point::new(from.x, from.y);
        let end = Point::new(to.x + port * (to.width - to.height).max(0.0) / 2.0, to.y);
        let dx = end.x - start.x;
        let dy = end.y - start.y;
        let a = Point::new(
            start.x + 0.42 * dx - bend * dy,
            start.y + 0.28 * dy + bend * dx,
        );
        let b = Point::new(end.x - 0.42 * dx - bend * dy, end.y - 0.28 * dy + bend * dx);
        let points = [start, a, b, end];
        let steps = ((start.distance_to(a) + a.distance_to(b) + b.distance_to(end)) / 5.0)
            .ceil()
            .clamp(12.0, 256.0) as usize;
        let mut visible = Vec::with_capacity(steps);
        for i in 1..steps {
            let t = i as f64 / steps as f64;
            let u = 1.0 - t;
            let p = Point::new(
                u * u * u * start.x + 3.0 * u * t * (u * a.x + t * b.x) + t * t * t * end.x,
                u * u * u * start.y + 3.0 * u * t * (u * a.y + t * b.y) + t * t * t * end.y,
            );
            // Shared endpoints underneath a heading are not crossings.
            if !from.contains(p) && !to.contains(p) {
                visible.push(p);
            }
        }
        let bounds = visible
            .iter()
            .map(|p| BBox::new(p.x, p.y, 0.0, 0.0))
            .reduce(|a, b| a.union(&b))
            .unwrap_or(BBox::new(start.x, start.y, 0.0, 0.0));
        Self {
            points,
            visible,
            bounds,
        }
    }

    fn segments(self) -> Vec<PathSegment> {
        let [start, cp1, cp2, to] = self.points;
        vec![
            PathSegment::MoveTo(start),
            PathSegment::CubicTo { cp1, cp2, to },
        ]
    }
}

fn near(a: BBox, b: BBox) -> bool {
    (a.x - b.x).abs() < (a.width + b.width) / 2.0 + 6.0
        && (a.y - b.y).abs() < (a.height + b.height) / 2.0 + 6.0
}

fn side(a: Point, b: Point, p: Point) -> f64 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}

// Count a close parallel run separately from a crossing. This also catches
// nearly coincident lines that look like one connection with two ends.
fn conflict(a: &Curve, b: &Curve) -> (usize, usize) {
    let mut close = false;
    for ab in a.visible.windows(2) {
        let (p, q) = (ab[0], ab[1]);
        if !near(
            BBox::new(
                (p.x + q.x) / 2.0,
                (p.y + q.y) / 2.0,
                (p.x - q.x).abs(),
                (p.y - q.y).abs(),
            ),
            b.bounds,
        ) {
            continue;
        }
        for cd in b.visible.windows(2) {
            let (r, s) = (cd[0], cd[1]);
            if (p.x - r.x).abs() < 6.0 && (p.y - r.y).abs() < 6.0 {
                close = true;
            }
            if p.x.max(q.x) < r.x.min(s.x)
                || r.x.max(s.x) < p.x.min(q.x)
                || p.y.max(q.y) < r.y.min(s.y)
                || r.y.max(s.y) < p.y.min(q.y)
            {
                continue;
            }
            if side(p, q, r) * side(p, q, s) <= 0.0 && side(r, s, p) * side(r, s, q) <= 0.0 {
                return (1, 0);
            }
        }
    }
    (0, usize::from(close))
}

// Lexicographic order: prefer an uninterrupted stroke, then resolve
// crossings, then separate close neighbors. Stop once improvement is impossible.
type Score = (usize, usize, usize);

fn score(
    curve: &Curve,
    index: usize,
    edge: (usize, usize),
    labels: &[BBox],
    routes: &[Curve],
    limit: Score,
) -> Score {
    let mut hits = 0;
    for (i, label) in labels.iter().enumerate() {
        if i != edge.0 && i != edge.1 && near(curve.bounds, *label) {
            hits += curve.visible.iter().filter(|&&p| label.contains(p)).count();
            if hits > limit.0 {
                return limit;
            }
        }
    }
    let mut crossings = 0;
    let mut close = 0;
    for (j, other) in routes.iter().enumerate() {
        if j != index && near(curve.bounds, other.bounds) {
            let (cross, touch) = conflict(curve, other);
            crossings += cross;
            close += touch;
            if (hits, crossings, close) >= limit {
                return limit;
            }
        }
    }
    (hits, crossings, close)
}

pub(super) fn route(labels: &[BBox], edges: &[(usize, usize)]) -> Vec<Vec<PathSegment>> {
    let obstacles: Vec<_> = labels
        .iter()
        .map(|b| BBox::new(b.x, b.y, b.width + 10.0, b.height + 10.0))
        .collect();
    let mut routes: Vec<_> = edges
        .iter()
        .map(|&(p, c)| Curve::new(labels[p], labels[c], 0.0, 0.0))
        .collect();

    // Keep short, direct links stable. Route distant labels around them first,
    // then revisit conflicts after their neighbors have settled.
    let mut order: Vec<_> = (0..edges.len()).collect();
    let length = |i: usize| routes[i].points[0].distance_to(routes[i].points[3]);
    order.sort_by(|&a, &b| length(b).total_cmp(&length(a)));
    for _ in 0..2 {
        let mut changed = false;
        for &i in &order {
            let (p, c) = edges[i];
            let mut best = score(
                &routes[i],
                i,
                edges[i],
                &obstacles,
                &routes,
                (usize::MAX, 0, 0),
            );
            if best == (0, 0, 0) {
                continue;
            }
            // Try the nearer end first, before bending around a neighbor.
            let toward_parent = (labels[p].x - labels[c].x).signum();
            'search: for bend in [
                0.0_f64, -0.08, 0.08, -0.16, 0.16, -0.28, 0.28, -0.44, 0.44, -0.62, 0.62,
            ] {
                if best.0 == 0 && best.1 == 0 && bend.abs() > 0.16 {
                    break;
                }
                for offset in [0.0, 0.5, -0.5, 1.0, -1.0] {
                    let port = offset * toward_parent;
                    if port != 0.0 && labels[c].width <= labels[c].height {
                        continue;
                    }
                    let candidate = Curve::new(labels[p], labels[c], port, bend);
                    let cost = score(&candidate, i, edges[i], &obstacles, &routes, best);
                    if cost < best {
                        routes[i] = candidate;
                        best = cost;
                        changed = true;
                        if best == (0, 0, 0) {
                            break 'search;
                        }
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    routes.into_iter().map(Curve::segments).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staggered_siblings_keep_their_targets_and_clear_the_nearer_label() {
        let labels = [
            BBox::new(0.0, 0.0, 160.0, 34.0),
            BBox::new(0.0, 100.0, 120.0, 34.0),
            BBox::new(0.0, 200.0, 260.0, 34.0),
        ];
        let paths = route(&labels, &[(0, 1), (0, 2)]);
        assert_eq!(paths.len(), 2);
        for (i, path) in paths.iter().enumerate() {
            let [
                PathSegment::MoveTo(start),
                PathSegment::CubicTo { cp1, cp2, to },
            ] = path.as_slice()
            else {
                panic!("expected a single cubic branch")
            };
            assert!(labels[0].contains(*start));
            assert!(labels[i + 1].contains(*to));
            if i == 1 {
                for step in 1..100 {
                    let t = step as f64 / 100.0;
                    let u = 1.0 - t;
                    let point = Point::new(
                        3.0 * u * t * (u * cp1.x + t * cp2.x) + t * t * t * to.x,
                        3.0 * u * t * (u * cp1.y + t * cp2.y) + t * t * t * to.y,
                    );
                    assert!(!labels[1].contains(point));
                }
            }
        }
    }

    #[test]
    fn distinguish_visible_crossings_from_shared_origins() {
        let label = |x, y| BBox::new(x, y, 40.0, 30.0);
        let a = Curve::new(label(0.0, 0.0), label(200.0, 200.0), 0.0, 0.0);
        let b = Curve::new(label(0.0, 200.0), label(200.0, 0.0), 0.0, 0.0);
        let c = Curve::new(label(0.0, 0.0), label(-200.0, 200.0), 0.0, 0.0);
        assert_eq!(conflict(&a, &b).0, 1);
        assert_eq!(conflict(&a, &c), (0, 0));
    }
}
