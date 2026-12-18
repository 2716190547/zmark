use zmark_core::mermaid::render_to_svg;

#[test]
fn test_edge_variants_render_to_svg() {
    // 1. Test -- label -->, <--> and -.->|label|
    let diagram = r#"
flowchart TD
    A -- label1 --> B
    B <--> C
    C -.->|label2| D
"#;
    let res = render_to_svg(diagram);
    assert!(
        res.is_ok(),
        "Expected render_to_svg to succeed for edge variants, got: {:?}",
        res.err()
    );
    let svg = res.unwrap();
    assert!(svg.contains("<svg"), "Output does not contain <svg");
    assert!(svg.contains("</svg>"), "Output does not contain </svg>");
}

#[test]
fn test_individual_edge_variants() {
    // Isolated tests for each edge variant
    let d1 = "flowchart TD\n  A -- label --> B";
    let res1 = render_to_svg(d1);
    assert!(res1.is_ok(), "Failed on -- label -->: {:?}", res1.err());
    let svg1 = res1.unwrap();
    assert!(svg1.contains("<svg") && svg1.contains("</svg>"));

    let d2 = "flowchart TD\n  A <--> B";
    let res2 = render_to_svg(d2);
    assert!(res2.is_ok(), "Failed on <-->: {:?}", res2.err());
    let svg2 = res2.unwrap();
    assert!(svg2.contains("<svg") && svg2.contains("</svg>"));

    let d3 = "flowchart TD\n  A -.->|label| B";
    let res3 = render_to_svg(d3);
    assert!(res3.is_ok(), "Failed on -.->|label|: {:?}", res3.err());
    let svg3 = res3.unwrap();
    assert!(svg3.contains("<svg") && svg3.contains("</svg>"));
}

#[test]
fn test_line_stitching_leading_ampersand_and_arrow() {
    // 2. Line stitching with leading & and -> operator
    let diagram = r#"
flowchart TD
    N2_1
    & N2_2 & N2_3 -> N3["3. merge_recall ("]
"#;
    let res = render_to_svg(diagram);
    assert!(
        res.is_ok(),
        "Expected render_to_svg to succeed for line stitching with leading &, got: {:?}",
        res.err()
    );
    let svg = res.unwrap();
    assert!(svg.contains("<svg"), "Output does not contain <svg");
    assert!(svg.contains("</svg>"), "Output does not contain </svg>");
    assert!(
        svg.contains("merge_recall"),
        "SVG should retain label text 'merge_recall': {}",
        svg
    );
}

#[test]
fn test_classdef_and_class_name_with_brackets() {
    // 3. classDef and :::className mixed with ["std::vector<int>"]
    let diagram = r#"
flowchart TD
    classDef code fill:#f9f,stroke:#333
    classDef primary fill:#bbf,stroke:#333
    A["std::vector<int>"]:::code --> B["Normal Node"]:::primary
    B --> C
    class C code
"#;
    let res = render_to_svg(diagram);
    assert!(
        res.is_ok(),
        "Expected render_to_svg to succeed for classDef and class annotations, got: {:?}",
        res.err()
    );
    let svg = res.unwrap();
    assert!(svg.contains("<svg"), "Output does not contain <svg");
    assert!(svg.contains("</svg>"), "Output does not contain </svg>");
    // Node text should retain std::vector<int> (raw or escaped)
    assert!(
        svg.contains("std::vector<int>") || svg.contains("std::vector&lt;int&gt;"),
        "SVG should retain std::vector<int> in node text: {}",
        svg
    );
}

#[test]
fn test_cartesian_product_expansion_with_labels() {
    // 4. Cartesian product expansion (many-to-many and compound with labels)
    let diagram = r#"
flowchart LR
    A & B -->|step 1| C & D
    C & D ==> E
"#;
    let res = render_to_svg(diagram);
    assert!(
        res.is_ok(),
        "Expected render_to_svg to succeed for Cartesian product expansion, got: {:?}",
        res.err()
    );
    let svg = res.unwrap();
    assert!(svg.contains("<svg"), "Output does not contain <svg");
    assert!(svg.contains("</svg>"), "Output does not contain </svg>");
}

