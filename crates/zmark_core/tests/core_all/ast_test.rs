use zmark_core::ast::{parse_markdown, BlockElement, InlineItem};

#[test]
fn test_parse_headings_and_paragraphs_with_anchors() {
    let source = "# Heading 1\n\nThis is a paragraph with **bold** text.\n\n## Subheading\n\nSecond paragraph.";
    let doc = parse_markdown(source);

    assert_eq!(doc.blocks.len(), 4);
    assert_eq!(doc.anchors.len(), 4);

    // Block 0: Heading 1 on line 1
    match &doc.blocks[0] {
        BlockElement::Heading { level, content } => {
            assert_eq!(*level, 1);
            assert_eq!(content.0, vec![InlineItem::Text("Heading 1".into())]);
        }
        _ => panic!("Expected Heading"),
    }
    assert_eq!(doc.anchors[0].block_index, 0);
    assert_eq!(doc.anchors[0].source_line_start, 1);
    assert_eq!(doc.anchors[0].source_line_end, 1);

    // Block 1: Paragraph on line 3
    match &doc.blocks[1] {
        BlockElement::Paragraph(content) => {
            assert_eq!(content.0.len(), 3);
            assert_eq!(
                content.0[0],
                InlineItem::Text("This is a paragraph with ".into())
            );
            assert_eq!(content.0[1], InlineItem::Bold("bold".into()));
            assert_eq!(content.0[2], InlineItem::Text(" text.".into()));
        }
        _ => panic!("Expected Paragraph"),
    }
    assert_eq!(doc.anchors[1].source_line_start, 3);
    assert_eq!(doc.anchors[1].source_line_end, 3);

    // Block 2: Subheading on line 5
    assert_eq!(doc.anchors[2].source_line_start, 5);
    assert_eq!(doc.anchors[2].source_line_end, 5);

    // Block 3: Second paragraph on line 7
    assert_eq!(doc.anchors[3].source_line_start, 7);
    assert_eq!(doc.anchors[3].source_line_end, 7);
}

#[test]
fn test_parse_fenced_code_block() {
    let source = "```rust\nfn main() {\n    println!(\"hello\");\n}\n```";
    let doc = parse_markdown(source);

    assert_eq!(doc.blocks.len(), 1);
    match &doc.blocks[0] {
        BlockElement::FencedCode { lang, code } => {
            assert_eq!(lang.as_deref(), Some("rust"));
            assert_eq!(code.as_ref(), "fn main() {\n    println!(\"hello\");\n}\n");
        }
        _ => panic!("Expected FencedCode"),
    }
    assert_eq!(doc.anchors[0].source_line_start, 1);
    assert_eq!(doc.anchors[0].source_line_end, 5);
}

#[test]
fn test_parse_gfm_tasklist_and_table() {
    let source = "| Col A | Col B |\n|---|---|\n| 1 | 2 |\n\n- [x] Done\n- [ ] Todo";
    let doc = parse_markdown(source);

    assert_eq!(doc.blocks.len(), 2);

    // Table
    match &doc.blocks[0] {
        BlockElement::Table { headers, rows } => {
            assert_eq!(headers.len(), 2);
            assert_eq!(rows.len(), 1);
        }
        _ => panic!("Expected Table"),
    }
    assert_eq!(doc.anchors[0].source_line_start, 1);
    assert_eq!(doc.anchors[0].source_line_end, 3);

    // Task list
    match &doc.blocks[1] {
        BlockElement::List { ordered, items } => {
            assert!(!*ordered);
            assert_eq!(items.len(), 2);
            assert_eq!(items[0].checked, Some(true));
            assert_eq!(items[1].checked, Some(false));
        }
        _ => panic!("Expected List"),
    }
    assert_eq!(doc.anchors[1].source_line_start, 5);
    assert_eq!(doc.anchors[1].source_line_end, 6);
}

