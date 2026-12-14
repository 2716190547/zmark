//! Radial placement for broad, shallow mindmaps. Angles are measured in
//! elliptical coordinates so horizontal labels have room on either side.
use super::FlatNode;
use std::f64::consts::TAU;

const ASPECT: f64 = 2.25;

pub(super) fn layout(nodes: &mut [FlatNode], edges: &[(usize, usize)]) -> bool {
    let heads: Vec<_> = edges
        .iter()
        .filter_map(|&(p, c)| (p == 0).then_some(c))
        .collect();
    if heads.len() < 3
        || nodes.len() < 12
        || !nodes.iter().any(|n| n.depth == 2)
        || nodes.iter().any(|n| n.depth > 2)
    {
        return false;
    }

    // A heading owns the contiguous run up to the next heading in preorder.
    // Give even the smallest branch room for its heading and a gap.
    let weights: Vec<_> = heads
        .iter()
        .enumerate()
        .map(|(i, &head)| {
            let end = heads.get(i + 1).copied().unwrap_or(nodes.len());
            (end - head) as f64 + 1.0
        })
        .collect();
    let unit = TAU / weights.iter().sum::<f64>();
    let mut angle = -weights[0] * unit / 2.0;
    let mut placed = vec![0];
    let mut sectors = Vec::new();
    let mut blocked = Vec::new();
    // Reserve the inner ring before placing any leaves.
    for (&head, weight) in heads.iter().zip(weights) {
        let span = unit * weight;
        let axis = angle + span / 2.0;
        let ray = (ASPECT * axis.cos(), axis.sin());
        let radius = free_radius(nodes, head, &placed, ray, 155.0, &mut blocked);
        nodes[head].x = ray.0 * radius;
        nodes[head].y = ray.1 * radius;
        placed.push(head);
        sectors.push((axis, span, radius));
        angle += span;
    }

    for (i, &head) in heads.iter().enumerate() {
        let (axis, span, radius) = sectors[i];
        let end = heads.get(i + 1).copied().unwrap_or(nodes.len());
        // Leave a seam between neighboring fans. Limit very large branches
        // so even their outermost leaves project away from the center.
        let width = (span * 0.90).min(2.0);
        let step = width / (end - head - 1).max(1) as f64;
        // Pack near-horizontal rays first. Otherwise a long label on the
        // centerline can only escape a collision by moving a full width.
        let mut rays: Vec<_> = (head + 1..end)
            .map(|child| {
                let center = axis - width / 2.0 + (child - head) as f64 * step - step / 2.0;
                (child, center)
            })
            .collect();
        rays.sort_by(|a, b| a.1.sin().abs().total_cmp(&b.1.sin().abs()));
        for (child, center) in rays {
            let mut best = (f64::INFINITY, 0.0, 0.0);
            for shift in [0.0, -0.2, 0.2, -0.38, 0.38] {
                let theta = center + shift * step;
                let ray = (ASPECT * theta.cos(), theta.sin());
                let min_r = (radius + 115.0).max((radius + 42.0) / (theta - axis).cos());
                let r = free_radius(nodes, child, &placed, ray, min_r, &mut blocked);
                let cost = r + shift.abs() * step * r * 0.4;
                if cost < best.0 {
                    best = (cost, ray.0 * r, ray.1 * r);
                }
            }
            nodes[child].x = best.1;
            nodes[child].y = best.2;
            placed.push(child);
        }
    }
    true
}

// Intersect a ray with each existing label expanded by the moving label's
// half extents. The first gap in these intervals is the nearest safe radius.
fn free_radius(
    nodes: &[FlatNode],
    index: usize,
    placed: &[usize],
    ray: (f64, f64),
    mut radius: f64,
    blocked: &mut Vec<(f64, f64)>,
) -> f64 {
    let node = &nodes[index];
    blocked.clear();
    for &j in placed {
        let other = &nodes[j];
        let gap = if other.section == node.section && j != 0 {
            14.0
        } else {
            32.0
        };
        let mut enter = f64::NEG_INFINITY;
        let mut exit = f64::INFINITY;
        for (pos, delta, half) in [
            (other.x, ray.0, (node.width + other.width) / 2.0 + gap),
            (other.y, ray.1, (node.height + other.height) / 2.0 + gap),
        ] {
            if delta.abs() < 1e-10 {
                if pos.abs() > half {
                    exit = f64::NEG_INFINITY;
                }
                continue;
            }
            let a = (pos - half) / delta;
            let b = (pos + half) / delta;
            enter = enter.max(a.min(b));
            exit = exit.min(a.max(b));
        }
        if exit > radius && exit > enter {
            blocked.push((enter, exit));
        }
    }
    blocked.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    for &(start, end) in blocked.iter() {
        if start > radius {
            break;
        }
        radius = radius.max(end);
    }
    radius
}