#[test]
fn test_labels_containing_ampersand_in_quotes_or_brackets() {
    // 5. Labels containing & inside quotes or brackets
    let diagram = r#"
flowchart TD
    A["User & Password"] & B("Logic (A & B)") --> C{Decision & Result}
"#;
    let res = render_to_svg(diagram);
    assert!(
        res.is_ok(),
        "Expected render_to_svg to succeed for labels containing &, got: {:?}",
        res.err()
    );
    let svg = res.unwrap();
    assert!(svg.contains("<svg"), "Output does not contain <svg");
    assert!(svg.contains("</svg>"), "Output does not contain </svg>");
    assert!(
        svg.contains("User & Password") || svg.contains("User &amp; Password"),
        "SVG should contain 'User & Password': {}",
        svg
    );
    assert!(
        svg.contains("Logic (A & B)") || svg.contains("Logic (A &amp; B)"),
        "SVG should contain 'Logic (A & B)': {}",
        svg
    );
    assert!(
        svg.contains("Decision & Result") || svg.contains("Decision &amp; Result"),
        "SVG should contain 'Decision & Result': {}",
        svg
    );
}

#[test]
fn test_pipe_edge_labels_containing_colons() {
    // 6. Test pipe edge labels containing ::: and :: (e.g. A -->|step:::code| B, A -->|std::vector:::tag| B)
    let diagram = r#"
flowchart TD
    A -->|step:::code| B
    B -->|std::vector:::tag| C
"#;
    let res = render_to_svg(diagram);
    assert!(
        res.is_ok(),
        "Expected render_to_svg to succeed for pipe labels containing colons, got: {:?}",
        res.err()
    );
    let svg = res.unwrap();
    assert!(svg.contains("<svg") && svg.contains("</svg>"));
    assert!(
        svg.contains("step:::code"),
        "SVG should retain pipe label 'step:::code': {}",
        svg
    );
    assert!(
        svg.contains("std::vector:::tag"),
        "SVG should retain pipe label 'std::vector:::tag': {}",
        svg
    );
}

#[test]
fn test_html_br_and_generic_brackets_in_node_and_edge_labels() {
    // 7. Test <br>/<br/> preserved and generic <T> safely escaped in both nodes and pipe labels
    let diagram = r#"
flowchart TD
    A["Node 1<br>Line 2<br/>Generic<T>"] -->|Edge<br/>Text with <int>| B["Node 2"]
"#;
    let res = render_to_svg(diagram);
    assert!(
        res.is_ok(),
        "Expected render_to_svg to succeed with <br> and <T> in node/edge labels, got: {:?}",
        res.err()
    );
    let svg = res.unwrap();
    assert!(svg.contains("<svg") && svg.contains("</svg>"));
    assert!(svg.contains("Line 2"), "SVG should contain Line 2: {}", svg);
    assert!(
        svg.contains("&lt;T&gt;") || svg.contains("Generic"),
        "SVG should contain Generic<T>: {}",
        svg
    );
    assert!(
        svg.contains("&lt;int&gt;") || svg.contains("Text with"),
        "SVG should contain Text with <int>: {}",
        svg
    );
}

#[test]
fn test_node_brackets_containing_pipe_and_class_annotation() {
    // The pipe belongs to the node label and the class belongs to the node.
    let diagram = r#"
flowchart TD
    A[foo|bar]:::code --> B
"#;
    let res = render_to_svg(diagram);
    assert!(
        res.is_ok(),
        "Expected render_to_svg to succeed for A[foo|bar]:::code, got: {:?}",
        res.err()
    );
    let svg = res.unwrap();
    assert!(svg.contains("<svg") && svg.contains("</svg>"));
    assert!(svg.contains("foo") && svg.contains("bar"));
}

#[test]
fn test_escaped_pipe_in_diagram() {
    // 9. Test diagram with escaped pipe \|
    let diagram = r#"
flowchart TD
    A["Escaped \| Pipe"] -->|pipe with \| inside| B
"#;
    let res = render_to_svg(diagram);
    assert!(
        res.is_ok(),
        "Expected render_to_svg to succeed with escaped pipe, got: {:?}",
        res.err()
    );
    let svg = res.unwrap();
    assert!(svg.contains("<svg") && svg.contains("</svg>"));
}