#[test]
fn test_parse_empty_and_rule() {
    let empty_doc = parse_markdown("");
    assert!(empty_doc.blocks.is_empty());
    assert!(empty_doc.anchors.is_empty());

    let rule_doc = parse_markdown("---\n\n***");
    assert_eq!(rule_doc.blocks.len(), 2);
    assert_eq!(rule_doc.blocks[0], BlockElement::Rule);
    assert_eq!(rule_doc.blocks[1], BlockElement::Rule);
    assert_eq!(rule_doc.anchors[0].source_line_start, 1);
    assert_eq!(rule_doc.anchors[1].source_line_start, 3);
}

#[test]
fn test_parse_links_and_images() {
    let source = "[Glide](https://github.com/glide \"Glide Title\")\n\n![Logo](./assets/logo.png)";
    let doc = parse_markdown(source);
    assert_eq!(doc.blocks.len(), 2);

    match &doc.blocks[0] {
        BlockElement::Paragraph(p) => {
            assert_eq!(
                p.0[0],
                InlineItem::Link {
                    text: "Glide".into(),
                    url: "https://github.com/glide".into(),
                    title: Some("Glide Title".into()),
                }
            );
        }
        _ => panic!("Expected Paragraph with Link"),
    }

    match &doc.blocks[1] {
        BlockElement::Paragraph(p) => {
            assert_eq!(
                p.0[0],
                InlineItem::Image {
                    alt: "Logo".into(),
                    url: "./assets/logo.png".into(),
                    title: None,
                    source_range: Some(
                        source.find("![Logo]").unwrap()
                            ..source.find("![Logo]").unwrap() + "![Logo](./assets/logo.png)".len()
                    ),
                }
            );
        }
        _ => panic!("Expected Paragraph with Image"),
    }
}

#[test]
fn test_parse_nested_lists_and_inline_styles() {
    let source = "- Parent item with **bold** and `code`\n  - Sub item 1\n  - Sub item 2 with [Link](https://example.com)\n    1. Deep ordered item\n- Second parent";
    let doc = parse_markdown(source);
    assert_eq!(doc.blocks.len(), 1);

    match &doc.blocks[0] {
        BlockElement::List { ordered, items } => {
            assert!(!*ordered);
            assert_eq!(items.len(), 2);
            match &items[0].body[0] {
                BlockElement::Paragraph(p) => {
                    assert_eq!(p.plain_text(), "Parent item with bold and code");
                    assert!(p.0.iter().any(|i| matches!(i, InlineItem::Bold(_))));
                    assert!(p.0.iter().any(|i| matches!(i, InlineItem::Code(_))));
                }
                _ => panic!("Expected Paragraph in items[0].body"),
            }

            let sub = items[0]
                .body
                .iter()
                .find(|b| matches!(b, BlockElement::List { .. }))
                .expect("sub_list expected");
            match sub {
                BlockElement::List {
                    ordered: sub_ord,
                    items: sub_items,
                } => {
                    assert!(!*sub_ord);
                    assert_eq!(sub_items.len(), 2);
                    match &sub_items[0].body[0] {
                        BlockElement::Paragraph(p) => assert_eq!(p.plain_text(), "Sub item 1"),
                        _ => panic!("Expected Paragraph in sub_items[0].body"),
                    }
                    match &sub_items[1].body[0] {
                        BlockElement::Paragraph(p) => {
                            assert!(p.0.iter().any(|i| matches!(i, InlineItem::Link { .. })))
                        }
                        _ => panic!("Expected Paragraph in sub_items[1].body"),
                    }

                    let deep = sub_items[1]
                        .body
                        .iter()
                        .find(|b| matches!(b, BlockElement::List { .. }))
                        .expect("deep sub_list expected");
                    match deep {
                        BlockElement::List {
                            ordered: deep_ord,
                            items: deep_items,
                        } => {
                            assert!(*deep_ord);
                            assert_eq!(deep_items.len(), 1);
                            match &deep_items[0].body[0] {
                                BlockElement::Paragraph(p) => {
                                    assert_eq!(p.plain_text(), "Deep ordered item")
                                }
                                _ => panic!("Expected Paragraph in deep_items[0].body"),
                            }
                        }
                        _ => panic!("Expected deep ordered List"),
                    }
                }
                _ => panic!("Expected sub List"),
            }

            match &items[1].body[0] {
                BlockElement::Paragraph(p) => assert_eq!(p.plain_text(), "Second parent"),
                _ => panic!("Expected Paragraph in items[1].body"),
            }
            assert!(items[1]
                .body
                .iter()
                .all(|b| !matches!(b, BlockElement::List { .. })));
        }
        _ => panic!("Expected List"),
    }
}

