mod blocks;
pub mod ir;
pub mod parser;

use rusty_mermaid_core::{
    BBox, Color, PathSegment, Point, Primitive, Scene, SimpleTextMeasure, Style, TextAnchor,
    TextStyle, Theme,
    force_layout::{ForceConfig, ForceGraph, ForceNode, layout as force_layout},
};

use crate::common::palette::tint_color;

use ir::{MindmapDiagram, MindmapNode, MindmapShape};

const NODE_PAD_X: f64 = 16.0;
const NODE_PAD_Y: f64 = 8.0;
const MIN_NODE_W: f64 = 60.0;
const SCENE_MARGIN: f64 = 40.0;

/// Section palette: root's child index determines color.
const SECTION_COLORS: [Color; 8] = [
    Color::rgb(78, 121, 167),
    Color::rgb(242, 142, 44),
    Color::rgb(225, 87, 89),
    Color::rgb(118, 183, 178),
    Color::rgb(89, 161, 79),
    Color::rgb(237, 201, 73),
    Color::rgb(175, 122, 161),
    Color::rgb(255, 157, 167),
];

pub fn to_scene(diagram: &MindmapDiagram, theme: &Theme) -> Scene {
    let mut flat_nodes: Vec<FlatNode> = Vec::new();
    let mut edges: Vec<(usize, usize)> = Vec::new();
    flatten(&diagram.root, &mut flat_nodes, &mut edges, None, 0, 0);

    if flat_nodes.is_empty() {
        return Scene::empty();
    }

    measure_nodes(&mut flat_nodes, theme);
    let groups = blocks::layout(&mut flat_nodes);
    if groups.is_empty() {
        layout_nodes(&mut flat_nodes, &edges);
    }

    let min_x = flat_nodes
        .iter()
        .map(|n| n.x - n.width / 2.0)
        .fold(f64::INFINITY, f64::min);
    let min_y = flat_nodes
        .iter()
        .map(|n| n.y - n.height / 2.0)
        .fold(f64::INFINITY, f64::min);
    let max_x = flat_nodes
        .iter()
        .map(|n| n.x + n.width / 2.0)
        .fold(f64::NEG_INFINITY, f64::max);
    let max_y = flat_nodes
        .iter()
        .map(|n| n.y + n.height / 2.0)
        .fold(f64::NEG_INFINITY, f64::max);

    let offset_x = -min_x + SCENE_MARGIN;
    let offset_y = -min_y + SCENE_MARGIN;
    for node in &mut flat_nodes {
        node.x += offset_x;
        node.y += offset_y;
    }

    let width = max_x - min_x + SCENE_MARGIN * 2.0;
    let height = max_y - min_y + SCENE_MARGIN * 2.0;
    let mut scene = Scene::new(width, height);

    if groups.is_empty() {
        render_mindmap_edges(&mut scene, &flat_nodes, &edges);
    } else {
        blocks::render(&mut scene, &flat_nodes, &groups);
    }
    render_mindmap_nodes(&mut scene, &flat_nodes, theme);

    scene
}

fn measure_nodes(flat_nodes: &mut [FlatNode], theme: &Theme) {
    for (i, node) in flat_nodes.iter_mut().enumerate() {
        let style = TextStyle {
            font_size: if i == 0 {
                theme.font_size_title
            } else {
                theme.font_size_node
            },
            ..Default::default()
        };
        let ts = SimpleTextMeasure::measure_raw(&node.text, &style);
        let w = (ts.width + NODE_PAD_X * 2.0).max(MIN_NODE_W);
        let h = ts.height + NODE_PAD_Y * 2.0;
        (node.width, node.height) = match node.shape {
            MindmapShape::Circle | MindmapShape::Bang => {
                let diameter = w.hypot(h)
                    / if node.shape == MindmapShape::Bang {
                        0.65
                    } else {
                        1.0
                    };
                (diameter, diameter)
            }
            MindmapShape::Cloud => (w * 1.1, h * 1.2),
            MindmapShape::Hexagon => (w + h * 0.6, h),
            _ => (w, h),
        };
    }
}