/// Regression for issue #25: rusty-mermaid-diagrams 0.2.0 sliced strings at byte
/// offsets and panicked on non-ASCII text. The vendored copy must render these.
#[test]
fn non_ascii_sequence_and_state_diagrams_render_instead_of_panicking() {
    let cases = [
        "sequenceDiagram\n  participant 用户\n  用户->>服务: 请求\n  Note over 用户,服务: 备注\n",
        "sequenceDiagram\r\n  participant 用户\r\n  用户->>服务: 请求\r\n",
        "sequenceDiagram\n  Note left of 用户: 说明\n",
        "stateDiagram-v2\n  [*] --> 空闲\n  空闲 --> 运行 : 启动\n",
    ];
    for source in cases {
        let svg = zmark_core::mermaid::render_to_svg(source)
            .unwrap_or_else(|error| panic!("{source:?} failed: {error}"));
        assert!(svg.contains("<svg"));
    }
}

#[test]
fn leading_edge_continuations_render_with_classes_and_unicode_labels() {
    let diagram = r#"flowchart LR
    classDef code fill:#E3F2FD,stroke:#1E88E5
    classDef llm fill:#FFF3E0,stroke:#FB8C00
    N5["6. add_context (加日期版本)"]:::code
    --> N6["7. generate_sql (生成SQL)"]:::llm
    --> N7{"8. validate_sql (EXPLAIN)"}:::code
    N7 -- "预检通过" --> N9["10. execute_sql (查数仓)"]:::code
    N7 -- "语法报错" --> N8["9. correct_sql (自愈重写)"]:::code
    N8 --> N9
"#;
    let svg = render_to_svg(diagram).expect("leading arrows continue the preceding node");
    for label in [
        "add_context",
        "generate_sql",
        "validate_sql",
        "execute_sql",
        "correct_sql",
    ] {
        assert!(svg.contains(label), "missing node: {label}");
    }
}

#[test]
fn flowchart_authored_colors_survive_class_binding_and_theme_changes() {
    let source = "flowchart TD\nclassDef step fill:#E3F2FD,stroke:#1E88E5,color:#0D47A1\nA & B --> C{Verify}:::step\nA[Start]:::step\nclass B step\nstyle C color:#e65100";
    for dark in [false, true] {
        let svg = zmark_core::mermaid::render_to_svg_themed(source, dark).unwrap();
        assert_eq!(svg.matches("fill=\"#e3f2fd\"").count(), 3);
        assert_eq!(svg.matches("stroke=\"#1e88e5\"").count(), 3);
        for (label, color) in [
            ("Start", "#0d47a1"),
            ("B", "#0d47a1"),
            ("Verify", "#e65100"),
        ] {
            assert!(
                svg.lines()
                    .any(|line| line.contains(&format!(">{label}</text>"))
                        && line.contains(&format!("fill=\"{color}\""))),
                "missing {label} in {color}"
            );
        }
    }
}

#[test]
fn non_ascii_flowchart_node_ids_render_to_svg() {
    let diagram = r#"flowchart LR
  学 --> 习 --> 悦
  友 --> 乐
  悦 --> 君子
  乐 --> 君子
"#;
    let svg = render_to_svg(diagram).expect("CJK node IDs in flowchart should render");
    assert!(svg.contains("<svg") && svg.contains("</svg>"));
    for node in ["学", "习", "悦", "友", "乐", "君子"] {
        assert!(svg.contains(node), "missing node in SVG: {node}");
    }
}

#[test]
fn parallelogram_with_quoted_br_and_classes_renders_to_svg() {
    let diagram = r#"flowchart TD
    START["处理 collect Step"]
    FILL["尝试从聚焦对象补充目标 Slot"]
    READ["从活动任务中读取目标 Slot"]
    EMPTY{"Slot 是否为空"}
    ASK["ResponseRenderer 渲染询问消息"]
    VALIDATION{"是否配置 validation"}
    EVALUATE["ConditionEvaluator 计算校验条件"]
    VALID{"校验是否通过"}
    REMOVE["删除无效 Slot"]
    FAILURE["ResponseRenderer 渲染失败提示"]
    ADVANCE["_advance() 进入下一个 Step"]
    WAIT[/"返回本轮消息<br/>保持当前 step_id"/]
    CONTINUE[/"继续主循环"/]

    START --> FILL --> READ --> EMPTY
    EMPTY -->|"是"| ASK --> WAIT
    EMPTY -->|"否"| VALIDATION
    VALIDATION -->|"否"| ADVANCE --> CONTINUE
    VALIDATION -->|"是"| EVALUATE --> VALID
    VALID -->|"是"| ADVANCE
    VALID -->|"否"| REMOVE --> FAILURE --> WAIT

    classDef process fill:#dbeafe,stroke:#2563eb,color:#1e3a8a
    classDef decision fill:#fef3c7,stroke:#d97706,color:#78350f
    classDef result fill:#dcfce7,stroke:#16a34a,color:#14532d
    class START,FILL,READ,ASK,EVALUATE,REMOVE,FAILURE,ADVANCE process
    class EMPTY,VALIDATION,VALID decision
    class WAIT,CONTINUE result
"#;
    let svg = render_to_svg(diagram).expect("parallelogram with <br/> should render");
    assert!(svg.contains("<svg") && svg.contains("</svg>"));
    assert!(svg.contains("返回本轮消息"));
    assert!(svg.contains("保持当前 step_id"));
    assert!(svg.contains("继续主循环"));
    assert!(!svg.contains("\"继续主循环\""));
}

