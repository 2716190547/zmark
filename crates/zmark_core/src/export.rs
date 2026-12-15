use crate::ast::{BlockElement, HeadingItem, InlineGroup, InlineItem, ParsedDocument};

/// Render a parsed document into HTML snippet body.
pub fn render_html(doc: &ParsedDocument) -> String {
    let mut body_html = String::new();
    let has_toc = doc
        .blocks
        .iter()
        .any(|b| matches!(b, BlockElement::TableOfContents));
    let headings = if has_toc { doc.headings() } else { Vec::new() };
    for (block_idx, block) in doc.blocks.iter().enumerate() {
        render_block_with_context(block, Some(block_idx), &headings, &mut body_html);
    }
    body_html
}

/// Export a parsed document into a standalone single-file HTML document.
pub fn export_html(doc: &ParsedDocument, title: &str) -> String {
    export_html_with_options(
        doc,
        title,
        Some(820.0),
        crate::config::ReadingMode::Standard,
    )
}

/// Export a parsed document into a standalone single-file HTML document using an optional
/// centered reading column width (`None` exports full-width responsive content).
pub fn export_html_with_column_width(
    doc: &ParsedDocument,
    title: &str,
    max_column_width: Option<f32>,
) -> String {
    export_html_with_options(
        doc,
        title,
        max_column_width,
        crate::config::ReadingMode::Standard,
    )
}

/// Export a parsed document into a standalone single-file HTML document using the active
/// reading column width and [`ReadingMode`] typography preset.
pub fn export_html_with_options(
    doc: &ParsedDocument,
    title: &str,
    max_column_width: Option<f32>,
    reading_mode: crate::config::ReadingMode,
) -> String {
    let body_html = render_html(doc);
    let escaped_title = escape_html(title);
    let container_css = match max_column_width {
        Some(width) => {
            let px = crate::config::Preferences::sanitize_column_width(width).round() as u32;
            format!(".markdown-container {{\n    max-width: {px}px;\n    margin: 0 auto;\n}}")
        }
        None => ".markdown-container {\n    max-width: none;\n    margin: 0;\n}".to_string(),
    };
    let mode_css = reading_mode_export_css(reading_mode);
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<style>
{css}
{container_css}
{mode_css}
</style>
</head>
<body>
<div class="markdown-container">
{body}
</div>
</body>
</html>"#,
        title = escaped_title,
        css = EMBEDDED_TYPOGRAPHY_CSS,
        container_css = container_css,
        mode_css = mode_css,
        body = body_html,
    )
}

fn reading_mode_export_css(mode: crate::config::ReadingMode) -> &'static str {
    use crate::config::ReadingMode;
    match mode {
        ReadingMode::Standard => "",
        ReadingMode::Newsprint => {
            r#"
body {
    font-family: Georgia, "Songti SC", "Noto Serif SC", "Times New Roman", serif;
    line-height: 1.8;
}
h1 {
    text-align: center;
    border-bottom: none;
    padding-bottom: 0;
    margin-top: 2.2em;
    margin-bottom: 1.1em;
}
h1::after {
    content: "";
    display: block;
    width: 48px;
    height: 1px;
    background-color: var(--border-color);
    margin: 0.65em auto 0;
}
h2 {
    text-align: center;
    border-bottom: none;
    padding-bottom: 0;
    margin-top: 1.9em;
    margin-bottom: 0.8em;
}
blockquote {
    border-left-width: 2px;
    font-style: italic;
    background-color: transparent;
    padding: 0.25rem 1rem;
}
img {
    display: block;
    margin: 1.25rem auto;
}
"#
        }
        ReadingMode::Book => {
            r#"
body {
    font-family: Georgia, "Songti SC", "Noto Serif SC", "Times New Roman", serif;
    line-height: 1.9;
}
h1, h2 {
    border-bottom: none;
    padding-bottom: 0;
}
h1 {
    margin-top: 2.4em;
    margin-bottom: 0.9em;
}
h2 {
    margin-top: 2.0em;
    margin-bottom: 0.75em;
}
p, ul, ol, blockquote, table, pre {
    margin-bottom: 1.45rem;
}
blockquote {
    border-left-width: 2px;
    background-color: transparent;
    padding: 0.2rem 1rem;
}
hr {
    width: 120px;
    margin: 2.2rem auto;
}
img {
    display: block;
    margin: 1.4rem auto;
}
"#
        }
        ReadingMode::Compact => {
            r#"
body {
    line-height: 1.55;
}
h1 {
    font-size: 1.85rem;
    margin-top: 1.3em;
    margin-bottom: 0.45em;
}
h2 {
    font-size: 1.4rem;
    margin-top: 1.15em;
    margin-bottom: 0.4em;
}
h3 {
    font-size: 1.15rem;
    margin-top: 1.0em;
    margin-bottom: 0.35em;
}
p, ul, ol, blockquote, table, pre {
    margin-bottom: 0.85rem;
}
"#
        }
    }
}

