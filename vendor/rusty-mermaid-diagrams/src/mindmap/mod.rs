pub mod ir;
pub mod parser;

use rusty_mermaid_core::{
    BBox, Color, PathSegment, Point, Primitive, Scene, SimpleTextMeasure, Style, TextAnchor,
    TextStyle, Theme,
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

    layout_nodes(&mut flat_nodes, &edges, theme);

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

    render_mindmap_edges(&mut scene, &flat_nodes, &edges);
    render_mindmap_nodes(&mut scene, &flat_nodes, theme);

    scene
}

fn layout_nodes(flat_nodes: &mut [FlatNode], edges: &[(usize, usize)], theme: &Theme) {
    const ROW_GAP: f64 = 10.0;
    const SECTION_GAP: f64 = 26.0;
    let mut children = vec![Vec::new(); flat_nodes.len()];
    for &(parent, child) in edges {
        children[parent].push(child);
    }

    // Flattening is preorder, so each child's occupied height is known first.
    let mut heights = vec![0.0; flat_nodes.len()];
    for (i, node) in flat_nodes.iter_mut().enumerate().rev() {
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
        heights[i] = node
            .height
            .max(stack_height(&children[i], &heights, ROW_GAP));
    }

    // Keep consecutive sections together and split near half the total height.
    let sections = &children[0];
    let half = (stack_height(sections, &heights, SECTION_GAP) + SECTION_GAP) / 2.0;
    let mut used = 0.0;
    let mut split = 0;
    for &section in sections {
        let next = used + heights[section] + SECTION_GAP;
        if (next - half).abs() > (used - half).abs() {
            break;
        }
        used = next;
        split += 1;
    }
    let (right, left) = sections.split_at(split);
    let mut queue = std::collections::VecDeque::from([(0, right, 1.0), (0, left, -1.0)]);
    while let Some((parent, group, direction)) = queue.pop_front() {
        let (gap, distance) = if parent == 0 {
            (SECTION_GAP, 88.0)
        } else {
            (ROW_GAP, 60.0)
        };
        let p = &flat_nodes[parent];
        let start = p.x + direction * (p.width / 2.0 + distance);
        let mut top = p.y - stack_height(group, &heights, gap) / 2.0;
        for &child in group {
            let node = &mut flat_nodes[child];
            node.x = start + direction * node.width / 2.0;
            node.y = top + heights[child] / 2.0;
            top += heights[child] + gap;
            queue.push_back((child, &children[child], direction));
        }
    }
}

fn stack_height(group: &[usize], heights: &[f64], gap: f64) -> f64 {
    group.iter().map(|&i| heights[i]).sum::<f64>() + gap * group.len().saturating_sub(1) as f64
}

fn render_mindmap_edges(scene: &mut Scene, flat_nodes: &[FlatNode], edges: &[(usize, usize)]) {
    for &(parent_idx, child_idx) in edges {
        let p = &flat_nodes[parent_idx];
        let c = &flat_nodes[child_idx];
        let color = section_color(c.section);
        let alpha_color = Color::rgba(color.r, color.g, color.b, 150);

        let direction = (c.x - p.x).signum();
        let start = p.x + direction * p.width / 2.0;
        let end = c.x - direction * c.width / 2.0;
        let mid_x = (start + end) / 2.0;
        scene.push(Primitive::Path {
            segments: vec![
                PathSegment::MoveTo(Point::new(start, p.y)),
                PathSegment::CubicTo {
                    cp1: Point::new(mid_x, p.y),
                    cp2: Point::new(mid_x, c.y),
                    to: Point::new(end, c.y),
                },
            ],
            style: Style {
                stroke: Some(alpha_color),
                stroke_width: Some(2.0),
                ..Default::default()
            },
            marker_start: None,
            marker_end: None,
        });
    }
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
