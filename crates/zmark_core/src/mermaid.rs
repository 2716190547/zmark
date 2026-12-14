#[cfg(test)]
mod tests {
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
        let labels: Vec<_> = scene.elements().iter().filter_map(|element| match &element.primitive {
            Primitive::Text { content, .. } => Some(content.as_str()),
            _ => None,
        }).collect();
        assert_eq!(labels, [
            "DSYYZS\n36 张核心表",
            "ModelProviderSetting 文本/图/视频配置",
            "ModelProviderSetting\n文本/图/视频配置",
            "AgentRun / Event\n技术执行与轨迹",
            "PlatformProductMapping\n多平台映射",
            "CompetitorMonitorSnapshot 复查快照",
            "Product 商品聚合根",
            "LongUnbrokenIdentifierThatStaysOnOneLine",
            "手动\nModelProviderSetting 文本/图/视频配置",
        ]);
    }

    #[test]
    fn dense_mindmap_keeps_labels_separate_and_preserves_the_root_title() {
        use rusty_mermaid::Primitive;
        let mut code = String::from("mindmap\n  root((\"DSYYZS<br/>36 张核心表\"))\n");
        for (section, count) in [3, 7, 4, 5, 6, 10, 1].into_iter().enumerate() {
            code.push_str(&format!("    板块 {section}（{count}张）\n"));
            for leaf in 0..count {
                code.push_str(&format!("      CompetitorMonitorSnapshot 复查快照 {leaf}\n"));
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
                Primitive::Rect { bbox, .. } => boxes.push((bbox.x, bbox.y, bbox.width, bbox.height)),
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
        assert_eq!(strip_statement_terminator("    classDef a fill:#fff,color:#000;"), "    classDef a fill:#fff,color:#000");
        assert_eq!(strip_statement_terminator("A --> B; ;  "), "A --> B");
        assert_eq!(strip_statement_terminator("A[\"x &amp;\"]"), "A[\"x &amp;\"]");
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
            let last_route = elements.iter().rposition(|e| matches!(e.primitive, Primitive::Path { .. })).unwrap();
            for label in ["first", "second"] {
                let text = elements.iter().position(|e| matches!(&e.primitive, Primitive::Text { content, .. } if content == label)).unwrap();
                assert!(text > last_route + 1);
                assert!(matches!(&elements[text - 1].primitive, Primitive::Rect { style, .. } if style.fill.is_some_and(|color| color.a == 255)));
            }
        }
    }

    #[test]
    fn default_mermaid_nodes_and_captions_use_opaque_renderer_colors() {
        for dark in [false, true] {
            let theme = if dark { rusty_mermaid::Theme::dark() } else { rusty_mermaid::Theme::light() };
            for code in ["flowchart LR\nA -->|提交问题| B", "stateDiagram-v2\nA --> B: 提交问题"] {
                let svg = (DiagramStyle::Mermaid { dark }).render_svg(code).unwrap();
                let background = format!("fill=\"{}\"", DiagramColor { a: 255, ..theme.edge_label_bg });
                let node = format!("fill=\"{}\"", DiagramColor { a: 255, ..theme.node_fill });
                assert!(svg.contains(&node));
                let text = format!("fill=\"{}\"", theme.edge_label_text);
                let lines: Vec<_> = svg.lines().collect();
                assert!(lines.windows(2).any(|pair| pair[0].contains("<rect ") && pair[0].contains(&background)
                    && pair[1].contains(">提交问题</text>") && pair[1].contains(&text)));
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
        for code in ["flowchart TD\nA -->|next| B", "stateDiagram-v2\nA --> B: next"] {
            let svg = palette.render_svg(code).unwrap();
            let background = svg.lines().find(|line| line.contains("fill=\"#aabbcc\"")).unwrap();
            assert!(!background.contains("stroke="));
            assert!(svg.lines().any(|line| line.contains("fill=\"#123456\"") && line.contains(">next</text>")));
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
        let labels: Vec<_> = scene.elements().windows(2).filter_map(|pair| {
            match (&pair[0].primitive, &pair[1].primitive) {
                (Primitive::Rect { bbox, .. }, Primitive::Text { style, .. })
                    if style.font_size == theme.font_size_edge_label => Some(bbox),
                _ => None,
            }
        }).collect();
        assert_eq!(labels.len(), expected);
        for (i, a) in labels.iter().enumerate() {
            for b in &labels[..i] {
                assert!(a.right() <= b.left() || b.right() <= a.left()
                    || a.bottom() <= b.top() || b.bottom() <= a.top(), "{a:?} overlaps {b:?}");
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
        assert_eq!(svg, render_to_svg(&manual).expect("manual breaks should render"));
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
        let height_attr = extract_attr(&svg, "height=").expect("height attr");
        let height: f64 = height_attr.parse().expect("parse height");
        assert!(height < 400.0, "SVG height should be compact (<400px), but was {}", height);
    }

    #[test]
    fn crop_svg_to_region_maps_natural_units_onto_viewbox() {
        let raw = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2000.00 1000.00" width="1000.00" height="500.00"><g></g></svg>"#;
        let cropped = crop_svg_to_region(raw, (1000.0, 500.0), (100.0, 50.0, 200.0, 100.0));
        assert!(cropped.contains(r#"viewBox="100 50 200 100""#), "{cropped}");
        assert_eq!(extract_svg_dimensions(&cropped), (200.0, 100.0));
        assert!(cropped.contains(r#"viewBox="0 0 2000.00 1000.00""#));
        assert!(cropped.ends_with("<g></g></svg></svg>"));
        assert_eq!(crop_svg_to_region(raw, (1000.0, 500.0), (0.0, 0.0, 0.0, 10.0)), raw);
    }

    #[test]
    fn flowchart_quoted_edge_and_cylinder_labels_drop_their_quotes() {
        let code = "flowchart TB\n    A -->|\"REST API\"| B\n    C[(\"MySQL<br/>3306\")]\n    B --> C\n";
        let svg = render_to_svg(code).expect("should render");
        assert!(!svg.contains("&quot;"), "quotes are syntax, not label text: {svg}");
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
        assert!(narrow < 300.0, "a one-node group must not span the whole diagram: {rects:?}");
    }

    #[test]
    fn edge_label_line_breaks_keep_chinese_intact() {
        let code = "flowchart LR\n    A -->|写接口返回统计信息<br/>回写 chunk_count| B\n";
        let svg = render_to_svg(code).expect("should render");
        assert!(svg.contains("写接口返回统计信息"), "{svg}");
        assert!(svg.contains("回写 chunk_count"));
        assert!(!svg.contains("&lt;br"));
        assert!(svg.contains("PingFang SC"), "text with Chinese names a Simplified Chinese font first");
    }

    #[test]
    fn plain_latin_text_keeps_the_monospace_stack() {
        let svg = render_to_svg("flowchart LR\n    A[Alpha] --> B[Beta]\n").expect("should render");
        assert!(!svg.contains("PingFang SC"));
    }

    #[test]
    fn br_replacement_leaves_other_angle_brackets_alone() {
        assert_eq!(replace_br_tags("a<br/>b<BR>c<br />d"), "a\nb\nc\nd");
        assert_eq!(replace_br_tags("1 < 2 <b>x</b> <brand>"), "1 < 2 <b>x</b> <brand>");
    }

    #[test]
    fn test_apply_texture_budget_clamps_dimensions() {
        // Test 1: Wide diagram (width > max_dimension)
        let raw_wide = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 3602.72 1539.60" width="3602.72" height="1539.60"><g></g></svg>"#;
        let budgeted_wide = apply_texture_budget(raw_wide, 1000.0);
        let w: f64 = extract_attr(&budgeted_wide, "width=").unwrap().parse().unwrap();
        let h: f64 = extract_attr(&budgeted_wide, "height=").unwrap().parse().unwrap();
        assert!((w - 1000.0).abs() < 0.1);
        assert!((h - 427.34).abs() < 0.5);
        // viewBox must be unchanged to maintain vector resolution
        assert!(budgeted_wide.contains(r#"viewBox="0 0 3602.72 1539.60""#));

        // Test 2: Tall diagram (height > max_dimension)
        let raw_tall = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600.00 2400.00" width="600.00" height="2400.00"><g></g></svg>"#;
        let budgeted_tall = apply_texture_budget(raw_tall, 1000.0);
        let w_tall: f64 = extract_attr(&budgeted_tall, "width=").unwrap().parse().unwrap();
        let h_tall: f64 = extract_attr(&budgeted_tall, "height=").unwrap().parse().unwrap();
        assert!((w_tall - 250.0).abs() < 0.1);
        assert!((h_tall - 1000.0).abs() < 0.1);
        assert!(budgeted_tall.contains(r#"viewBox="0 0 600.00 2400.00""#));

        // Test 3: Diagram within budget (both <= max_dimension)
        let raw_small = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400.00 300.00" width="400.00" height="300.00"><g></g></svg>"#;
        let budgeted_small = apply_texture_budget(raw_small, 1000.0);
        let w_small: f64 = extract_attr(&budgeted_small, "width=").unwrap().parse().unwrap();
        let h_small: f64 = extract_attr(&budgeted_small, "height=").unwrap().parse().unwrap();
        assert_eq!(w_small, 400.0);
        assert_eq!(h_small, 300.0);
        assert!(budgeted_small.contains(r#"viewBox="0 0 400.00 300.00""#));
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
            assert!(pw * ph <= 16_000_000.0 + 1e-4, "pixel budget exceeded at {}x", sf);
            assert!(pw.max(ph) <= 4000.0 + 1e-4, "max side exceeded at {}x", sf);
            assert!(tw >= 1.0 && th >= 1.0);
        }
    }

    #[test]
    fn small_lightbox_targets_follow_dpi_without_filling_the_budget() {
        assert_eq!(calculate_hidpi_dimensions(500.0, 500.0, 1.0), (250.0, 250.0));
        assert_eq!(calculate_hidpi_dimensions(500.0, 500.0, 2.0), (500.0, 500.0));
        assert_eq!(calculate_hidpi_dimensions(500.0, 500.0, 3.0), (750.0, 750.0));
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
        let svg = render_to_svg("flowchart TD\nSTART((START)) --> A[step]\n").expect("should render");
        let (vw, vh, tx, ty) = parse_viewbox_and_translate(&svg);
        let c_start = svg.find("<circle ").expect("circle element");
        let c_end = c_start + svg[c_start..].find('>').unwrap() + 1;
        let c_tag = &svg[c_start..c_end];
        let cx: f64 = get_tag_attr(c_tag, "cx").unwrap().parse().unwrap();
        let cy: f64 = get_tag_attr(c_tag, "cy").unwrap().parse().unwrap();
        let r: f64 = get_tag_attr(c_tag, "r").unwrap().parse().unwrap();
        assert!(cy - r + ty >= 19.0, "top clipped: cy={cy}, r={r}, ty={ty}");
        assert!(cy + r + ty <= vh - 19.0, "bottom clipped: cy={cy}, r={r}, ty={ty}, vh={vh}");
        assert!(cx - r + tx >= 19.0, "left clipped: cx={cx}, r={r}, tx={tx}");
        assert!(cx + r + tx <= vw - 19.0, "right clipped: cx={cx}, r={r}, tx={tx}, vw={vw}");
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
                assert!(x + tx >= 0.0 && x + w + tx <= vw, "rect x out of viewBox: {x}..{} vs vw={vw}", x + w);
                assert!(y + ty >= 0.0 && y + h + ty <= vh, "rect y out of viewBox: {y}..{} vs vh={vh}", y + h);
            }
        }
        assert_eq!(bg_widths.len(), 2, "expected 2 edge label background rects");
        assert!(bg_widths.iter().all(|&w| w > 140.0), "edge label bg width truncated: {bg_widths:?}");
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
            assert!(s_min_x + tx >= 0.0, "left clipped in {code}: min_x={s_min_x}, tx={tx}");
            assert!(s_min_y + ty >= 0.0, "top clipped in {code}: min_y={s_min_y}, ty={ty}");
            assert!(s_max_x + tx <= vw, "right clipped in {code}: max_x={s_max_x}, tx={tx}, vw={vw}");
            assert!(s_max_y + ty <= vh, "bottom clipped in {code}: max_y={s_max_y}, ty={ty}, vh={vh}");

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
                assert!(min_x + tx >= 0.0, "polygon left clipped in {code}: min_x={min_x}, tx={tx}");
                assert!(min_y + ty >= 0.0, "polygon top clipped in {code}: min_y={min_y}, ty={ty}");
                assert!(max_x + tx <= vw, "polygon right clipped in {code}: max_x={max_x}, tx={tx}, vw={vw}");
                assert!(max_y + ty <= vh, "polygon bottom clipped in {code}: max_y={max_y}, ty={ty}, vh={vh}");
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
            init.theme_variables.get("primaryColor").and_then(|v| v.as_str()),
            Some("lightblue")
        );
        assert_eq!(
            init.theme_variables.get("custom-key").and_then(|v| v.as_str()),
            Some("a \"quoted\" 'val'")
        );

        let svg = render_to_svg(code).expect("should render with named primaryColor");
        // lightblue = rgb(173, 216, 230) -> #add8e6
        assert!(svg.contains("#add8e6"), "expected lightblue fill in SVG: {svg}");
    }

    #[test]
    fn dark_mode_forest_and_neutral_init_themes_reset_subgraph_label_to_dark() {
        for theme_name in ["forest", "neutral"] {
            let code = format!(
                "%%{{init: {{\"theme\": \"{theme_name}\"}}}}%%\nflowchart TD\nsubgraph SG[\"Group\"]\nA[One] --> B[Two]\nend\n"
            );
            let mut theme = mermaid_theme(true);
            let init = parse_init_directive(&code).unwrap();
            apply_init_theme(&mut theme, &init, Some(rusty_mermaid::DiagramKind::Flowchart));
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

struct EdgeMatch {
    start: usize,
    end: usize,
    edge_str: String,
}

/// Mermaid accepts `;` as a statement terminator (`classDef a fill:#fff;`, `A --> B;`),
/// but the parser rejects it. Drops trailing `;` and spaces from a line, keeping the `;`
/// of an HTML entity such as `&amp;` that a label may end with.
fn strip_statement_terminator(line: &str) -> String {
    let mut end = line.trim_end().len();
    while line[..end].ends_with(';') {
        let body = &line[..end - 1];
        let is_entity = body.rfind('&').is_some_and(|amp| {
            let name = &body[amp + 1..];
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '#')
        });
        if is_entity {
            break;
        }
        end = body.trim_end().len();
    }
    line[..end].to_string()
}

fn is_whitelisted(trimmed: &str) -> bool {
    trimmed.starts_with("%%")
        || trimmed.starts_with("classDef ")
        || trimmed == "classDef"
        || trimmed.starts_with("class ")
        || trimmed == "class"
        || trimmed.starts_with("style ")
        || trimmed.starts_with("linkStyle ")
        || trimmed.starts_with("direction ")
        || trimmed.starts_with("subgraph ")
        || trimmed == "subgraph"
        || trimmed.starts_with("flowchart ")
        || trimmed == "flowchart"
        || trimmed.starts_with("graph ")
        || trimmed == "graph"
        || trimmed.starts_with("sequenceDiagram")
        || trimmed.starts_with("classDiagram")
        || trimmed.starts_with("stateDiagram")
        || trimmed.starts_with("erDiagram")
        || trimmed == "end"
}

fn is_line_ending_with_edge_operator(s: &str) -> bool {
    let t = s.trim_end();
    let t = if let Some(stripped) = t.strip_suffix('|') {
        if let Some(open) = stripped.rfind('|') {
            stripped[..open].trim_end()
        } else {
            t
        }
    } else {
        t
    };

    t.ends_with("-->")
        || t.ends_with("---")
        || t.ends_with("-.->")
        || t.ends_with("-.-")
        || t.ends_with("==>")
        || t.ends_with("===")
        || t.ends_with("<-->")
        || t.ends_with("->")
        || t.ends_with("<-")
        || t.ends_with("<->")
}

fn stitch_lines(code: &str) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();

    for line in code.lines() {
        let trimmed = line.trim();

        if trimmed.is_empty() {
            result.push(line.to_string());
            continue;
        }

        if is_whitelisted(trimmed) {
            result.push(line.to_string());
            continue;
        }

        let mut stitched = false;
        if let Some(prev_idx) = result.iter().rposition(|l| !l.trim().is_empty()) {
            let prev_trimmed = result[prev_idx].trim();
            if !is_whitelisted(prev_trimmed) {
                let starts_with_amp = trimmed.starts_with('&');
                let starts_with_edge = try_match_edge(trimmed).is_some();
                let prev_ends_with_arrow = is_line_ending_with_edge_operator(&result[prev_idx]);

                if starts_with_amp || starts_with_edge || prev_ends_with_arrow {
                    let prev_trimmed_end = result[prev_idx].trim_end();
                    result[prev_idx] = format!("{} {}", prev_trimmed_end, trimmed);
                    stitched = true;
                }
            }
        }

        if !stitched {
            result.push(line.to_string());
        }
    }

    result
}

fn handle_tag_bracket(c: char, rem_chars: &[char], out: &mut String) {
    if c == '<' {
        let rem: String = rem_chars.iter().take(6).collect();
        let rem_lower = rem.to_lowercase();
        if rem_lower.starts_with("<br>")
            || rem_lower.starts_with("<br/>")
            || rem_lower.starts_with("<br />")
        {
            out.push(c);
        } else {
            out.push_str("&lt;");
        }
    } else if c == '>' {
        if out.ends_with("<br") || out.ends_with("<br/") || out.ends_with("<br ") {
            out.push(c);
        } else {
            out.push_str("&gt;");
        }
    } else {
        out.push(c);
    }
}

fn normalize_label_syntax(line: &str, preserve_classes: bool) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_quotes = false;
    let mut in_pipe_label = false;
    let mut bracket_depth = 0usize;
    let mut escaped = false;

    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        let is_escaped = escaped;
        escaped = false;

        if c == '\\' {
            if !is_escaped {
                escaped = true;
            }
            out.push(c);
            i += 1;
            continue;
        }

        if c == '"' {
            if !is_escaped {
                in_quotes = !in_quotes;
            }
            out.push(c);
            i += 1;
            continue;
        }

        if in_quotes {
            handle_tag_bracket(c, &chars[i..], &mut out);
            i += 1;
            continue;
        }

        // Outside quotes: pipe label toggle ONLY when unescaped and at root bracket depth
        if c == '|' && bracket_depth == 0 && !is_escaped {
            in_pipe_label = !in_pipe_label;
            out.push(c);
            i += 1;
            continue;
        }

        if in_pipe_label {
            if is_escaped && c == '|' {
                if out.ends_with('\\') {
                    out.pop();
                    out.push_str("&#124;");
                } else {
                    out.push(c);
                }
                i += 1;
                continue;
            }
            handle_tag_bracket(c, &chars[i..], &mut out);
            i += 1;
            continue;
        }

        // Outside quotes and outside pipe labels
        match c {
            '[' | '(' | '{' => {
                bracket_depth += 1;
                out.push(c);
                i += 1;
            }
            ']' | ')' | '}' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                out.push(c);
                i += 1;
            }
            '<' | '>' if bracket_depth > 0 => {
                handle_tag_bracket(c, &chars[i..], &mut out);
                i += 1;
            }
            ':' if bracket_depth == 0 && !preserve_classes => {
                if i + 2 < chars.len() && chars[i + 1] == ':' && chars[i + 2] == ':' {
                    let mut id_len = 0;
                    while i + 3 + id_len < chars.len() {
                        let ch = chars[i + 3 + id_len];
                        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                            id_len += 1;
                        } else {
                            break;
                        }
                    }

                    if id_len > 0 {
                        out.push(' ');
                        i += 3 + id_len;
                        continue;
                    }
                }
                out.push(c);
                i += 1;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }

    out
}

fn attach_pipe_label(rem: &str, arrow_len: usize, norm_arrow: &str) -> Option<(usize, String)> {
    let after = &rem[arrow_len..];
    let trimmed_start = after.trim_start();
    if let Some(rest) = trimmed_start.strip_prefix('|') {
        let ws_len = after.len() - trimmed_start.len();
        let mut close_idx = None;
        let mut prev = '\0';
        for (i, c) in rest.char_indices() {
            if c == '|' && prev != '\\' {
                close_idx = Some(i);
                break;
            }
            prev = c;
        }

        if let Some(c_idx) = close_idx {
            let pipe_label_len = 1 + c_idx + 1;
            let pipe_label_str = &trimmed_start[..pipe_label_len];
            let total_len = arrow_len + ws_len + pipe_label_len;
            return Some((total_len, format!("{}{}", norm_arrow, pipe_label_str)));
        }
    }

    Some((arrow_len, norm_arrow.to_string()))
}

fn match_inline_label(rem: &str, prefix: &str, suffix: &str) -> Option<(usize, String)> {
    if !rem.starts_with(prefix) {
        return None;
    }
    let rest = &rem[prefix.len()..];
    let mut in_quotes = false;
    let mut bracket_depth = 0usize;
    let mut escaped = false;

    let mut i = 0;
    while i < rest.len() {
        let c = rest[i..].chars().next()?;
        let c_len = c.len_utf8();

        if c == '\\' {
            escaped = !escaped;
            i += c_len;
            continue;
        }

        if c == '"' {
            if !escaped {
                in_quotes = !in_quotes;
            }
            escaped = false;
            i += c_len;
            continue;
        }

        escaped = false;

        if !in_quotes {
            match c {
                '[' | '(' | '{' => {
                    bracket_depth += 1;
                }
                ']' | ')' | '}' => {
                    bracket_depth = bracket_depth.saturating_sub(1);
                }
                _ => {}
            }

            if bracket_depth == 0 && rest[i..].starts_with(suffix) {
                let total_len = prefix.len() + i + suffix.len();
                return Some((total_len, rem[..total_len].to_string()));
            }
        }

        i += c_len;
    }

    None
}

fn try_match_edge(rem: &str) -> Option<(usize, String)> {
    if rem.starts_with('<') {
        if rem.starts_with("<==>") {
            return attach_pipe_label(rem, 4, "<==>");
        }
        if rem.starts_with("<==") {
            if let Some((len, full)) = match_inline_label(rem, "<==", "==>") {
                return Some((len, full));
            }
        }
        if rem.starts_with("<-.->") {
            return attach_pipe_label(rem, 5, "<-.->");
        }
        if rem.starts_with("<-->") {
            return attach_pipe_label(rem, 4, "<-->");
        }
        if rem.starts_with("<--") {
            if let Some((len, full)) = match_inline_label(rem, "<--", "-->") {
                return Some((len, full));
            }
            return attach_pipe_label(rem, 3, "<--");
        }
        if rem.starts_with("<->") {
            return attach_pipe_label(rem, 3, "<-->");
        }
        if rem.starts_with("<-") {
            return attach_pipe_label(rem, 2, "<--");
        }
        return None;
    }

    if rem.starts_with('=') {
        if rem.starts_with("==>") {
            return attach_pipe_label(rem, 3, "==>");
        }
        if rem.starts_with("===") {
            return attach_pipe_label(rem, 3, "===");
        }
        if rem.starts_with("==") {
            if let Some((len, full)) = match_inline_label(rem, "==", "==>") {
                return Some((len, full));
            }
            if let Some((len, full)) = match_inline_label(rem, "==", "===") {
                return Some((len, full));
            }
        }
        return None;
    }

    if rem.starts_with("-.") {
        if rem.starts_with("-.->") {
            return attach_pipe_label(rem, 4, "-.->");
        }
        if rem.starts_with("-.-") {
            return attach_pipe_label(rem, 3, "-.-");
        }
        if let Some((len, full)) = match_inline_label(rem, "-.", ".->") {
            return Some((len, full));
        }
        return None;
    }

    if rem.starts_with("--") {
        if rem.starts_with("-->") {
            return attach_pipe_label(rem, 3, "-->");
        }
        if rem.starts_with("---") {
            return attach_pipe_label(rem, 3, "---");
        }
        if let Some((len, full)) = match_inline_label(rem, "--", "-->") {
            return Some((len, full));
        }
        if let Some((len, full)) = match_inline_label(rem, "--", "---") {
            return Some((len, full));
        }
        return None;
    }

    if rem.starts_with("->") {
        return attach_pipe_label(rem, 2, "-->");
    }

    None
}

fn split_node_group(group: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut bracket_depth = 0usize;
    let mut escaped = false;

    for c in group.chars() {
        if c == '\\' {
            escaped = !escaped;
            current.push(c);
            continue;
        }

        if c == '"' {
            if !escaped {
                in_quotes = !in_quotes;
            }
            escaped = false;
            current.push(c);
            continue;
        }

        escaped = false;

        if in_quotes {
            current.push(c);
            continue;
        }

        match c {
            '[' | '(' | '{' => {
                bracket_depth += 1;
                current.push(c);
            }
            ']' | ')' | '}' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                current.push(c);
            }
            '&' if bracket_depth == 0 => {
                let trimmed = current.trim();
                if !trimmed.is_empty() {
                    parts.push(trimmed.to_string());
                }
                current.clear();
            }
            _ => {
                current.push(c);
            }
        }
    }

    let trimmed = current.trim();
    if !trimmed.is_empty() {
        parts.push(trimmed.to_string());
    }

    if parts.is_empty() && !group.trim().is_empty() {
        parts.push(group.trim().to_string());
    }

    parts
}

fn desugar_edges(line: &str) -> Vec<String> {
    let indent_len = line.len() - line.trim_start().len();
    let indent = &line[..indent_len];
    let content = line[indent_len..].trim_end();

    if content.is_empty() {
        return vec![line.to_string()];
    }

    let mut matches: Vec<EdgeMatch> = Vec::new();
    let mut in_quotes = false;
    let mut bracket_depth = 0usize;
    let mut escaped = false;

    let mut pos = 0;
    while pos < content.len() {
        if !in_quotes && bracket_depth == 0 {
            if let Some((match_len, normalized_edge)) = try_match_edge(&content[pos..]) {
                matches.push(EdgeMatch {
                    start: pos,
                    end: pos + match_len,
                    edge_str: normalized_edge,
                });
                pos += match_len;
                continue;
            }
        }

        let c = match content[pos..].chars().next() {
            Some(ch) => ch,
            None => break,
        };
        let c_len = c.len_utf8();

        if c == '\\' {
            escaped = !escaped;
            pos += c_len;
            continue;
        }

        if c == '"' {
            if !escaped {
                in_quotes = !in_quotes;
            }
            escaped = false;
            pos += c_len;
            continue;
        }

        escaped = false;

        if !in_quotes {
            match c {
                '[' | '(' | '{' => bracket_depth += 1,
                ']' | ')' | '}' => bracket_depth = bracket_depth.saturating_sub(1),
                _ => {}
            }
        }

        pos += c_len;
    }

    if matches.is_empty() {
        return vec![line.trim_end().to_string()];
    }

    let mut raw_groups = Vec::new();
    let mut prev_end = 0;
    for m in &matches {
        raw_groups.push(&content[prev_end..m.start]);
        prev_end = m.end;
    }
    raw_groups.push(&content[prev_end..]);

    let node_groups: Vec<Vec<String>> = raw_groups
        .into_iter()
        .map(split_node_group)
        .collect();

    let mut result = Vec::new();
    let default_empty = vec!["".to_string()];

    for i in 0..matches.len() {
        let from_nodes = if node_groups[i].is_empty() {
            &default_empty
        } else {
            &node_groups[i]
        };

        let to_nodes = if node_groups[i + 1].is_empty() {
            &default_empty
        } else {
            &node_groups[i + 1]
        };

        let edge = &matches[i].edge_str;

        for from in from_nodes {
            for to in to_nodes {
                let line_str = match (from.is_empty(), to.is_empty()) {
                    (true, true) => format!("{}{}", indent, edge),
                    (true, false) => format!("{}{} {}", indent, edge, to),
                    (false, true) => format!("{}{} {}", indent, from, edge),
                    (false, false) => format!("{}{} {} {}", indent, from, edge, to),
                };
                result.push(line_str);
            }
        }
    }

    result
}

/// Desugars Mermaid diagram code into standard syntax accepted by rusty_mermaid.
///
/// Steps:
/// 1. Line stitching preprocessor (& prefix or trailing arrow continuation).
/// 2. Whitelist bypass for metadata/styles/subgraphs (with subgraph unquoting).
/// 3. Label escaping, preserving flowchart class annotations for the parser.
/// 4. Edge extraction, arrow normalization, and Cartesian product expansion for `&`.
pub fn sanitize_mermaid(code: &str) -> String {
    let kind = rusty_mermaid::detect(code);
    // Mindmap indentation defines parentage. Never stitch labels as flowchart edges.
    if matches!(kind, Some(rusty_mermaid::DiagramKind::Sequence | rusty_mermaid::DiagramKind::Mindmap)) {
        let mut out = String::with_capacity(code.len());
        for line in code.lines() {
            let line = strip_statement_terminator(line);
            out.push_str(&line);
            out.push('\n');
        }
        return out;
    }

    let flowchart = matches!(kind, Some(rusty_mermaid::DiagramKind::Flowchart));
    let stitched = stitch_lines(code);
    let mut out = String::with_capacity(code.len());

    for line in stitched {
        let line = strip_statement_terminator(&line);
        let trimmed = line.trim();

        if trimmed.is_empty() {
            out.push_str(&line);
            out.push('\n');
            continue;
        }

        // Subgraph title unquoting (Requirement 1 & 3)
        if trimmed.starts_with("subgraph ") {
            if let Some(open) = line.find("[\"") {
                if let Some(close) = line.rfind("\"]") {
                    if close > open + 1 {
                        let prefix = &line[..open + 1];
                        let inner = &line[open + 2..close];
                        let suffix = &line[close + 1..];
                        out.push_str(prefix);
                        out.push_str(inner);
                        out.push_str(suffix);
                        out.push('\n');
                        continue;
                    }
                }
            }
            out.push_str(&line);
            out.push('\n');
            continue;
        }

        // Whitelist bypass (Requirement 3)
        if is_whitelisted(trimmed) {
            out.push_str(&line);
            out.push('\n');
            continue;
        }

        let normalized = normalize_label_syntax(&line, flowchart);

        // Edge operator extraction & Cartesian Product Expansion (Requirement 5)
        let desugared_lines = desugar_edges(&normalized);
        for dl in desugared_lines {
            out.push_str(&dl);
            out.push('\n');
        }
    }

    out
}

/// Renders a Mermaid diagram source to a standard, high-quality SVG vector graphic in pure Rust.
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
fn replace_br_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let is_br = tail.len() >= 3 && tail.is_char_boundary(3) && tail[..3].eq_ignore_ascii_case("<br");
        let close = is_br.then(|| tail.find('>')).flatten();
        match close {
            Some(end) if tail[3..end].trim().trim_start_matches('/').trim().is_empty() => {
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
        matches!(lower.as_str(), "sans-serif" | "serif" | "monospace" | "system-ui")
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
fn fix_scene_text(scene: &rusty_mermaid::Scene, custom_font_family: Option<&str>) -> rusty_mermaid::Scene {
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
        (DiagramColor::rgb(0x28, 0x26, 0x23), DiagramColor::rgb(0xf3, 0xf1, 0xed))
    } else {
        (DiagramColor::rgb(0xee, 0xea, 0xdd), DiagramColor::rgb(0x2c, 0x2c, 0x2c))
    };
    render_with_theme(code, diagram_theme(is_dark), Some((bg, text)))
}

fn diagram_theme(is_dark: bool) -> rusty_mermaid::Theme {
    let mut theme = mermaid_theme(is_dark);
    if !is_dark {
        theme.note_stroke = DiagramColor::rgb(128, 125, 55);
        theme.muted_text = DiagramColor::rgb(96, 94, 89);
        theme.lifeline_stroke = DiagramColor::rgb(139, 128, 161);
    }
    theme
}

fn mermaid_theme(dark: bool) -> rusty_mermaid::Theme {
    let mut theme = if dark { rusty_mermaid::Theme::dark() } else { rusty_mermaid::Theme::light() };
    // Edges are painted first. Solid default nodes hide routes crossing behind labels.
    theme.node_fill.a = 255;
    theme.edge_label_bg.a = 255;
    theme
}

pub use rusty_mermaid::Color as DiagramColor;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiagramStyle {
    Mermaid { dark: bool },
    Workspace(DiagramPalette),
}

impl DiagramStyle {
    pub fn render_svg(self, code: &str) -> Result<String, String> {
        match self {
            Self::Mermaid { dark } => render_with_theme(code, mermaid_theme(dark), None),
            Self::Workspace(palette) => palette.render_svg(code),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DiagramPalette {
    pub dark: bool,
    pub edge: DiagramColor,
    pub outline: DiagramColor,
    pub node: DiagramColor,
    pub text: DiagramColor,
    pub group: DiagramColor,
    pub label_bg: DiagramColor,
    pub label_text: DiagramColor,
}

impl DiagramPalette {
    pub fn render_svg(self, code: &str) -> Result<String, String> {
        let theme = rusty_mermaid::Theme {
            // The SVG renderer omits its background rect for WHITE. GPUI paints the card.
            background: DiagramColor::WHITE,
            node_fill: self.node,
            node_text: self.text,
            node_stroke: self.outline,
            edge_stroke: self.edge,
            edge_label_text: self.text,
            edge_label_bg: self.group,
            composite_fill: self.group,
            composite_stroke: self.outline,
            composite_label: self.text,
            subgraph_fill: self.group,
            subgraph_stroke: self.outline,
            subgraph_label: self.text,
            start_fill: self.edge,
            end_inner_fill: self.edge,
            note_fill: self.label_bg,
            note_text: self.label_text,
            note_stroke: self.edge,
            lifeline_stroke: self.outline,
            activation_fill: self.label_bg,
            activation_stroke: self.outline,
            muted_text: self.text,
            ..diagram_theme(self.dark)
        };
        render_with_theme(code, theme, Some((self.label_bg, self.label_text)))
    }
}

#[derive(Debug, Default)]
struct MermaidInit {
    theme: Option<String>,
    theme_variables: std::collections::HashMap<String, serde_json::Value>,
}

fn find_balanced_braces(s: &str) -> Option<&str> {
    let start = s.find('{')?;
    let mut depth = 0usize;
    let mut in_quote: Option<char> = None;
    let mut escaped = false;
    for (idx, ch) in s[start..].char_indices() {
        if let Some(q) = in_quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                in_quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => in_quote = Some(ch),
            '{' => depth += 1,
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(&s[start..start + idx + 1]);
                }
            }
            _ => {}
        }
    }
    None
}

fn normalize_lenient_json(raw: &str) -> String {
    // Pass 1: convert single-quoted strings to double-quoted JSON strings.
    let mut quoted = String::with_capacity(raw.len());
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '"' {
            quoted.push(ch);
            i += 1;
            let mut esc = false;
            while i < chars.len() {
                let c = chars[i];
                quoted.push(c);
                i += 1;
                if esc {
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == '"' {
                    break;
                }
            }
        } else if ch == '\'' {
            quoted.push('"');
            i += 1;
            let mut esc = false;
            while i < chars.len() {
                let c = chars[i];
                i += 1;
                if esc {
                    if c == '\'' {
                        quoted.push('\'');
                    } else {
                        quoted.push('\\');
                        quoted.push(c);
                    }
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == '\'' {
                    break;
                } else if c == '"' {
                    quoted.push_str("\\\"");
                } else {
                    quoted.push(c);
                }
            }
            quoted.push('"');
        } else {
            quoted.push(ch);
            i += 1;
        }
    }

    // Pass 2: quote unquoted identifier keys before `:` and strip trailing commas.
    let qchars: Vec<char> = quoted.chars().collect();
    let mut out = String::with_capacity(quoted.len());
    let mut j = 0;
    let mut in_str = false;
    let mut esc = false;
    while j < qchars.len() {
        let c = qchars[j];
        if in_str {
            out.push(c);
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            j += 1;
            continue;
        }
        if c == '"' {
            in_str = true;
            out.push(c);
            j += 1;
            continue;
        }
        if c == ',' {
            let mut k = j + 1;
            while k < qchars.len() && qchars[k].is_whitespace() {
                k += 1;
            }
            if k < qchars.len() && (qchars[k] == '}' || qchars[k] == ']') {
                j += 1;
                continue;
            }
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let prev = out.trim_end().chars().last();
            if matches!(prev, Some('{') | Some(',')) {
                let start = j;
                while j < qchars.len()
                    && (qchars[j].is_ascii_alphanumeric() || qchars[j] == '_' || qchars[j] == '-')
                {
                    j += 1;
                }
                let mut k = j;
                while k < qchars.len() && qchars[k].is_whitespace() {
                    k += 1;
                }
                if k < qchars.len() && qchars[k] == ':' {
                    out.push('"');
                    for &kc in &qchars[start..j] {
                        out.push(kc);
                    }
                    out.push('"');
                    continue;
                }
                for &kc in &qchars[start..j] {
                    out.push(kc);
                }
                continue;
            }
        }
        out.push(c);
        j += 1;
    }
    out
}

fn parse_lenient_json_object(raw: &str) -> Option<serde_json::Value> {
    serde_json::from_str::<serde_json::Value>(raw)
        .ok()
        .or_else(|| {
            let normalized = normalize_lenient_json(raw);
            serde_json::from_str::<serde_json::Value>(&normalized).ok()
        })
}

fn parse_init_directive(code: &str) -> Option<MermaidInit> {
    let mut rest = code;
    while let Some(start) = rest.find("%%{") {
        let after_open = &rest[start + 3..];
        let Some(end_rel) = after_open.find("}%%") else {
            break;
        };
        let body = after_open[..end_rel].trim();
        let after_key = body
            .strip_prefix("init")
            .or_else(|| body.strip_prefix("\"init\""))
            .or_else(|| body.strip_prefix("'init'"));
        if let Some(after_kw) = after_key {
            let after_ws = after_kw.trim_start();
            if let Some(after_colon) = after_ws.strip_prefix(':') {
                if let Some(obj_str) = find_balanced_braces(after_colon.trim_start()) {
                    if let Some(serde_json::Value::Object(map)) = parse_lenient_json_object(obj_str) {
                        let theme = map
                            .get("theme")
                            .and_then(|v| v.as_str())
                            .map(|s| s.trim().to_string());
                        let theme_variables = map
                            .get("themeVariables")
                            .and_then(|v| v.as_object())
                            .map(|vars| {
                                vars.iter()
                                    .map(|(k, v)| (k.clone(), v.clone()))
                                    .collect()
                            })
                            .unwrap_or_default();
                        return Some(MermaidInit {
                            theme,
                            theme_variables,
                        });
                    }
                }
            }
        }
        rest = &after_open[end_rel + 3..];
    }
    None
}

fn blend_color(base: DiagramColor, target: DiagramColor, ratio: f64) -> DiagramColor {
    let t = ratio.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| -> u8 {
        ((f64::from(a) * (1.0 - t)) + (f64::from(b) * t))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    DiagramColor::rgba(
        mix(base.r, target.r),
        mix(base.g, target.g),
        mix(base.b, target.b),
        mix(base.a, target.a),
    )
}

fn apply_init_theme(
    theme: &mut rusty_mermaid::Theme,
    init: &MermaidInit,
    kind: Option<rusty_mermaid::DiagramKind>,
) -> Option<String> {
    if let Some(theme_name) = init.theme.as_deref() {
        match theme_name.to_ascii_lowercase().as_str() {
            "dark" => *theme = mermaid_theme(true),
            "default" => *theme = diagram_theme(false),
            "forest" => {
                *theme = diagram_theme(false);
                theme.node_fill = DiagramColor::rgb(0xcd, 0xe4, 0x98);
                theme.node_stroke = DiagramColor::rgb(0x13, 0x54, 0x0c);
                theme.node_text = DiagramColor::rgb(0x1f, 0x29, 0x37);
                theme.edge_stroke = DiagramColor::rgb(0x13, 0x54, 0x0c);
                theme.subgraph_fill = DiagramColor::rgb(0xe8, 0xf5, 0xe9);
                theme.subgraph_stroke = DiagramColor::rgb(0x6e, 0xaa, 0x5e);
            }
            "neutral" => {
                *theme = diagram_theme(false);
                theme.node_fill = DiagramColor::rgb(0xee, 0xee, 0xee);
                theme.node_stroke = DiagramColor::rgb(0x99, 0x99, 0x99);
                theme.node_text = DiagramColor::rgb(0x33, 0x33, 0x33);
                theme.edge_stroke = DiagramColor::rgb(0x66, 0x66, 0x66);
                theme.subgraph_fill = DiagramColor::rgb(0xf4, 0xf4, 0xf4);
                theme.subgraph_stroke = DiagramColor::rgb(0xbb, 0xbb, 0xbb);
            }
            _ => {}
        }
    }

    let var_color = |key: &str| -> Option<DiagramColor> {
        init.theme_variables
            .get(key)
            .and_then(|v| v.as_str())
            .and_then(rusty_mermaid_diagrams::common::styling::parse_css_color)
    };

    if let Some(c) = var_color("primaryColor") {
        theme.node_fill = c;
        theme.activation_fill = c;
    }
    if let Some(c) = var_color("mainBkg") {
        theme.node_fill = c;
    }
    if let Some(c) = var_color("primaryTextColor") {
        theme.node_text = c;
        theme.edge_label_text = c;
        theme.subgraph_label = c;
        theme.composite_label = c;
    } else if let Some(c) = var_color("textColor") {
        theme.node_text = c;
        theme.edge_label_text = c;
        theme.muted_text = c;
    }
    if let Some(c) = var_color("primaryBorderColor") {
        theme.node_stroke = c;
        theme.composite_stroke = c;
        theme.activation_stroke = c;
        theme.lifeline_stroke = c;
    }
    if let Some(c) = var_color("lineColor") {
        theme.edge_stroke = c;
        theme.divider_stroke = c;
        theme.region_stroke = c;
        theme.start_fill = c;
    }
    if let Some(c) = var_color("secondaryColor") {
        theme.subgraph_fill = c;
        theme.composite_fill = c;
    } else if let Some(c) = var_color("tertiaryColor") {
        theme.subgraph_fill = c;
        theme.composite_fill = c;
    }
    if let Some(c) = var_color("clusterBkg") {
        theme.subgraph_fill = c;
        theme.composite_fill = c;
    }
    if let Some(c) = var_color("clusterBorder") {
        theme.subgraph_stroke = c;
        theme.composite_stroke = c;
    }
    if let Some(c) = var_color("edgeLabelBackground") {
        theme.edge_label_bg = DiagramColor { a: 255, ..c };
    }

    let note_bg_set = var_color("noteBkgColor");
    if let Some(c) = note_bg_set {
        theme.note_fill = c;
    }
    if let Some(c) = var_color("noteTextColor") {
        theme.note_text = c;
    }
    let note_border_set = var_color("noteBorderColor");
    if let Some(c) = note_border_set {
        theme.note_stroke = c;
    } else if note_bg_set.is_some() {
        theme.note_stroke = blend_color(theme.note_fill, theme.note_text, 0.3);
    }

    if matches!(kind, Some(rusty_mermaid::DiagramKind::Sequence)) {
        if let Some(c) = var_color("actorBkg") {
            theme.node_fill = c;
        }
        let actor_line_set = var_color("actorLineColor");
        if let Some(c) = var_color("actorBorder") {
            theme.node_stroke = c;
            if actor_line_set.is_none() {
                theme.lifeline_stroke = c;
            }
        }
        if let Some(c) = var_color("actorTextColor") {
            theme.node_text = c;
        }
        if let Some(c) = actor_line_set {
            theme.lifeline_stroke = c;
        }
        if let Some(c) = var_color("signalColor") {
            theme.edge_stroke = c;
        }
        if let Some(c) = var_color("signalTextColor") {
            theme.edge_label_text = c;
        }
        if let Some(c) = var_color("activationBkgColor") {
            theme.activation_fill = c;
        }
        if let Some(c) = var_color("activationBorderColor") {
            theme.activation_stroke = c;
        }
        if let Some(c) = var_color("labelBoxBkgColor") {
            theme.subgraph_fill = c;
        }
        if let Some(c) = var_color("labelBoxBorderColor") {
            theme.subgraph_stroke = c;
        }
        if let Some(c) = var_color("labelTextColor") {
            theme.subgraph_label = c;
        }
        if let Some(c) = var_color("loopTextColor") {
            theme.subgraph_label = c;
        }
    }

    if let Some(raw_fs) = init.theme_variables.get("fontSize").and_then(|v| {
        v.as_f64().or_else(|| {
            v.as_str()
                .and_then(|s| s.trim().trim_end_matches("px").trim().parse::<f64>().ok())
        })
    }) {
        if raw_fs.is_finite() && raw_fs > 0.0 {
            let fs = raw_fs.clamp(9.0, 28.0);
            theme.font_size_node = fs;
            theme.font_size_label = (fs - 1.0).max(10.0);
            theme.font_size_edge_label = (fs - 1.0).max(10.0);
            theme.font_size_small = (fs - 3.0).max(9.0);
            theme.font_size_title = fs + 2.0;
        }
    }

    init.theme_variables
        .get("fontFamily")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn render_with_theme(code: &str, mut theme: rusty_mermaid::Theme, caption: Option<(DiagramColor, DiagramColor)>) -> Result<String, String> {
    let init = parse_init_directive(code);
    let sanitized = sanitize_mermaid(code);
    let kind = rusty_mermaid::detect(&sanitized);
    use rusty_mermaid::DiagramKind::{Flowchart, State};
    if let Some((background, text)) = caption {
        if matches!(kind, Some(Flowchart | State)) {
            theme.edge_label_bg = DiagramColor { a: 255, ..background };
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
            let svg = rusty_mermaid::svg::SvgRenderer::with_theme(&theme).render_themed(&scene, &theme);
            (svg, bounds)
        })
    }));

    let (raw_svg, bounds) = match render_result {
        Ok(Ok(res)) => res,
        Ok(Err(e)) => return Err(format!("Mermaid render error: {:?}", e)),
        Err(_) => {
            return Err("Mermaid render error: diagram parsing panicked or is unsupported".to_string());
        }
    };

    let normalized = match bounds {
        Some(b) => apply_svg_bounds(&raw_svg, b, theme.padding.max(20.0)),
        None => raw_svg,
    };
    Ok(apply_texture_budget(&normalized, 1000.0))
}

/// Clamps the default width and height of an SVG to a texture budget (max_dimension),
/// while preserving the full viewBox coordinate fidelity and aspect ratio.
pub fn apply_texture_budget(svg: &str, max_dimension: f64) -> String {
    let header_start = match svg.find("<svg") {
        Some(idx) => idx,
        None => return svg.to_string(),
    };
    let header_end = match svg[header_start..].find('>') {
        Some(idx) => header_start + idx + 1,
        None => return svg.to_string(),
    };
    let header = &svg[header_start..header_end];

    let w_str = extract_attr(header, "width=");
    let h_str = extract_attr(header, "height=");

    if let (Some(w_val), Some(h_val)) = (w_str, h_str) {
        if let (Ok(w), Ok(h)) = (w_val.parse::<f64>(), h_val.parse::<f64>()) {
            let max_side = w.max(h);
            if max_side > max_dimension && max_side > 0.0 {
                let ratio = max_dimension / max_side;
                let budgeted_w = w * ratio;
                let budgeted_h = h * ratio;

                let mut new_header = header.to_string();
                new_header = replace_attr(&new_header, "width=", &format!("{:.2}", budgeted_w));
                new_header = replace_attr(&new_header, "height=", &format!("{:.2}", budgeted_h));

                return format!("{}{}{}", &svg[..header_start], new_header, &svg[header_end..]);
            }
        }
    }

    svg.to_string()
}

fn replace_attr(header: &str, attr_prefix: &str, new_value: &str) -> String {
    if let Some(idx) = header.find(attr_prefix) {
        let quote_start = idx + attr_prefix.len();
        if let Some(quote_char) = header.as_bytes().get(quote_start).map(|&b| b as char) {
            if quote_char == '"' || quote_char == '\'' {
                let rest = &header[quote_start + 1..];
                if let Some(quote_end) = rest.find(quote_char) {
                    let end_pos = quote_start + 1 + quote_end + 1;
                    return format!(
                        "{}{}{}{}{}{}",
                        &header[..idx],
                        attr_prefix,
                        quote_char,
                        new_value,
                        quote_char,
                        &header[end_pos..]
                    );
                }
            }
        }
    }
    header.to_string()
}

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
        Self { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 }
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
        Self { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: tx, f: ty }
    }

    fn scale(sx: f64, sy: f64) -> Self {
        Self { a: sx, b: 0.0, c: 0.0, d: sy, e: 0.0, f: 0.0 }
    }

    fn rotate(degrees: f64, cx: f64, cy: f64) -> Self {
        let rad = degrees.to_radians();
        let (sin, cos) = rad.sin_cos();
        let rot = Self { a: cos, b: sin, c: -sin, d: cos, e: 0.0, f: 0.0 };
        Self::translate(cx, cy).mul(rot).mul(Self::translate(-cx, -cy))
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

struct Bounds {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl Bounds {
    fn new() -> Self {
        Self {
            min_x: f64::INFINITY,
            min_y: f64::INFINITY,
            max_x: f64::NEG_INFINITY,
            max_y: f64::NEG_INFINITY,
        }
    }

    fn include_point(&mut self, p: rusty_mermaid_core::Point) {
        if p.x.is_finite() && p.y.is_finite() {
            self.min_x = self.min_x.min(p.x);
            self.min_y = self.min_y.min(p.y);
            self.max_x = self.max_x.max(p.x);
            self.max_y = self.max_y.max(p.y);
        }
    }

    fn include_point_margin(&mut self, p: rusty_mermaid_core::Point, margin: f64) {
        if p.x.is_finite() && p.y.is_finite() {
            let m = if margin.is_finite() && margin > 0.0 { margin } else { 0.0 };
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

    fn finish(self) -> Option<(f64, f64, f64, f64)> {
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
    if rx <= 1e-9 || ry <= 1e-9 || ((from.x - to.x).abs() <= 1e-9 && (from.y - to.y).abs() <= 1e-9) {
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
    let coef = if den > 1e-12 { sign * (num / den).sqrt() } else { 0.0 };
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
        Primitive::Circle { center, radius, style } => {
            let half_sw = if style.has_explicit_stroke() {
                style.resolved_stroke_width(theme) * 0.5
            } else {
                0.0
            };
            let r = radius.abs() + half_sw;
            bounds.include_rect_xf(center.x - r, center.y - r, center.x + r, center.y + r, xf);
        }
        Primitive::Ellipse { center, rx, ry, style } => {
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
        Primitive::Path { segments, style, marker_start, marker_end } => {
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
                    PathSegment::ArcTo { rx, ry, rotation, large_arc, sweep, to } => {
                        include_svg_arc_xf(bounds, cur, rx, ry, rotation, large_arc, sweep, to, xf, half_sw);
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
        Primitive::Arc { center, inner_r, outer_r, start_angle, end_angle, style } => {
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
        Primitive::Text { position, content, anchor, style } => {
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
        Primitive::Group { transform, children } => {
            let child_xf = xf.compose(*transform);
            for child in children {
                accumulate_primitive(child, child_xf, theme, bounds);
            }
        }
    }
}

fn scene_content_bounds(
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

fn apply_svg_bounds(svg: &str, bounds: (f64, f64, f64, f64), padding: f64) -> String {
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

fn extract_attr<'a>(s: &'a str, attr_prefix: &str) -> Option<&'a str> {
    let idx = s.find(attr_prefix)?;
    let quote_start = idx + attr_prefix.len();
    let quote_char = *s.as_bytes().get(quote_start)? as char;
    if quote_char != '"' && quote_char != '\'' {
        return None;
    }
    let rest = &s[quote_start + 1..];
    let quote_end = rest.find(quote_char)?;
    Some(&rest[..quote_end])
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

fn find_root_svg_tag(svg: &str) -> Option<(usize, usize, &str)> {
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

fn get_tag_attr<'a>(tag: &'a str, attr_name: &str) -> Option<&'a str> {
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

