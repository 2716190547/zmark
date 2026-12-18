mod bounds;
mod sanitize;
mod svg;
mod theme;

pub use rusty_mermaid::Color as DiagramColor;
pub use sanitize::sanitize_mermaid;
pub use svg::{
    apply_texture_budget, apply_texture_pixel_budget, calculate_hidpi_dimensions,
    crop_svg_to_region, extract_svg_dimensions, scale_factor_to_bucket, GPUI_SVG_DECODER_SCALE,
};
pub use theme::{DiagramPalette, DiagramStyle};

use bounds::scene_content_bounds;
use svg::apply_svg_bounds;
use theme::{apply_init_theme, diagram_theme, parse_init_directive};

pub fn render_to_svg(code: &str) -> Result<String, String> {
    render_to_svg_themed(code, false)
}

/// Font stack for text that contains Chinese. The renderer picks one font per text run and
/// falls back to whichever installed font has a missing glyph first, which on macOS is
/// Arial Unicode MS (Japanese/Traditional forms). Naming a Simplified Chinese font first
/// makes it the run's font, so those glyphs come out right.
const CJK_FONT_FAMILY: &str = "'PingFang SC', 'Hiragino Sans GB', 'Heiti SC', 'Microsoft YaHei', 'Noto Sans CJK SC', 'Noto Sans SC', 'WenQuanYi Micro Hei', 'Intel One Mono', 'SF Mono', 'Menlo', monospace";

fn contains_cjk(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c as u32,
            0x2E80..=0x2FDF | 0x3000..=0x303F | 0x31C0..=0x31EF | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF
            | 0x20000..=0x2FA1F)
    })
}

/// Replaces `<br>` variants with newlines. The SVG backend does this byte by byte, which
/// turns every non-ASCII character in the same text into mojibake.
pub(super) fn replace_br_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let is_br =
            tail.len() >= 3 && tail.is_char_boundary(3) && tail[..3].eq_ignore_ascii_case("<br");
        let close = is_br.then(|| tail.find('>')).flatten();
        match close {
            Some(end)
                if tail[3..end]
                    .trim()
                    .trim_start_matches('/')
                    .trim()
                    .is_empty() =>
            {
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
    out
}

const CJK_FALLBACK_STACK: &str =
    "'PingFang SC', 'Hiragino Sans GB', 'Noto Sans CJK SC', 'Noto Sans SC'";

fn merge_cjk_font_family(custom: &str) -> String {
    let mut parts: Vec<&str> = custom
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let generic_idx = parts.iter().position(|part| {
        let lower = part.to_ascii_lowercase();
        matches!(
            lower.as_str(),
            "sans-serif" | "serif" | "monospace" | "system-ui"
        )
    });
    match generic_idx {
        Some(idx) => {
            parts.insert(idx, CJK_FALLBACK_STACK);
            parts.join(", ")
        }
        None if parts.is_empty() => CJK_FONT_FAMILY.to_string(),
        None => format!("{}, {}", parts.join(", "), CJK_FALLBACK_STACK),
    }
}

/// Rebuilds a scene with `<br>` resolved and a Chinese-capable font on text that needs one.
fn fix_scene_text(
    scene: &rusty_mermaid::Scene,
    custom_font_family: Option<&str>,
) -> rusty_mermaid::Scene {
    let mut fixed = rusty_mermaid::Scene::new(scene.width, scene.height);
    for element in scene.elements() {
        let mut primitive = element.primitive.clone();
        if let rusty_mermaid::Primitive::Text { content, style, .. } = &mut primitive {
            if content.contains('<') {
                *content = replace_br_tags(content);
            }
            if contains_cjk(content) {
                style.font_family = match custom_font_family {
                    Some(custom) => merge_cjk_font_family(custom),
                    None => CJK_FONT_FAMILY.to_string(),
                };
            } else if let Some(custom) = custom_font_family {
                style.font_family = custom.to_string();
            }
        }
        match &element.id {
            Some(id) => fixed.push_identified(primitive, id.clone()),
            None => fixed.push(primitive),
        }
    }
    fixed
}

/// Renders a Mermaid diagram source to SVG tailored for light or dark backgrounds in 100% pure Rust.
pub fn render_to_svg_themed(code: &str, is_dark: bool) -> Result<String, String> {
    let (bg, text) = if is_dark {
        (
            DiagramColor::rgb(0x28, 0x26, 0x23),
            DiagramColor::rgb(0xf3, 0xf1, 0xed),
        )
    } else {
        (
            DiagramColor::rgb(0xee, 0xea, 0xdd),
            DiagramColor::rgb(0x2c, 0x2c, 0x2c),
        )
    };
    render_with_theme(code, diagram_theme(is_dark), Some((bg, text)))
}

fn render_with_theme(
    code: &str,
    mut theme: rusty_mermaid::Theme,
    caption: Option<(DiagramColor, DiagramColor)>,
) -> Result<String, String> {
    let init = parse_init_directive(code);
    let sanitized = sanitize_mermaid(code);
    let kind = rusty_mermaid::detect(&sanitized);
    use rusty_mermaid::DiagramKind::{Flowchart, State};
    if let Some((background, text)) = caption {
        if matches!(kind, Some(Flowchart | State)) {
            theme.edge_label_bg = DiagramColor {
                a: 255,
                ..background
            };
            theme.edge_label_text = text;
        }
    }
    let custom_font_family = init
        .as_ref()
        .and_then(|cfg| apply_init_theme(&mut theme, cfg, kind));

    let render_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        rusty_mermaid::render(&sanitized, &theme).map(|scene| {
            let scene = fix_scene_text(&scene, custom_font_family.as_deref());
            let bounds = scene_content_bounds(&scene, &theme);
            let svg =
                rusty_mermaid::svg::SvgRenderer::with_theme(&theme).render_themed(&scene, &theme);
            (svg, bounds)
        })
    }));

    let (raw_svg, bounds) = match render_result {
        Ok(Ok(res)) => res,
        Ok(Err(e)) => return Err(format!("Mermaid render error: {:?}", e)),
        Err(_) => {
            return Err(
                "Mermaid render error: diagram parsing panicked or is unsupported".to_string(),
            );
        }
    };

    let normalized = match bounds {
        Some(b) => apply_svg_bounds(&raw_svg, b, theme.padding.max(20.0)),
        None => raw_svg,
    };
    Ok(apply_texture_budget(&normalized, 1000.0))
}