fn render_block(block: &BlockElement, out: &mut String) {
    render_block_with_context(block, None, &[], out);
}

fn render_block_with_context(
    block: &BlockElement,
    top_block_idx: Option<usize>,
    headings: &[HeadingItem],
    out: &mut String,
) {
    match block {
        BlockElement::Heading { level, content } => {
            if let Some(idx) = top_block_idx {
                if !headings.is_empty() {
                    out.push_str(&format!("<a id=\"heading-{}\"></a>", idx));
                }
            }
            out.push_str(&format!("<h{}>", level));
            render_inline_group(content, out);
            out.push_str(&format!("</h{}>\n", level));
        }
        BlockElement::Paragraph(content) => {
            out.push_str("<p>");
            render_inline_group(content, out);
            out.push_str("</p>\n");
        }
        BlockElement::FencedCode { lang, code } => {
            out.push_str("<pre><code");
            if let Some(l) = lang {
                out.push_str(&format!(" class=\"language-{}\"", escape_html(l)));
            }
            out.push_str(">");
            out.push_str(&escape_html(code));
            out.push_str("</code></pre>\n");
        }
        BlockElement::BlockQuote(blocks) => {
            out.push_str("<blockquote>\n");
            for b in blocks {
                render_block(b, out);
            }
            out.push_str("</blockquote>\n");
        }
        BlockElement::List { ordered, items } => {
            let tag = if *ordered { "ol" } else { "ul" };
            out.push_str(&format!("<{}>\n", tag));
            for item in items {
                out.push_str("<li>");
                if let Some(checked) = item.checked {
                    if checked {
                        out.push_str("<input type=\"checkbox\" checked disabled> ");
                    } else {
                        out.push_str("<input type=\"checkbox\" disabled> ");
                    }
                }
                for child in &item.body {
                    render_block(child, out);
                }
                out.push_str("</li>\n");
            }
            out.push_str(&format!("</{}>\n", tag));
        }
        BlockElement::Table { headers, rows } => {
            out.push_str("<table>\n");
            if !headers.is_empty() {
                out.push_str("<thead>\n<tr>\n");
                for h in headers {
                    out.push_str("<th>");
                    render_inline_group(h, out);
                    out.push_str("</th>\n");
                }
                out.push_str("</tr>\n</thead>\n");
            }
            out.push_str("<tbody>\n");
            for row in rows {
                out.push_str("<tr>\n");
                for cell in row {
                    out.push_str("<td>");
                    render_inline_group(cell, out);
                    out.push_str("</td>\n");
                }
                out.push_str("</tr>\n");
            }
            out.push_str("</tbody>\n</table>\n");
        }
        BlockElement::TableOfContents => {
            if !headings.is_empty() {
                let min_lvl = headings.iter().map(|h| h.level).min().unwrap_or(1);
                out.push_str("<nav class=\"zmark-toc\"><ul>\n");
                for h in headings {
                    let indent = h.level.saturating_sub(min_lvl) as usize * 16;
                    out.push_str(&format!(
                        "<li style=\"margin-left: {}px;\"><a href=\"#heading-{}\">{}</a></li>\n",
                        indent,
                        h.block_index,
                        escape_html(&h.text)
                    ));
                }
                out.push_str("</ul></nav>\n");
            }
        }
        BlockElement::Spacer { lines } => {
            for _ in 0..*lines {
                out.push_str("<br>\n");
            }
        }
        BlockElement::Rule => {
            out.push_str("<hr>\n");
        }
    }
}

fn render_inline_group(group: &InlineGroup, out: &mut String) {
    for item in &group.0 {
        match item {
            InlineItem::Text(s) => out.push_str(&escape_html(s)),
            InlineItem::Bold(s) => {
                out.push_str("<strong>");
                out.push_str(&escape_html(s));
                out.push_str("</strong>");
            }
            InlineItem::Italic(s) => {
                out.push_str("<em>");
                out.push_str(&escape_html(s));
                out.push_str("</em>");
            }
            InlineItem::Strikethrough(s) => {
                out.push_str("<del>");
                out.push_str(&escape_html(s));
                out.push_str("</del>");
            }
            InlineItem::Code(s) => {
                out.push_str("<code>");
                out.push_str(&escape_html(s));
                out.push_str("</code>");
            }
            InlineItem::Link { text, url, title } => {
                if !safe_link_url(url) {
                    out.push_str(&escape_html(text));
                    continue;
                }
                out.push_str(&format!("<a href=\"{}\"", escape_html(url)));
                if let Some(t) = title {
                    out.push_str(&format!(" title=\"{}\"", escape_html(t)));
                }
                out.push_str(">");
                out.push_str(&escape_html(text));
                out.push_str("</a>");
            }
            InlineItem::Image {
                alt, url, title, ..
            } => {
                out.push_str(&format!(
                    "<img src=\"{}\" alt=\"{}\"",
                    escape_html(url),
                    escape_html(alt)
                ));
                if let Some(t) = title {
                    out.push_str(&format!(" title=\"{}\"", escape_html(t)));
                }
                out.push_str(">");
            }
            InlineItem::LineBreak => out.push_str("<br>"),
        }
    }
}