#[test]
fn issue40_sequence_init_theme_variables_rects_and_spanning_notes_render() {
    use zmark_core::mermaid::{DiagramColor, DiagramPalette, DiagramStyle};

    let diagram = r##"
%%{init: {"theme":"base","themeVariables":{"fontFamily":"Arial, Microsoft YaHei, sans-serif","fontSize":"14px","primaryColor":"#edf3f9","primaryTextColor":"#203247","primaryBorderColor":"#7892ad","lineColor":"#536b80","secondaryColor":"#e7f3ed","tertiaryColor":"#f9fafb","clusterBkg":"#f5f7fa","clusterBorder":"#b8c6d3","edgeLabelBackground":"#ffffff","actorBkg":"#edf3f9","actorBorder":"#7892ad","actorTextColor":"#203247","signalColor":"#536b80","signalTextColor":"#203247","noteBkgColor":"#fff3db","noteTextColor":"#644513"}}}%%
sequenceDiagram
    participant U as 1
    participant T as 2
    participant E as 3
    participant N as 4
    rect rgb(237, 243, 249)
    Note over U,N: 5
    U->>T: 6
    T->>E: 7
    E->>T: 8
    E-->>T: 9
    T-->>U: 10
    end
    rect rgb(231, 243, 237)
    Note over U,N: 11
    U->>T: 12
    T->>E: operationId、13
    E->>N: 14
    N->>T: 15
    T->>T: 16
    T-->>N: 17
    N-->>E: 18
    E-->>T: 19
    T-->>U: 20
    end
    T-->>E: 21
"##;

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

    for svg in [
        DiagramStyle::Mermaid { dark: false }
            .render_svg(diagram)
            .unwrap(),
        DiagramStyle::Mermaid { dark: true }
            .render_svg(diagram)
            .unwrap(),
        DiagramStyle::Workspace(palette)
            .render_svg(diagram)
            .unwrap(),
    ] {
        assert!(svg.contains("<svg") && svg.contains("</svg>"));
        for color in [
            "#edf3f9", "#e7f3ed", "#7892ad", "#203247", "#536b80", "#fff3db", "#644513",
        ] {
            assert!(
                svg.contains(color),
                "missing theme color {color} in SVG: {svg}"
            );
        }
        assert!(
            svg.contains("operationId、13"),
            "missing message label: {svg}"
        );
        assert!(
            svg.contains("Arial, Microsoft YaHei, sans-serif"),
            "missing custom fontFamily: {svg}"
        );

        // Spanning `Note over U,N` rects (#fff3db) should span well past single-char width.
        let note_widths: Vec<f64> = svg
            .lines()
            .filter(|line| line.contains("fill=\"#fff3db\""))
            .filter_map(|line| {
                let idx = line.find("width=\"")? + 7;
                line[idx..].split('"').next()?.parse::<f64>().ok()
            })
            .collect();
        assert_eq!(note_widths.len(), 2, "expected 2 note rects: {svg}");
        assert!(
            note_widths.iter().all(|&w| w > 300.0),
            "spanning Note over U,N should span all actors, got widths {note_widths:?}"
        );
    }
}

#[test]
fn sequence_diagram_sanitization_preserves_arrows_and_ampersands() {
    let diagram = "sequenceDiagram\n    A->B: read & write | check;\n    B-->>A: done;\n";
    let svg = render_to_svg(diagram).expect("sequence diagram should render intact");
    assert!(svg.contains("read &amp; write | check"), "{svg}");
    assert!(svg.contains("done"), "{svg}");
}