#[cfg(test)]
mod tests {
    use super::bounds::Bounds;
    use super::sanitize::strip_statement_terminator;
    use super::svg::{find_root_svg_tag, get_tag_attr};
    use super::theme::mermaid_theme;
    use super::*;

    #[test]
    fn mindmap_wraps_only_when_two_lines_save_enough_width() {
        use rusty_mermaid::Primitive;
        let code = "mindmap
  root((\"DSYYZS<br/>36 张核心表\"))
    ModelProviderSetting 文本/图/视频配置
      ModelProviderSetting 文本/图/视频配置
      AgentRun / Event 技术执行与轨迹
      PlatformProductMapping 多平台映射
      CompetitorMonitorSnapshot 复查快照
      Product 商品聚合根
      LongUnbrokenIdentifierThatStaysOnOneLine
      手动<br/>ModelProviderSetting 文本/图/视频配置";
        let scene = rusty_mermaid::render(&sanitize_mermaid(code), &diagram_theme(false)).unwrap();
        let labels: Vec<_> = scene
            .elements()
            .iter()
            .filter_map(|element| match &element.primitive {
                Primitive::Text { content, .. } => Some(content.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            labels,
            [
                "DSYYZS\n36 张核心表",
                "ModelProviderSetting 文本/图/视频配置",
                "ModelProviderSetting\n文本/图/视频配置",
                "AgentRun / Event\n技术执行与轨迹",
                "PlatformProductMapping\n多平台映射",
                "CompetitorMonitorSnapshot 复查快照",
                "Product 商品聚合根",
                "LongUnbrokenIdentifierThatStaysOnOneLine",
                "手动\nModelProviderSetting 文本/图/视频配置",
            ]
        );
    }

    #[test]
    fn dense_mindmap_keeps_labels_separate_and_preserves_the_root_title() {
        use rusty_mermaid::Primitive;
        let mut code = String::from("mindmap\n  root((\"DSYYZS<br/>36 张核心表\"))\n");
        for (section, count) in [3, 7, 4, 5, 6, 10, 1].into_iter().enumerate() {
            code.push_str(&format!("    板块 {section}（{count}张）\n"));
            for leaf in 0..count {
                code.push_str(&format!(
                    "      CompetitorMonitorSnapshot 复查快照 {leaf}\n"
                ));
            }
        }
        let scene = rusty_mermaid::render(&sanitize_mermaid(&code), &diagram_theme(false)).unwrap();
        let mut boxes = Vec::new();
        let mut title = false;
        for element in scene.elements() {
            match &element.primitive {
                Primitive::Circle { center, radius, .. } => {
                    boxes.push((center.x, center.y, 2.0 * radius, 2.0 * radius));
                }
                Primitive::Rect { bbox, .. } => {
                    boxes.push((bbox.x, bbox.y, bbox.width, bbox.height))
                }
                Primitive::Text { content, .. } => title |= content == "DSYYZS\n36 张核心表",
                _ => {}
            }
        }
        assert!(title);
        assert_eq!(boxes.len(), 44);
        // Each leaf stays outward of its heading and inside its angular sector.
        let relative = |i: usize| ((boxes[i].0 - boxes[0].0) / 2.25, boxes[i].1 - boxes[0].1);
        let mut head = 1;
        for count in [3, 7, 4, 5, 6, 10, 1] {
            let (x, y) = relative(head);
            let half_span = std::f64::consts::PI * (count + 2) as f64 / 50.0;
            for leaf in head + 1..=head + count {
                let (cx, cy) = relative(leaf);
                let dot = x * cx + y * cy;
                assert!(dot > x * x + y * y);
                assert!((x * cy - y * cx).atan2(dot).abs() < half_span);
            }
            head += count + 1;
        }
        for (i, &(x, y, w, h)) in boxes.iter().enumerate() {
            for &(cx, cy, cw, ch) in &boxes[..i] {
                assert!((x - cx).abs() > (w + cw) / 2.0 || (y - cy).abs() > (h + ch) / 2.0);
            }
        }
    }

    #[test]
    fn statement_terminators_are_stripped_but_entities_stay() {
        assert_eq!(
            strip_statement_terminator("    classDef a fill:#fff,color:#000;"),
            "    classDef a fill:#fff,color:#000"
        );
        assert_eq!(strip_statement_terminator("A --> B; ;  "), "A --> B");
        assert_eq!(
            strip_statement_terminator("A[\"x &amp;\"]"),
            "A[\"x &amp;\"]"
        );
        assert_eq!(strip_statement_terminator("A[x &amp;];"), "A[x &amp;]");
        assert_eq!(strip_statement_terminator("A[x &amp;"), "A[x &amp;");
        assert_eq!(strip_statement_terminator("A --> B"), "A --> B");
    }

    #[test]
    fn trailing_semicolons_render_instead_of_failing_to_parse() {
        let code = "graph TB\n    classDef a fill:#E1F5FE,stroke:#0288D1,font-weight:bold;\n    A[\"x\"]:::a --> B;\n    style B fill:#fff;\n";
        render_to_svg(code).expect("semicolon-terminated statements should render");
    }

    #[test]
    fn test_render_mermaid_to_svg() {
        let code = r#"
graph TD
    Start(Start Process) --> Decision{Is Authorized?}
    Decision -->|Yes| DB[(Primary DB)]
    Decision -->|No| Reject[Reject Request]
"#;
        let svg = render_to_svg(code).expect("should render svg");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));

        let dark_svg = render_to_svg_themed(code, true).expect("should render dark svg");
        assert!(dark_svg.contains("<svg"));
    }

    #[test]
    fn flowchart_edge_labels_cover_all_routes_in_both_themes() {
        use rusty_mermaid::Primitive;
        let code = "flowchart LR\nA -->|first| B\nB -->|second| C";
        for dark in [false, true] {
            let scene = rusty_mermaid::render(code, &diagram_theme(dark)).unwrap();
            let elements = scene.elements();
            let last_route = elements
                .iter()
                .rposition(|e| matches!(e.primitive, Primitive::Path { .. }))
                .unwrap();
            for label in ["first", "second"] {
                let text = elements.iter().position(|e| matches!(&e.primitive, Primitive::Text { content, .. } if content == label)).unwrap();
                assert!(text > last_route + 1);
                assert!(
                    matches!(&elements[text - 1].primitive, Primitive::Rect { style, .. } if style.fill.is_some_and(|color| color.a == 255))
                );
            }
        }
    }

    #[test]
    fn default_mermaid_nodes_and_captions_use_opaque_renderer_colors() {
        for dark in [false, true] {
            let theme = if dark {
                rusty_mermaid::Theme::dark()
            } else {
                rusty_mermaid::Theme::light()
            };
            for code in [
                "flowchart LR\nA -->|提交问题| B",
                "stateDiagram-v2\nA --> B: 提交问题",
            ] {
                let svg = (DiagramStyle::Mermaid { dark }).render_svg(code).unwrap();
                let background = format!(
                    "fill=\"{}\"",
                    DiagramColor {
                        a: 255,
                        ..theme.edge_label_bg
                    }
                );
                let node = format!(
                    "fill=\"{}\"",
                    DiagramColor {
                        a: 255,
                        ..theme.node_fill
                    }
                );
                assert!(svg.contains(&node));
                let text = format!("fill=\"{}\"", theme.edge_label_text);
                let lines: Vec<_> = svg.lines().collect();
                assert!(lines.windows(2).any(|pair| pair[0].contains("<rect ")
                    && pair[0].contains(&background)
                    && pair[1].contains(">提交问题</text>")
                    && pair[1].contains(&text)));
            }
        }
    }

    #[test]
    fn inline_caption_palette_is_scoped_to_flow_and_state() {
        let palette = DiagramPalette {
            dark: false,
            edge: DiagramColor::rgb(60, 90, 60),
            outline: DiagramColor::rgb(60, 70, 60),
            node: DiagramColor::rgb(225, 225, 225),
            text: DiagramColor::BLACK,
            group: DiagramColor::rgb(80, 80, 80),
            label_bg: DiagramColor::rgb(0xaa, 0xbb, 0xcc),
            label_text: DiagramColor::rgb(0x12, 0x34, 0x56),
        };
        for code in [
            "flowchart TD\nA -->|next| B",
            "stateDiagram-v2\nA --> B: next",
        ] {
            let svg = palette.render_svg(code).unwrap();
            let background = svg
                .lines()
                .find(|line| line.contains("fill=\"#aabbcc\""))
                .unwrap();
            assert!(!background.contains("stroke="));
            assert!(svg
                .lines()
                .any(|line| line.contains("fill=\"#123456\"") && line.contains(">next</text>")));
        }
        let sequence = "sequenceDiagram\nA->>B: next";
        assert!(!palette.render_svg(sequence).unwrap().contains("#aabbcc"));
    }

    #[test]
    fn state_transition_labels_fit_between_reciprocal_routes() {
        let code = "stateDiagram-v2
            [*] --> Idle
            Idle --> Active: start_session
            Active --> Active: renew session
            Active --> Task: begin current business process
            Task --> Paused: switch to the knowledge track
            Paused --> Task: resume_task 恢复
            Task --> Active: finish current process";
        assert_edge_labels_separate(code, 6);
    }

    #[test]
    fn flowchart_parallel_branches_keep_both_conditions_readable() {
        assert_edge_labels_separate("flowchart TD\nA -->|是| B\nA -->|需要另外确认的条件| B", 2);
    }

    fn assert_edge_labels_separate(code: &str, expected: usize) {
        use rusty_mermaid::Primitive;
        let theme = diagram_theme(false);
        let scene = rusty_mermaid::render(code, &theme).unwrap();
        let labels: Vec<_> = scene
            .elements()
            .windows(2)
            .filter_map(|pair| match (&pair[0].primitive, &pair[1].primitive) {
                (Primitive::Rect { bbox, .. }, Primitive::Text { style, .. })
                    if style.font_size == theme.font_size_edge_label =>
                {
                    Some(bbox)
                }
                _ => None,
            })
            .collect();
        assert_eq!(labels.len(), expected);
        for (i, a) in labels.iter().enumerate() {
            for b in &labels[..i] {
                assert!(
                    a.right() <= b.left()
                        || b.right() <= a.left()
                        || a.bottom() <= b.top()
                        || b.bottom() <= a.top(),
                    "{a:?} overlaps {b:?}"
                );
            }
        }
    }

    #[test]
    fn flowchart_wraps_long_labels_before_layout() {
        let chinese = "图".repeat(18);
        let source = format!(
            r#"flowchart TD
    A["An architecture diagram with automatic line wrapping"] --> B["{chinese}节点<br/>完成"]
"#,
        );
        let manual = format!(
            r#"flowchart TD
    A["An architecture diagram with<br/>automatic line wrapping"] --> B["{chinese}<br/>节点<br/>完成"]
"#,
        );

        let svg = render_to_svg(&source).expect("automatic wrapping should render");
        assert_eq!(
            svg,
            render_to_svg(&manual).expect("manual breaks should render")
        );
        assert_eq!(svg.matches("dy=\"16.8\"").count(), 3);
    }

    #[test]
    fn test_render_complex_flowchart_with_subgraphs() {
        let code = r#"
flowchart TD
    subgraph S1["1. 前端交互层"]
        A[Vue 3 问答页] --> B[SSE 流接收器] --> C[状态灯与表格]
    end

    subgraph S2["2. 后端服务层"]
        D[FastAPI 路由] --> E[QueryService] --> F[LangGraph 状态机]
    end

    subgraph S3["3. 存储与模型底座"]
        G[(MySQL (dw + meta))]
        H[(Qdrant + ES 索引)]
        I[DeepSeek + BGE 模型]
    end

    F <-->|SSE 实时流| S1
    F <-->|检索 / 推理 / 查数| S3
"#;
        let svg = render_to_svg(code).expect("should render svg");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));
        assert!(svg.contains("1. 前端交互层"));
        assert!(svg.contains("MySQL (dw + meta)"));
        assert!(!svg.contains("&quot;1. 前端交互层&quot;"));

        let dark_svg = render_to_svg_themed(code, true).expect("should render dark svg");
        assert!(dark_svg.contains("<svg"));
        assert!(dark_svg.contains("#1e1e2e"));
    }