fn safe_link_url(url: &str) -> bool {
    let url = url.trim();
    if url.chars().any(char::is_control) {
        return false;
    }
    let Some(colon) = url.find(':') else {
        return true;
    };
    let before_colon = &url[..colon];
    if before_colon.contains(['/', '?', '#']) {
        return true;
    }
    matches!(
        before_colon.to_ascii_lowercase().as_str(),
        "http" | "https" | "mailto"
    )
}

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

const EMBEDDED_TYPOGRAPHY_CSS: &str = r#"
:root {
    --bg-color: #ffffff;
    --text-color: #1a1a1a;
    --text-muted: #666666;
    --border-color: #e5e7eb;
    --code-bg: #f3f4f6;
    --accent-color: #0284c7;
}

@media (prefers-color-scheme: dark) {
    :root {
        --bg-color: #121212;
        --text-color: #e2e8f0;
        --text-muted: #94a3b8;
        --border-color: #27272a;
        --code-bg: #1e1e24;
        --accent-color: #38bdf8;
    }
}

body {
    background-color: var(--bg-color);
    color: var(--text-color);
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif;
    font-size: 16px;
    line-height: 1.7;
    margin: 0;
    padding: 2rem 1.5rem;
}

h1, h2, h3, h4, h5, h6 {
    font-weight: 600;
    line-height: 1.3;
    margin-top: 1.8em;
    margin-bottom: 0.6em;
    color: var(--text-color);
}

h1 { font-size: 2.2rem; border-bottom: 1px solid var(--border-color); padding-bottom: 0.3em; }
h2 { font-size: 1.6rem; border-bottom: 1px solid var(--border-color); padding-bottom: 0.25em; }
h3 { font-size: 1.3rem; }

p, ul, ol, blockquote, table, pre {
    margin-top: 0;
    margin-bottom: 1.25rem;
}

a {
    color: var(--accent-color);
    text-decoration: none;
}
a:hover {
    text-decoration: underline;
}

code {
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
    font-size: 0.88em;
    background-color: var(--code-bg);
    padding: 0.2em 0.4em;
    border-radius: 4px;
}

pre {
    background-color: var(--code-bg);
    border: 1px solid var(--border-color);
    border-radius: 8px;
    padding: 1rem;
    overflow-x: auto;
}

pre code {
    padding: 0;
    background: transparent;
    font-size: 0.9em;
}

blockquote {
    border-left: 4px solid var(--accent-color);
    padding: 0.5rem 1rem;
    color: var(--text-muted);
    background-color: var(--code-bg);
    border-radius: 0 4px 4px 0;
}

table {
    width: 100%;
    border-collapse: collapse;
    margin-bottom: 1.5rem;
}

th, td {
    padding: 0.6rem 0.8rem;
    border: 1px solid var(--border-color);
    text-align: left;
}

th {
    background-color: var(--code-bg);
    font-weight: 600;
}

hr {
    border: none;
    border-top: 1px solid var(--border-color);
    margin: 2rem 0;
}

.zmark-toc {
    background-color: var(--code-bg);
    border: 1px solid var(--border-color);
    border-radius: 8px;
    padding: 0.75rem 1rem;
    margin: 1rem 0;
}

.zmark-toc ul {
    list-style: none;
    margin: 0;
    padding-left: 0;
}

.zmark-toc li {
    margin: 0.2rem 0;
}

@media print {
    body {
        padding: 0;
        background: transparent !important;
        color: #000000 !important;
    }
    .markdown-container {
        max-width: 100%;
    }
    pre, blockquote, table {
        page-break-inside: avoid;
    }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_html_with_fenced_code_arc_str() {
        let doc = crate::ast::parse_markdown("```rust\nfn main() {}\n```");
        let html = render_html(&doc);
        assert!(html.contains("<pre><code class=\"language-rust\">fn main() {}\n</code></pre>"));

        let standalone = export_html(&doc, "Test Document");
        assert!(standalone.contains("<title>Test Document</title>"));
        assert!(
            standalone.contains("<pre><code class=\"language-rust\">fn main() {}\n</code></pre>")
        );
    }
}