fn layout_nodes(flat_nodes: &mut [FlatNode], edges: &[(usize, usize)]) {
    let mut graph = ForceGraph::new();
    for (i, node) in flat_nodes.iter().enumerate() {
        graph.add_node(ForceNode::new(i).with_size(node.width + 16.0, node.height + 12.0));
    }
    // Reverse preorder accumulates subtree weights before their parents.
    let mut weights = vec![1usize; flat_nodes.len()];
    for &(parent, child) in edges.iter().rev() {
        weights[parent] += weights[child];
    }
    let mut angles = vec![0.0; flat_nodes.len()];
    let mut spans = vec![std::f64::consts::TAU; flat_nodes.len()];
    for &(parent, child) in edges {
        graph.add_edge(parent, child);
        spans[child] = spans[parent] * weights[child] as f64 / (weights[parent] - 1) as f64;
        angles[child] = angles[parent];
        angles[parent] += spans[child];
        let angle = angles[child] + spans[child] / 2.0;
        let r = 180.0 * flat_nodes[child].depth as f64;
        graph.nodes[child].x = r * angle.cos();
        graph.nodes[child].y = r * angle.sin();
    }
    graph.nodes[0].fixed = true;
    force_layout(&mut graph, &ForceConfig::tree());
    for (node, position) in flat_nodes.iter_mut().zip(graph.nodes) {
        node.x = position.x;
        node.y = position.y;
    }
    separate_labels(flat_nodes);
}

// Preserve the force layout's horizontal positions and vertical ordering on
// each side of the root. Only push outward when the padded bounds collide.
fn separate_labels(nodes: &mut [FlatNode]) {
    let mut order: Vec<_> = (0..nodes.len()).collect();
    order.sort_by(|&a, &b| nodes[a].y.abs().total_cmp(&nodes[b].y.abs()));
    for (k, &i) in order.iter().enumerate() {
        let direction = nodes[i].y.signum();
        for &j in &order[..k] {
            if (nodes[i].x - nodes[j].x).abs() < (nodes[i].width + nodes[j].width) / 2.0 + 12.0 {
                let clearance = (nodes[i].height + nodes[j].height) / 2.0 + 12.0;
                let limit = direction * nodes[j].y + clearance;
                nodes[i].y = direction * (direction * nodes[i].y).max(limit);
            }
        }
    }
}

// Endpoints lie beneath the opaque node fills so the visible stroke meets
// the actual outline, including circles and rounded corners.
fn branch_curve(nodes: &[FlatNode], parent: usize, child: usize) -> Vec<PathSegment> {
    let p = &nodes[parent];
    let c = &nodes[child];
    let start = Point::new(p.x, p.y);
    let end = Point::new(c.x, c.y);
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let len = dx.hypot(dy);
    let original = (
        Point::new(p.x + dx / 2.0, p.y),
        Point::new(c.x - dx / 2.0, c.y),
    );
    let alternatives = [0.0, 0.15, -0.15, 0.3, -0.3, 0.5, -0.5]
        .into_iter()
        .map(|bend| {
            (
                Point::new(p.x + dx / 3.0 - bend * dy, p.y + dy / 3.0 + bend * dx),
                Point::new(c.x - dx / 3.0 - bend * dy, c.y - dy / 3.0 + bend * dx),
            )
        });
    // Prefer the original S curve. If obstructed, minimize the length hidden
    // by other labels, trying a straight line before increasingly wide arcs.
    let steps = (len / 5.0).ceil().clamp(8.0, 256.0) as usize;
    let mut best = (usize::MAX, start, end);
    for (a, b) in std::iter::once(original).chain(alternatives) {
        let mut hits = 0;
        // The curve lies inside its control points' bounding box.
        let left = p.x.min(c.x).min(a.x).min(b.x);
        let right = p.x.max(c.x).max(a.x).max(b.x);
        let top = p.y.min(c.y).min(a.y).min(b.y);
        let bottom = p.y.max(c.y).max(a.y).max(b.y);
        for (j, n) in nodes.iter().enumerate() {
            let hw = n.width / 2.0 + 4.0;
            let hh = n.height / 2.0 + 4.0;
            if j == parent
                || j == child
                || n.x + hw < left
                || n.x - hw > right
                || n.y + hh < top
                || n.y - hh > bottom
            {
                continue;
            }
            for i in 1..steps {
                let t = i as f64 / steps as f64;
                let u = 1.0 - t;
                let x = u * u * u * p.x + 3.0 * u * t * (u * a.x + t * b.x) + t * t * t * c.x;
                let y = u * u * u * p.y + 3.0 * u * t * (u * a.y + t * b.y) + t * t * t * c.y;
                if (x - n.x).abs() < hw && (y - n.y).abs() < hh {
                    hits += 1;
                }
            }
            if hits >= best.0 {
                break;
            }
        }
        if hits < best.0 {
            best = (hits, a, b);
        }
        if hits == 0 {
            break;
        }
    }
    vec![
        PathSegment::MoveTo(start),
        PathSegment::CubicTo {
            cp1: best.1,
            cp2: best.2,
            to: end,
        },
    ]
}