    #[test]
    fn test_normalize_svg_bounds_eliminates_empty_void() {
        let code = r#"
flowchart LR
    subgraph FE["1. 前端交互层"]
        direction TB
        UI["Vue 3 问答页"] --> SSE["SSE 流接收器"] --> Table["状态灯与表格"]
    end

    subgraph BE["2. 后端服务层"]
        direction TB
        API["FastAPI 路由"] --> Svc["QueryService"] --> Graph["LangGraph 状态机"]
    end

    subgraph Infra["3. 存储与模型底座"]
        direction TB
        MySQL[("MySQL (dw + meta)")]
        Vec[("Qdrant + ES 索引")]
        AI["DeepSeek + BGE 模型"]
    end

    FE <== "SSE 实时流" ==> BE
    BE <== "检索 / 推理 / 查数" ==> Infra
"#;
        let svg = render_to_svg(code).expect("should render svg");
        // Verify that the normalized SVG does NOT retain the bloated 1300+ px height
        assert!(svg.contains("<svg"));
        // Extract height attribute
        let (_, height) = extract_svg_dimensions(&svg);
        assert!(
            height < 400.0,
            "SVG height should be compact (<400px), but was {}",
            height
        );
    }

    #[test]
    fn crop_svg_to_region_maps_natural_units_onto_viewbox() {
        let raw = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2000.00 1000.00" width="1000.00" height="500.00"><g></g></svg>"#;
        let cropped = crop_svg_to_region(raw, (1000.0, 500.0), (100.0, 50.0, 200.0, 100.0));
        assert!(cropped.contains(r#"viewBox="100 50 200 100""#), "{cropped}");
        assert_eq!(extract_svg_dimensions(&cropped), (200.0, 100.0));
        assert!(cropped.contains(r#"viewBox="0 0 2000.00 1000.00""#));
        assert!(cropped.ends_with("<g></g></svg></svg>"));
        assert_eq!(
            crop_svg_to_region(raw, (1000.0, 500.0), (0.0, 0.0, 0.0, 10.0)),
            raw
        );
    }

    #[test]
    fn flowchart_quoted_edge_and_cylinder_labels_drop_their_quotes() {
        let code =
            "flowchart TB\n    A -->|\"REST API\"| B\n    C[(\"MySQL<br/>3306\")]\n    B --> C\n";
        let svg = render_to_svg(code).expect("should render");
        assert!(
            !svg.contains("&quot;"),
            "quotes are syntax, not label text: {svg}"
        );
        assert!(svg.contains("REST API"));
        assert!(svg.contains("MySQL"));
    }

    #[test]
    fn large_flowchart_groups_fit_their_children() {
        let mut code = String::from("flowchart TB\n    subgraph G[\"Solo\"]\n        S[one]\n    end\n    subgraph H[\"Wide\"]\n");
        for i in 0..12 {
            code.push_str(&format!("        N{i}[node {i}]\n"));
        }
        code.push_str("    end\n    S --> N0\n");
        let svg = render_to_svg(&code).expect("should render");
        let rects: Vec<f64> = svg
            .match_indices("rx=\"5\"")
            .filter_map(|(i, _)| {
                let head = &svg[..i];
                let w = head.rfind("width=\"")? + 7;
                head[w..].split('"').next()?.parse().ok()
            })
            .collect();
        let narrow = rects.iter().cloned().fold(f64::MAX, f64::min);
        assert!(
            narrow < 300.0,
            "a one-node group must not span the whole diagram: {rects:?}"
        );
    }

    #[test]
    fn edge_label_line_breaks_keep_chinese_intact() {
        let code = "flowchart LR\n    A -->|写接口返回统计信息<br/>回写 chunk_count| B\n";
        let svg = render_to_svg(code).expect("should render");
        assert!(svg.contains("写接口返回统计信息"), "{svg}");
        assert!(svg.contains("回写 chunk_count"));
        assert!(!svg.contains("&lt;br"));
        assert!(
            svg.contains("PingFang SC"),
            "text with Chinese names a Simplified Chinese font first"
        );
    }

    #[test]
    fn plain_latin_text_keeps_the_monospace_stack() {
        let svg = render_to_svg("flowchart LR\n    A[Alpha] --> B[Beta]\n").expect("should render");
        assert!(!svg.contains("PingFang SC"));
    }

    #[test]
    fn br_replacement_leaves_other_angle_brackets_alone() {
        assert_eq!(replace_br_tags("a<br/>b<BR>c<br />d"), "a\nb\nc\nd");
        assert_eq!(
            replace_br_tags("1 < 2 <b>x</b> <brand>"),
            "1 < 2 <b>x</b> <brand>"
        );
    }

    #[test]
    fn test_apply_texture_budget_clamps_dimensions() {
        // Test 1: Wide diagram (width > max_dimension)
        let raw_wide = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 3602.72 1539.60" width="3602.72" height="1539.60"><g></g></svg>"#;
        let budgeted_wide = apply_texture_budget(raw_wide, 1000.0);
        let (w, h) = extract_svg_dimensions(&budgeted_wide);
        assert!((w - 1000.0).abs() < 0.1);
        assert!((h - 427.34).abs() < 0.5);
        // viewBox must be unchanged to maintain vector resolution
        assert!(budgeted_wide.contains(r#"viewBox="0 0 3602.72 1539.60""#));

        // Test 2: Tall diagram (height > max_dimension)
        let raw_tall = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600.00 2400.00" width="600.00" height="2400.00"><g></g></svg>"#;
        let budgeted_tall = apply_texture_budget(raw_tall, 1000.0);
        let (w_tall, h_tall) = extract_svg_dimensions(&budgeted_tall);
        assert!((w_tall - 250.0).abs() < 0.1);
        assert!((h_tall - 1000.0).abs() < 0.1);
        assert!(budgeted_tall.contains(r#"viewBox="0 0 600.00 2400.00""#));

        // Test 3: Diagram within budget (both <= max_dimension)
        let raw_small = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400.00 300.00" width="400.00" height="300.00"><g></g></svg>"#;
        let budgeted_small = apply_texture_budget(raw_small, 1000.0);
        let (w_small, h_small) = extract_svg_dimensions(&budgeted_small);
        assert_eq!(w_small, 400.0);
        assert_eq!(h_small, 300.0);
        assert!(budgeted_small.contains(r#"viewBox="0 0 400.00 300.00""#));

        // Test 4: stroke-width before width must not be matched or rewritten
        let raw_stroke = r#"<svg stroke-width="2" viewBox="0 0 3602.72 1539.60" width="3602.72" height="1539.60"><g></g></svg>"#;
        let budgeted_stroke = apply_texture_budget(raw_stroke, 1000.0);
        assert!(budgeted_stroke.contains(r#"stroke-width="2""#));
        let (w_stroke, _) = extract_svg_dimensions(&budgeted_stroke);
        assert!((w_stroke - 1000.0).abs() < 0.1);
    }

    #[test]
    fn test_non_ascii_state_diagram_renders_and_malformed_input_errors() {
        // rusty_mermaid 0.2.0 panicked on this (byte slicing inside a CJK char);
        // the vendored parser advances by chars, so it must render now.
        let state_diagram = r#"
stateDiagram-v2
    [*] --> 状态1
    状态1 --> [*]
"#;
        let svg = render_to_svg_themed(state_diagram, false).expect("CJK state ids render");
        assert!(svg.contains("<svg"));

        // Malformed diagram syntax returns error without panicking
        let invalid = "not_a_valid_mermaid_diagram\n123 -> 456";
        let res_invalid = render_to_svg(invalid);
        assert!(res_invalid.is_err());
    }

    #[test]
    fn test_scale_factor_to_bucket() {
        assert_eq!(scale_factor_to_bucket(1.0), 2);
        assert_eq!(scale_factor_to_bucket(1.25), 3);
        assert_eq!(scale_factor_to_bucket(1.5), 3);
        assert_eq!(scale_factor_to_bucket(2.0), 4);
        assert_eq!(scale_factor_to_bucket(2.5), 5);
        assert_eq!(scale_factor_to_bucket(3.0), 6);
        // Out of bounds / invalid fallback
        assert_eq!(scale_factor_to_bucket(0.0), 2);
        assert_eq!(scale_factor_to_bucket(-1.5), 2);
        assert_eq!(scale_factor_to_bucket(f32::NAN), 2);
        assert_eq!(scale_factor_to_bucket(f32::INFINITY), 2);
        assert_eq!(scale_factor_to_bucket(4.0), 6);
    }

    #[test]
    fn test_calculate_hidpi_dimensions_multi_scale_and_budget_guards() {
        let scales = [1.0f32, 1.25f32, 1.5f32, 2.0f32, 3.0f32];
        for &sf in &scales {
            let (tw, th) = calculate_hidpi_dimensions(1000.0, 600.0, sf);
            let pw = tw * GPUI_SVG_DECODER_SCALE;
            let ph = th * GPUI_SVG_DECODER_SCALE;
            assert!(
                pw * ph <= 16_000_000.0 + 1e-4,
                "pixel budget exceeded at {}x",
                sf
            );
            assert!(pw.max(ph) <= 4000.0 + 1e-4, "max side exceeded at {}x", sf);
            assert!(tw >= 1.0 && th >= 1.0);
        }
    }

    #[test]
    fn small_lightbox_targets_follow_dpi_without_filling_the_budget() {
        assert_eq!(
            calculate_hidpi_dimensions(500.0, 500.0, 1.0),
            (250.0, 250.0)
        );
        assert_eq!(
            calculate_hidpi_dimensions(500.0, 500.0, 2.0),
            (500.0, 500.0)
        );
        assert_eq!(
            calculate_hidpi_dimensions(500.0, 500.0, 3.0),
            (750.0, 750.0)
        );
    }

    #[test]
    fn test_calculate_hidpi_dimensions_invalid_and_edge_inputs() {
        // Negative / zero / NaN dimensions fallback safely to (1000.0, 600.0)
        let (tw, th) = calculate_hidpi_dimensions(-100.0, 500.0, 2.0);
        assert!(tw > 0.0 && th > 0.0);
        let (tw0, th0) = calculate_hidpi_dimensions(0.0, 500.0, 2.0);
        assert_eq!((tw, th), (tw0, th0));
        let (twnan, thnan) = calculate_hidpi_dimensions(f64::NAN, 500.0, 2.0);
        assert_eq!((tw, th), (twnan, thnan));
        let (twinf, thinf) = calculate_hidpi_dimensions(f64::INFINITY, 500.0, 2.0);
        assert_eq!((tw, th), (twinf, thinf));

        // Negative / zero / NaN scale_factor safely fallback to 1.0
        let (tw_sf_neg, th_sf_neg) = calculate_hidpi_dimensions(800.0, 600.0, -1.0);
        let (tw_sf_1, th_sf_1) = calculate_hidpi_dimensions(800.0, 600.0, 1.0);
        assert_eq!((tw_sf_neg, th_sf_neg), (tw_sf_1, th_sf_1));

        let (tw_sf_nan, _) = calculate_hidpi_dimensions(800.0, 600.0, f32::NAN);
        assert_eq!(tw_sf_nan, tw_sf_1);
    }

    #[test]
    fn test_calculate_hidpi_dimensions_huge_diagrams() {
        // 10000x8000 diagram at scale 2.0
        let (tw, th) = calculate_hidpi_dimensions(10000.0, 8000.0, 2.0);
        let pw = tw * GPUI_SVG_DECODER_SCALE;
        let ph = th * GPUI_SVG_DECODER_SCALE;
        assert!(pw * ph <= 16_000_000.0 + 1e-4);
        assert!(pw.max(ph) <= 4000.0 + 1e-4);

        // Ultra wide diagram (30000x1000)
        let (uw_w, uw_h) = calculate_hidpi_dimensions(30000.0, 1000.0, 2.0);
        let upw = uw_w * GPUI_SVG_DECODER_SCALE;
        let uph = uw_h * GPUI_SVG_DECODER_SCALE;
        assert!(upw * uph <= 16_000_000.0 + 1e-4);
        assert!(upw <= 4000.0 + 1e-4);
    }

    #[test]
    fn test_extract_svg_dimensions() {
        // Standard width and height
        let svg1 = r#"<svg width="800" height="600" viewBox="0 0 800 600"><g></g></svg>"#;
        assert_eq!(extract_svg_dimensions(svg1), (800.0, 600.0));

        // Floating point and px unit
        let svg2 = r#"<svg width="1200.5px" height="800.25px"><g></g></svg>"#;
        assert_eq!(extract_svg_dimensions(svg2), (1200.5, 800.25));

        // Attributes with other prefixes like stroke-width
        let svg3 = r#"<svg stroke-width="2" width="500" height="300"><g></g></svg>"#;
        assert_eq!(extract_svg_dimensions(svg3), (500.0, 300.0));

        // Width and height with % fallback to viewBox
        let svg_pct = r#"<svg width="100%" height="100%" viewBox="0 0 1920 1080"><g></g></svg>"#;
        assert_eq!(extract_svg_dimensions(svg_pct), (1920.0, 1080.0));

        // ViewBox only (comma or whitespace separated)
        let svg_vb_space = r#"<svg viewBox="0 0 750 450"><g></g></svg>"#;
        assert_eq!(extract_svg_dimensions(svg_vb_space), (750.0, 450.0));
        let svg_vb_comma = r#"<svg viewBox="0, 0, 750, 450"><g></g></svg>"#;
        assert_eq!(extract_svg_dimensions(svg_vb_comma), (750.0, 450.0));

        // Fallback for missing or invalid
        let svg_empty = r#"<svg><g></g></svg>"#;
        assert_eq!(extract_svg_dimensions(svg_empty), (1000.0, 600.0));
        assert_eq!(extract_svg_dimensions("not an svg"), (1000.0, 600.0));
    }

    #[test]
    fn test_apply_texture_pixel_budget() {
        // Case 1: Standard SVG (replace width/height, preserve viewBox)
        let svg_std = r#"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="600" viewBox="0 0 800 600"><path d="M0,0 L10,10"/></svg>"#;
        let res_std = apply_texture_pixel_budget(svg_std, 1600.0, 1200.0);
        assert!(res_std.contains(r#"width="1600.00""#));
        assert!(res_std.contains(r#"height="1200.00""#));
        assert!(res_std.contains(r#"viewBox="0 0 800 600""#));
        assert!(res_std.contains(r#"<path d="M0,0 L10,10"/>"#));

        // Case 2: width="100%" and height="100%"
        let svg_pct = r#"<svg width="100%" height="100%" viewBox="0 0 500 300"><circle cx="5" cy="5" r="5"/></svg>"#;
        let res_pct = apply_texture_pixel_budget(svg_pct, 1000.0, 600.0);
        assert!(res_pct.contains(r#"width="1000.00""#));
        assert!(res_pct.contains(r#"height="600.00""#));
        assert!(!res_pct.contains("100%"));
        assert!(res_pct.contains(r#"viewBox="0 0 500 300""#));

        // Case 3: Only viewBox (missing width & height)
        let svg_vb = r#"<svg viewBox="0 0 400 300"><rect x="0" y="0"/></svg>"#;
        let res_vb = apply_texture_pixel_budget(svg_vb, 800.0, 600.0);
        assert!(res_vb.contains(r#"width="800.00""#));
        assert!(res_vb.contains(r#"height="600.00""#));
        assert!(res_vb.contains(r#"viewBox="0 0 400 300""#));
        assert!(res_vb.contains(r#"<rect x="0" y="0"/>"#));

        // Case 4: Missing viewBox (synthesize viewBox from original dimensions)
        let svg_no_vb = r#"<svg width="500" height="250"><g></g></svg>"#;
        let res_no_vb = apply_texture_pixel_budget(svg_no_vb, 1000.0, 500.0);
        assert!(res_no_vb.contains(r#"viewBox="0 0 500.00 250.00""#));
        assert!(res_no_vb.contains(r#"width="1000.00""#));
        assert!(res_no_vb.contains(r#"height="500.00""#));

        // Case 5: Missing all (synthesize viewBox from target dimensions)
        let svg_none = r#"<svg><g></g></svg>"#;
        let res_none = apply_texture_pixel_budget(svg_none, 1200.0, 800.0);
        assert!(res_none.contains(r#"viewBox="0 0 1200.00 800.00""#));
        assert!(res_none.contains(r#"width="1200.00""#));
        assert!(res_none.contains(r#"height="800.00""#));
    }

    fn parse_viewbox_and_translate(svg: &str) -> (f64, f64, f64, f64) {
        let (_, _, root) = find_root_svg_tag(svg).expect("root svg tag");
        let vb = get_tag_attr(root, "viewBox").expect("viewBox attr");
        let vb_nums = parse_svg_numbers(vb);
        assert_eq!(vb_nums.len(), 4, "viewBox={vb}");
        let g_pos = svg.find("<g transform=\"translate(").expect("outer g");
        let g_end = g_pos + svg[g_pos..].find('>').unwrap() + 1;
        let g_tag = &svg[g_pos..g_end];
        let tr = get_tag_attr(g_tag, "transform").expect("transform attr");
        let tr_nums = parse_svg_numbers(tr);
        assert_eq!(tr_nums.len(), 2, "transform={tr}");
        (vb_nums[2], vb_nums[3], tr_nums[0], tr_nums[1])
    }

    #[test]
    fn start_circle_is_not_clipped_by_viewbox() {
        let svg =
            render_to_svg("flowchart TD\nSTART((START)) --> A[step]\n").expect("should render");
        let (vw, vh, tx, ty) = parse_viewbox_and_translate(&svg);
        let c_start = svg.find("<circle ").expect("circle element");
        let c_end = c_start + svg[c_start..].find('>').unwrap() + 1;
        let c_tag = &svg[c_start..c_end];
        let cx: f64 = get_tag_attr(c_tag, "cx").unwrap().parse().unwrap();
        let cy: f64 = get_tag_attr(c_tag, "cy").unwrap().parse().unwrap();
        let r: f64 = get_tag_attr(c_tag, "r").unwrap().parse().unwrap();
        assert!(cy - r + ty >= 19.0, "top clipped: cy={cy}, r={r}, ty={ty}");
        assert!(
            cy + r + ty <= vh - 19.0,
            "bottom clipped: cy={cy}, r={r}, ty={ty}, vh={vh}"
        );
        assert!(cx - r + tx >= 19.0, "left clipped: cx={cx}, r={r}, tx={tx}");
        assert!(
            cx + r + tx <= vw - 19.0,
            "right clipped: cx={cx}, r={r}, tx={tx}, vw={vw}"
        );
    }

    #[test]
    fn edge_labels_with_less_than_keep_full_width_and_stay_in_viewbox() {
        let code = "flowchart TD\nA -->|score < 0.60 (无匹配主体)| B\nA -->|0.60 <= score <= 0.80 (多选一)| C\n";
        let svg = render_to_svg(code).expect("should render");
        let (vw, vh, tx, ty) = parse_viewbox_and_translate(&svg);

        let mut bg_widths = Vec::new();
        for part in svg.split("<rect ").skip(1) {
            let tag = &part[..part.find('>').unwrap()];
            if get_tag_attr(tag, "rx") == Some("2") {
                let x: f64 = get_tag_attr(tag, "x").unwrap().parse().unwrap();
                let y: f64 = get_tag_attr(tag, "y").unwrap().parse().unwrap();
                let w: f64 = get_tag_attr(tag, "width").unwrap().parse().unwrap();
                let h: f64 = get_tag_attr(tag, "height").unwrap().parse().unwrap();
                bg_widths.push(w);
                assert!(
                    x + tx >= 0.0 && x + w + tx <= vw,
                    "rect x out of viewBox: {x}..{} vs vw={vw}",
                    x + w
                );
                assert!(
                    y + ty >= 0.0 && y + h + ty <= vh,
                    "rect y out of viewBox: {y}..{} vs vh={vh}",
                    y + h
                );
            }
        }
        assert_eq!(bg_widths.len(), 2, "expected 2 edge label background rects");
        assert!(
            bg_widths.iter().all(|&w| w > 140.0),
            "edge label bg width truncated: {bg_widths:?}"
        );
    }

    fn parse_svg_numbers(s: &str) -> Vec<f64> {
        let mut nums = Vec::new();
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            if b.is_ascii_digit() || b == b'-' || b == b'+' || b == b'.' {
                let start = i;
                i += 1;
                let mut has_dot = b == b'.';
                while i < bytes.len() {
                    let c = bytes[i];
                    if c.is_ascii_digit() {
                        i += 1;
                    } else if c == b'.' && !has_dot {
                        has_dot = true;
                        i += 1;
                    } else if (c == b'e' || c == b'E') && i + 1 < bytes.len() {
                        i += 1;
                        if bytes[i] == b'+' || bytes[i] == b'-' {
                            i += 1;
                        }
                    } else {
                        break;
                    }
                }
                if let Ok(v) = s[start..i].parse::<f64>() {
                    if v.is_finite() {
                        nums.push(v);
                    }
                }
            } else {
                i += 1;
            }
        }
        nums
    }

    #[test]
    fn diamond_cylinder_and_pie_shapes_stay_inside_viewbox() {
        let cases = [
            "flowchart TD\nA{Decision} --> B[Done]\n",
            "flowchart TD\nDB[(Primary DB)] --> A[API]\n",
            "pie title Pets\n    \"Dogs\" : 60\n    \"Cats\" : 40\n",
        ];
        let theme = diagram_theme(false);
        for code in cases {
            let sanitized = sanitize_mermaid(code);
            let scene = rusty_mermaid::render(&sanitized, &theme).expect("scene");
            let (s_min_x, s_min_y, s_max_x, s_max_y) =
                scene_content_bounds(&scene, &theme).expect("scene bounds");

            let svg = render_to_svg(code).expect("should render");
            let (vw, vh, tx, ty) = parse_viewbox_and_translate(&svg);
            assert!(
                s_min_x + tx >= 0.0,
                "left clipped in {code}: min_x={s_min_x}, tx={tx}"
            );
            assert!(
                s_min_y + ty >= 0.0,
                "top clipped in {code}: min_y={s_min_y}, ty={ty}"
            );
            assert!(
                s_max_x + tx <= vw,
                "right clipped in {code}: max_x={s_max_x}, tx={tx}, vw={vw}"
            );
            assert!(
                s_max_y + ty <= vh,
                "bottom clipped in {code}: max_y={s_max_y}, ty={ty}, vh={vh}"
            );

            let g_pos = svg.find("<g transform=\"translate(").unwrap();
            let g_end = g_pos + svg[g_pos..].find('>').unwrap() + 1;
            let g_close = svg.rfind("</g>").unwrap();
            let inner = &svg[g_end..g_close];
            let mut poly_bounds = Bounds::new();
            for part in inner.split("<polygon ").skip(1) {
                let tag = &part[..part.find('>').unwrap()];
                if let Some(pts) = get_tag_attr(tag, "points") {
                    for pair in parse_svg_numbers(pts).chunks_exact(2) {
                        poly_bounds.include_point(rusty_mermaid_core::Point::new(pair[0], pair[1]));
                    }
                }
            }
            if let Some((min_x, min_y, max_x, max_y)) = poly_bounds.finish() {
                assert!(
                    min_x + tx >= 0.0,
                    "polygon left clipped in {code}: min_x={min_x}, tx={tx}"
                );
                assert!(
                    min_y + ty >= 0.0,
                    "polygon top clipped in {code}: min_y={min_y}, ty={ty}"
                );
                assert!(
                    max_x + tx <= vw,
                    "polygon right clipped in {code}: max_x={max_x}, tx={tx}, vw={vw}"
                );
                assert!(
                    max_y + ty <= vh,
                    "polygon bottom clipped in {code}: max_y={max_y}, ty={ty}, vh={vh}"
                );
            }
        }
    }

    #[test]
    fn lenient_init_json_parses_single_quotes_unquoted_keys_trailing_commas_and_named_colors() {
        let code = r#"%%{init: {'theme': 'forest', themeVariables: {primaryColor: 'lightblue', 'custom-key': 'a "quoted" \'val\'',}}}%%
flowchart TD
A[Node] --> B[End]
"#;
        let init = parse_init_directive(code).expect("lenient init should parse");
        assert_eq!(init.theme.as_deref(), Some("forest"));
        assert_eq!(
            init.theme_variables
                .get("primaryColor")
                .and_then(|v| v.as_str()),
            Some("lightblue")
        );
        assert_eq!(
            init.theme_variables
                .get("custom-key")
                .and_then(|v| v.as_str()),
            Some("a \"quoted\" 'val'")
        );

        let svg = render_to_svg(code).expect("should render with named primaryColor");
        // lightblue = rgb(173, 216, 230) -> #add8e6
        assert!(
            svg.contains("#add8e6"),
            "expected lightblue fill in SVG: {svg}"
        );
    }

    #[test]
    fn dark_mode_forest_and_neutral_init_themes_reset_subgraph_label_to_dark() {
        for theme_name in ["forest", "neutral"] {
            let code = format!(
                "%%{{init: {{\"theme\": \"{theme_name}\"}}}}%%\nflowchart TD\nsubgraph SG[\"Group\"]\nA[One] --> B[Two]\nend\n"
            );
            let mut theme = mermaid_theme(true);
            let init = parse_init_directive(&code).unwrap();
            apply_init_theme(
                &mut theme,
                &init,
                Some(rusty_mermaid::DiagramKind::Flowchart),
            );
            assert!(
                theme.subgraph_label.r < 0x80
                    && theme.subgraph_label.g < 0x80
                    && theme.subgraph_label.b < 0x80,
                "theme {theme_name} in dark mode must reset subgraph_label to dark, got {:?}",
                theme.subgraph_label
            );

            let svg = DiagramStyle::Mermaid { dark: true }
                .render_svg(&code)
                .expect("should render");
            assert!(svg.contains("<svg"));
        }
    }
}