#[test]
fn image_source_ranges_identify_one_occurrence_and_reject_references() {
    use zmark_core::ast::image_source_target_range;
    let source = "前 ![D:别名](D:\\目录\\img\\(x\\).png \"D: title\") 后\r\n![x](D:\\img.png) ![x](D:\\img.png)\n\n![alt][id]\n\n[id]: D:\\dir\\img.png\n";
    let mut found = Vec::new();
    for (event, range) in pulldown_cmark::Parser::new(source).into_offset_iter() {
        if let pulldown_cmark::Event::Start(pulldown_cmark::Tag::Image { dest_url, .. }) = event {
            found.push((range, dest_url.to_string()));
        }
    }
    assert_eq!(found.len(), 4);
    let first = image_source_target_range(source, found[0].0.clone(), &found[0].1).unwrap();
    assert_eq!(&source[first], "D:\\目录\\img\\(x\\).png");
    let a = image_source_target_range(source, found[1].0.clone(), &found[1].1).unwrap();
    let b = image_source_target_range(source, found[2].0.clone(), &found[2].1).unwrap();
    assert_ne!(a, b);
    assert_eq!(&source[a], &source[b]);
    assert!(image_source_target_range(source, found[3].0.clone(), &found[3].1).is_none());
    assert!(image_source_target_range(source, found[0].0.clone(), "D:stale").is_none());
}

#[test]
fn parses_toc_markers_and_html_line_breaks_cleanly() {
    let source = "[toc]\n\n# Intro\n\n<br/>\n\nLine 1<br />Line 2\n\n[[TOC]]\n\n<div>raw</div>\n\n## Details";
    let doc = parse_markdown(source);

    assert_eq!(doc.blocks[0], BlockElement::TableOfContents);
    assert!(matches!(
        doc.blocks[1],
        BlockElement::Heading { level: 1, .. }
    ));
    assert_eq!(doc.blocks[2], BlockElement::Spacer { lines: 1 });
    match &doc.blocks[3] {
        BlockElement::Paragraph(inlines) => {
            assert_eq!(inlines.plain_text(), "Line 1\nLine 2");
            assert!(inlines.0.contains(&InlineItem::LineBreak));
        }
        other => panic!("expected paragraph with inline LineBreak, got {other:?}"),
    }
    assert_eq!(doc.blocks[4], BlockElement::TableOfContents);
    assert!(matches!(
        doc.blocks[5],
        BlockElement::Heading { level: 2, .. }
    ));
}

#[test]
fn link_char_ranges_handles_multibyte_inline_and_bare_urls() {
    let mut group = zmark_core::ast::InlineGroup::new();
    group.push(InlineItem::Text("中文 ".into()));
    group.push(InlineItem::Link {
        text: "文档".into(),
        url: "https://example.com/docs".into(),
        title: None,
    });
    group.push(InlineItem::Text(
        " 和 https://a.com?next=http://b.com 结束".into(),
    ));

    let ranges = group.link_char_ranges();
    assert_eq!(
        ranges,
        vec![
            (3..5, "https://example.com/docs".to_string()),
            (8..39, "https://a.com?next=http://b.com".to_string()),
        ]
    );
}
