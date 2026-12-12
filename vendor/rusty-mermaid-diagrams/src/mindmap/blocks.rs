//! Keep dense two-level branches together around the central topic.
use super::{FlatNode, push_branch, section_color};
use rusty_mermaid_core::{BBox, Color, PathSegment, Point, Primitive, Scene, Style};
use std::ops::Range;

const ROW: f64 = 10.0;
const PAD: f64 = 16.0;
const GAP: f64 = 2.0 * PAD + 20.0;
const FORK: f64 = 56.0;

pub(super) struct Group {
    range: Range<usize>,
    height: f64,
    vertical: bool,
}

pub(super) fn layout(nodes: &mut [FlatNode]) -> Vec<Group> {
    if nodes.len() < 16 || nodes.iter().any(|n| n.depth > 2) {
        return vec![];
    }
    // Preorder keeps each heading adjacent to all its leaves.
    let mut starts: Vec<_> = nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| (n.depth == 1).then_some(i))
        .collect();
    if starts.len() < 4 || starts.iter().any(|&i| !nodes[i].has_children) {
        return vec![];
    }
    starts.push(nodes.len());
    let mut groups: Vec<_> = starts
        .windows(2)
        .map(|pair| {
            let range = pair[0]..pair[1];
            let leaves = &nodes[range.start + 1..range.end];
            let stack = leaves.iter().map(|n| n.height + ROW).sum::<f64>() - ROW;
            Group {
                height: stack.max(nodes[range.start].height),
                range,
                vertical: false,
            }
        })
        .collect();

    // Rotate without changing cyclic order. The tallest group gets two
    // columns above the root. Choose its opposite to balance both sides.
    let top = (0..groups.len())
        .max_by(|&a, &b| groups[a].height.total_cmp(&groups[b].height))
        .unwrap();
    groups.rotate_left(top);
    let total: f64 = groups[1..].iter().map(|g| g.height + GAP).sum();
    let mut before = 0.0;
    let mut bottom = 1;
    while bottom < groups.len() - 1 && before + groups[bottom].height + GAP < total / 2.0 {
        before += groups[bottom].height + GAP;
        bottom += 1;
    }
    bottom = bottom.clamp(2, groups.len() - 2);
    let mut half = nodes[0].width / 2.0;
    for (index, sign) in [(0, -1.0), (bottom, 1.0)] {
        let group = &mut groups[index];
        group.vertical = true;
        let mut y = nodes[0].height / 2.0 + GAP + 12.0;
        let (head, leaves) = nodes[group.range.clone()].split_first_mut().unwrap();
        head.y = sign * (y + head.height / 2.0);
        half = half.max(head.width / 2.0);
        y += head.height + 22.0;
        for row in leaves.chunks_mut(2) {
            let h = row.iter().map(|n| n.height).fold(0.0, f64::max);
            let single = row.len() == 1;
            for (i, n) in row.iter_mut().enumerate() {
                let direction = if single {
                    0.0
                } else if i == 0 {
                    -1.0
                } else {
                    1.0
                };
                n.x = direction * (18.0 + n.width / 2.0);
                n.y = sign * (y + h / 2.0);
                half = half.max(n.x.abs() + n.width / 2.0);
            }
            y += h + ROW;
        }
    }
    groups[bottom + 1..].reverse();
    for (side, sign) in [(&groups[1..bottom], 1.0), (&groups[bottom + 1..], -1.0)] {
        let mut y = -(side.iter().map(|g| g.height + GAP).sum::<f64>() - GAP) / 2.0;
        for g in side {
            let x = half + 116.0;
            let (head, leaves) = nodes[g.range.clone()].split_first_mut().unwrap();
            head.x = sign * (x + head.width / 2.0);
            head.y = y + g.height / 2.0;
            let stack = leaves.iter().map(|n| n.height + ROW).sum::<f64>() - ROW;
            let mut row = head.y - stack / 2.0;
            for n in leaves {
                n.x = sign * (x + head.width + FORK + n.width / 2.0);
                n.y = row + n.height / 2.0;
                row += n.height + ROW;
            }
            y += g.height + GAP;
        }
    }
    groups
}

pub(super) fn render(scene: &mut Scene, nodes: &[FlatNode], groups: &[Group]) {
    use PathSegment::{CubicTo, LineTo, MoveTo};
    let root = &nodes[0];
    for g in groups {
        let members = &nodes[g.range.clone()];
        let head = &members[0];
        let color = section_color(head.section);
        let left = members
            .iter()
            .map(|n| n.x - n.width / 2.0)
            .fold(f64::INFINITY, f64::min);
        let right = members
            .iter()
            .map(|n| n.x + n.width / 2.0)
            .fold(f64::NEG_INFINITY, f64::max);
        let top = members
            .iter()
            .map(|n| n.y - n.height / 2.0)
            .fold(f64::INFINITY, f64::min);
        let bottom = members
            .iter()
            .map(|n| n.y + n.height / 2.0)
            .fold(f64::NEG_INFINITY, f64::max);
        scene.push(Primitive::Rect {
            bbox: BBox::new(
                (left + right) / 2.0,
                (top + bottom) / 2.0,
                right - left + 2.0 * PAD,
                bottom - top + 2.0 * PAD,
            ),
            rx: 22.0,
            ry: 22.0,
            style: Style {
                fill: Some(Color::rgba(color.r, color.g, color.b, 23)),
                ..Default::default()
            },
        });
        let mut path = vec![MoveTo(Point::new(root.x, root.y))];
        let sign = (head.x - root.x).signum();
        if g.vertical {
            path.push(LineTo(Point::new(head.x, head.y)));
        } else {
            // Turn in the gutter between groups, clear of the top and bottom cards.
            let x = head.x - sign * head.width / 2.0;
            let dy = head.y - root.y;
            let lane = root.y + (root.height / 2.0 + 32.0) * dy / (dy.abs() + 100.0);
            let turn = x - sign * 100.0;
            path.push(CubicTo {
                cp1: Point::new(root.x + sign * root.width / 2.0, lane),
                cp2: Point::new(turn - sign * 24.0, lane),
                to: Point::new(turn, lane),
            });
            path.push(CubicTo {
                cp1: Point::new(x - sign * 40.0, lane),
                cp2: Point::new(x - sign * 60.0, head.y),
                to: Point::new(x, head.y),
            });
        }
        push_branch(scene, head.section, true, path);
        let mut branches = Vec::new();
        if g.vertical {
            branches.push(MoveTo(Point::new(head.x, head.y)));
            branches.push(LineTo(Point::new(head.x, members.last().unwrap().y)));
        }
        for n in &members[1..] {
            if g.vertical {
                branches.push(MoveTo(Point::new(head.x, n.y)));
                branches.push(LineTo(Point::new(n.x, n.y)));
            } else {
                let start = head.x + sign * head.width / 2.0;
                let mid = start + sign * FORK / 2.0;
                branches.push(MoveTo(Point::new(start, head.y)));
                branches.push(CubicTo {
                    cp1: Point::new(mid, head.y),
                    cp2: Point::new(mid, n.y),
                    to: Point::new(start + sign * FORK, n.y),
                });
            }
        }
        push_branch(scene, head.section, false, branches);
    }
}