fn render_mindmap_edges(scene: &mut Scene, flat_nodes: &[FlatNode], edges: &[(usize, usize)]) {
    for &(parent_idx, child_idx) in edges {
        let c = &flat_nodes[child_idx];
        push_branch(
            scene,
            c.section,
            parent_idx == 0,
            branch_curve(flat_nodes, parent_idx, child_idx),
        );
    }
}

fn push_branch(scene: &mut Scene, section: usize, primary: bool, segments: Vec<PathSegment>) {
    let color = section_color(section);
    let alpha_color = Color::rgba(color.r, color.g, color.b, if primary { 215 } else { 160 });
    scene.push(Primitive::Path {
        segments,
        style: Style {
            stroke: Some(alpha_color),
            stroke_width: Some(if primary { 3.0 } else { 2.0 }),
            ..Default::default()
        },
        marker_start: None,
        marker_end: None,
    });
}

fn render_mindmap_nodes(scene: &mut Scene, flat_nodes: &[FlatNode], theme: &Theme) {
    for node in flat_nodes {
        let color = section_color(node.section);
        let is_root = node.depth == 0;
        let is_parent = node.has_children;

        let (fill, stroke, text_color, font_weight) = if is_root {
            (
                theme.node_stroke,
                theme.node_stroke,
                Color::WHITE,
                rusty_mermaid_core::FontWeight::Bold,
            )
        } else if is_parent {
            (
                color,
                color,
                Color::WHITE,
                rusty_mermaid_core::FontWeight::Bold,
            )
        } else {
            let t = 0.15 + (node.depth as f64).min(3.0) * 0.1;
            (
                tint_color(color, t),
                color,
                theme.node_text,
                rusty_mermaid_core::FontWeight::Normal,
            )
        };

        let bbox = BBox::new(node.x, node.y, node.width, node.height);
        render_shape(scene, &bbox, node.shape, fill, stroke);

        scene.push(Primitive::Text {
            position: Point::new(node.x, node.y),
            content: node.text.clone(),
            anchor: TextAnchor::Middle,
            style: TextStyle {
                font_size: if is_root {
                    theme.font_size_title
                } else {
                    theme.font_size_node
                },
                fill: Some(text_color),
                font_weight,
                ..Default::default()
            },
        });
    }
}

// ── Tree flattening ──

struct FlatNode {
    text: String,
    shape: MindmapShape,
    depth: usize,
    section: usize,
    has_children: bool,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

fn flatten(
    node: &MindmapNode,
    nodes: &mut Vec<FlatNode>,
    edges: &mut Vec<(usize, usize)>,
    parent_idx: Option<usize>,
    depth: usize,
    section: usize,
) {
    let idx = nodes.len();
    nodes.push(FlatNode {
        text: crate::common::layout::normalize_br_tags(&node.text).into_owned(),
        shape: node.shape,
        depth,
        section,
        has_children: !node.children.is_empty(),
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    });
    if let Some(pi) = parent_idx {
        edges.push((pi, idx));
    }
    for (ci, child) in node.children.iter().enumerate() {
        let child_section = if depth == 0 { ci } else { section };
        flatten(child, nodes, edges, Some(idx), depth + 1, child_section);
    }
}

fn section_color(section: usize) -> Color {
    SECTION_COLORS[section % SECTION_COLORS.len()]
}

// ── Shape rendering ──

fn render_shape(scene: &mut Scene, bbox: &BBox, shape: MindmapShape, fill: Color, stroke: Color) {
    let (x, y, w, h) = (bbox.x, bbox.y, bbox.width, bbox.height);
    let shape_style = Style {
        fill: Some(fill),
        stroke: Some(stroke),
        stroke_width: Some(1.5),
        ..Default::default()
    };

    match shape {
        MindmapShape::Default | MindmapShape::RoundedRect => {
            scene.push(Primitive::Rect {
                bbox: BBox::new(x, y, w, h),
                rx: h / 2.0,
                ry: h / 2.0,
                style: shape_style,
            });
        }
        MindmapShape::Rect => {
            scene.push(Primitive::Rect {
                bbox: BBox::new(x, y, w, h),
                rx: 3.0,
                ry: 3.0,
                style: shape_style,
            });
        }
        MindmapShape::Circle => {
            scene.push(Primitive::Circle {
                center: Point::new(x, y),
                radius: w.max(h) / 2.0,
                style: shape_style,
            });
        }
        MindmapShape::Hexagon => {
            let hw = w / 2.0;
            let hh = h / 2.0;
            let inset = hh * 0.6;
            scene.push(Primitive::Polygon {
                points: vec![
                    Point::new(x - hw + inset, y - hh),
                    Point::new(x + hw - inset, y - hh),
                    Point::new(x + hw, y),
                    Point::new(x + hw - inset, y + hh),
                    Point::new(x - hw + inset, y + hh),
                    Point::new(x - hw, y),
                ],
                style: shape_style,
            });
        }
        MindmapShape::Cloud => {
            scene.push(Primitive::Rect {
                bbox: BBox::new(x, y, w, h),
                rx: h,
                ry: h,
                style: shape_style,
            });
        }
        MindmapShape::Bang => {
            let r_outer = w.max(h) / 2.0;
            let r_inner = r_outer * 0.65;
            let spikes = 8;
            let mut pts = Vec::with_capacity(spikes * 2);
            for i in 0..(spikes * 2) {
                let angle = std::f64::consts::TAU * i as f64 / (spikes * 2) as f64
                    - std::f64::consts::FRAC_PI_2;
                let r = if i % 2 == 0 { r_outer } else { r_inner };
                pts.push(Point::new(x + r * angle.cos(), y + r * angle.sin()));
            }
            scene.push(Primitive::Polygon {
                points: pts,
                style: shape_style,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(input: &str) -> Scene {
        let d = parser::parse(input).unwrap();
        to_scene(&d, &Theme::default())
    }

    #[test]
    fn scene_has_primitives() {
        let scene = render("mindmap\n    Root\n        Child 1\n        Child 2");
        assert!(scene.len() >= 5, "3 nodes + 2 edges");
    }

    #[test]
    fn root_is_bold() {
        let scene = render("mindmap\n    Root\n        Child");
        let has_bold = scene.elements().iter().any(|e| {
            if let Primitive::Text { style, content, .. } = &e.primitive {
                content == "Root" && style.font_weight == rusty_mermaid_core::FontWeight::Bold
            } else {
                false
            }
        });
        assert!(has_bold, "root should be bold");
    }

    #[test]
    fn parent_nodes_are_bold() {
        let scene = render("mindmap\n    Root\n        Parent\n            Leaf");
        let parent_bold = scene.elements().iter().any(|e| {
            if let Primitive::Text { style, content, .. } = &e.primitive {
                content == "Parent" && style.font_weight == rusty_mermaid_core::FontWeight::Bold
            } else {
                false
            }
        });
        let leaf_normal = scene.elements().iter().any(|e| {
            if let Primitive::Text { style, content, .. } = &e.primitive {
                content == "Leaf" && style.font_weight == rusty_mermaid_core::FontWeight::Normal
            } else {
                false
            }
        });
        assert!(parent_bold, "parent nodes should be bold");
        assert!(leaf_normal, "leaf nodes should be normal weight");
    }

    #[test]
    fn shapes_render() {
        let scene =
            render("mindmap\n    Root\n        [Rect]\n        ((Circle))\n        {{Hex}}");
        assert!(scene.len() >= 8);
    }

    #[test]
    fn edges_are_curves() {
        let scene = render("mindmap\n    Root\n        A\n        B");
        let curves = scene
            .elements()
            .iter()
            .filter(|e| {
                if let Primitive::Path { segments, .. } = &e.primitive {
                    segments
                        .iter()
                        .any(|s| matches!(s, PathSegment::CubicTo { .. }))
                } else {
                    false
                }
            })
            .count();
        assert_eq!(curves, 2, "2 curved edges from root to children");
    }

    #[test]
    fn all_nodes_have_finite_positions() {
        let scene = render(
            "mindmap\n    Root\n        A\n            A1\n            A2\n        B\n            B1\n        C",
        );
        for elem in scene.elements() {
            match &elem.primitive {
                Primitive::Text { position, .. } => {
                    assert!(position.x.is_finite() && position.y.is_finite());
                }
                Primitive::Rect { bbox, .. } => {
                    assert!(bbox.x.is_finite() && bbox.y.is_finite());
                }
                _ => {}
            }
        }
    }

    #[test]
    fn wide_tree_renders() {
        let scene = render(
            "mindmap\n    Center\n        A\n        B\n        C\n        D\n        E\n        F",
        );
        assert!(scene.len() >= 14, "7 nodes + 6 edges + text");
    }
}
