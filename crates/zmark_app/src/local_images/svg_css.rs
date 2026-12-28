//! Normalizes modern SVG CSS features that `usvg`/`simplecss`/`svgtypes` do not support:
//! - CSS custom properties (`--name: value` and `var(--name[, fallback])`) resolved from the
//!   root `<svg>` cascade (including `:root`, `svg`, class/id/attribute selectors, and inline
//!   `style="..."` on `<svg>`).
//! - `color-mix(in srgb, <color1> [<pct1>%], <color2> [<pct2>%])` evaluated in premultiplied sRGB.
//! - Simple `:is(...)` / `:where(...)` selector expansion and standalone `:root` -> `svg`.
//! - Case-insensitive `currentcolor` normalized to SVG's case-sensitive `currentColor`.
//!
//! When an SVG uses none of these features, the original slice is returned untouched.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

const MAX_VAR_DEPTH: usize = 16;
const MAX_COLOR_MIX_DEPTH: usize = 8;
const MAX_EXPANDED_SELECTORS: usize = 32;
const MAX_VALUE_BYTES: usize = 64 * 1024;
const MAX_OUTPUT_BYTES: usize = super::MAX_INPUT_BYTES as usize;

#[derive(Clone, Debug)]
struct CustomProp {
    value: String,
    specificity: (u32, u32, u32),
    important: bool,
    order: usize,
}

#[derive(Clone, Copy, Debug)]
struct StyleBlock {
    content_start: usize,
    content_end: usize,
    is_css: bool,
}

#[derive(Clone, Debug)]
struct Rule<'a> {
    selectors: &'a str,
    declarations: &'a str,
}

#[derive(Clone, Debug)]
enum CssItem<'a> {
    AtRule(&'a str),
    Rule(Rule<'a>),
}

#[derive(Clone, Debug)]
struct Declaration<'a> {
    name: &'a str,
    value: &'a str,
    important: bool,
}

#[derive(Clone, Copy, Debug)]
struct Rgba {
    r: f64,
    g: f64,
    b: f64,
    a: f64,
}

pub(crate) fn normalize_svg_css(svg: &str) -> Cow<'_, str> {
    if !needs_normalization(svg) {
        return Cow::Borrowed(svg);
    }

    let Some(root) = find_root_svg_tag(svg) else {
        return Cow::Borrowed(svg);
    };
    let root_attrs = parse_xml_attributes(root.attrs_src);
    let style_blocks = find_style_blocks(svg);

    // Decode each CSS <style> block up front so both passes operate on identical unescaped CSS.
    let decoded_blocks: Vec<(StyleBlock, Option<String>)> = style_blocks
        .into_iter()
        .map(|block| {
            let decoded = if block.is_css {
                Some(decode_style_content(
                    &svg[block.content_start..block.content_end],
                ))
            } else {
                None
            };
            (block, decoded)
        })
        .collect();

    // Pass 1: Collect winning root-scoped CSS custom properties across all <style> blocks
    // plus the root <svg style="..."> attribute.
    let mut raw_vars: HashMap<String, CustomProp> = HashMap::new();
    let mut order = 0usize;
    let mut has_any_custom_prop_decl = false;

    for (_, decoded) in &decoded_blocks {
        let Some(css) = decoded.as_deref() else {
            continue;
        };
        for item in parse_css_items(css) {
            let CssItem::Rule(rule) = item else {
                continue;
            };
            let mut best_spec: Option<(u32, u32, u32)> = None;
            for selector in split_top_level(rule.selectors, ',') {
                let selector = selector.trim();
                if let Some(spec) = match_root_selector(selector, &root_attrs) {
                    best_spec = Some(best_spec.map_or(spec, |prev| prev.max(spec)));
                }
            }
            for decl in parse_declarations(rule.declarations) {
                if decl.name.starts_with("--") {
                    has_any_custom_prop_decl = true;
                    if let Some(specificity) = best_spec {
                        record_custom_prop(
                            &mut raw_vars,
                            decl.name,
                            decl.value,
                            specificity,
                            decl.important,
                            order,
                        );
                        order += 1;
                    }
                }
            }
        }
    }

    if let Some((_, inline_style)) = root_attrs.iter().find(|(k, _)| k == "style") {
        for decl in parse_declarations(inline_style) {
            if decl.name.starts_with("--") {
                has_any_custom_prop_decl = true;
                record_custom_prop(
                    &mut raw_vars,
                    decl.name,
                    decl.value,
                    (1, 0, 0),
                    decl.important,
                    order,
                );
                order += 1;
            }
        }
    }

    let resolved_vars = resolve_all_custom_props(&raw_vars);

    // Pass 2: Rewrite each CSS <style> block and track byte replacements.
    let mut replacements: Vec<(usize, usize, String)> = Vec::new();
    let mut changed = false;

    for (block, decoded) in &decoded_blocks {
        let Some(css) = decoded.as_deref() else {
            continue;
        };
        let Some(rewritten_css) = rewrite_stylesheet(css, &resolved_vars, has_any_custom_prop_decl)
        else {
            continue;
        };
        let escaped = escape_xml_text(&rewritten_css);
        if escaped != &svg[block.content_start..block.content_end] {
            replacements.push((block.content_start, block.content_end, escaped));
            changed = true;
        }
    }

    // Pass 3: Rewrite inline style="..." attributes outside <style> blocks when they contain
    // var(, color-mix(, or non-camelCase currentcolor.
    let style_ranges: Vec<(usize, usize)> = decoded_blocks
        .iter()
        .map(|(b, _)| (b.content_start, b.content_end))
        .collect();
    for (start, end, rewritten) in find_inline_style_rewrites(svg, &style_ranges, &resolved_vars) {
        replacements.push((start, end, rewritten));
        changed = true;
    }

    if !changed {
        return Cow::Borrowed(svg);
    }

    replacements.sort_by_key(|(start, _, _)| *start);
    let mut out = String::with_capacity(svg.len());
    let mut cursor = 0usize;
    for (start, end, text) in replacements {
        if start < cursor || end < start || end > svg.len() {
            return Cow::Borrowed(svg);
        }
        out.push_str(&svg[cursor..start]);
        out.push_str(&text);
        if out.len() > MAX_OUTPUT_BYTES {
            return Cow::Borrowed(svg);
        }
        cursor = end;
    }
    out.push_str(&svg[cursor..]);
    if out.len() > MAX_OUTPUT_BYTES {
        return Cow::Borrowed(svg);
    }
    Cow::Owned(out)
}

fn needs_normalization(svg: &str) -> bool {
    contains_ascii_ci(svg, "var(")
        || contains_ascii_ci(svg, "color-mix(")
        || contains_ascii_ci(svg, "light-dark(")
        || contains_non_canonical_currentcolor(svg)
        || (contains_ascii_ci(svg, "<style")
            && (contains_ascii_ci(svg, ":is(")
                || contains_ascii_ci(svg, ":where(")
                || contains_ascii_ci(svg, ":root")
                || svg.contains("--")))
}

fn contains_ascii_ci(haystack: &str, needle_lower: &str) -> bool {
    let hb = haystack.as_bytes();
    let nb = needle_lower.as_bytes();
    if nb.is_empty() || nb.len() > hb.len() {
        return false;
    }
    hb.windows(nb.len())
        .any(|w| w.iter().zip(nb).all(|(a, b)| a.to_ascii_lowercase() == *b))
}

fn contains_non_canonical_currentcolor(s: &str) -> bool {
    let bytes = s.as_bytes();
    let needle = b"currentcolor";
    if bytes.len() < needle.len() {
        return false;
    }
    let mut i = 0;
    while i + needle.len() <= bytes.len() {
        let slice = &bytes[i..i + needle.len()];
        if slice.eq_ignore_ascii_case(needle) && slice != b"currentColor" {
            return true;
        }
        i += 1;
    }
    false
}

struct RootTag<'a> {
    attrs_src: &'a str,
}

fn find_root_svg_tag(svg: &str) -> Option<RootTag<'_>> {
    let bytes = svg.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        if svg[i..].starts_with("<!--") {
            i = svg[i + 4..].find("-->").map(|p| i + 4 + p + 3)?;
            continue;
        }
        if svg[i..].starts_with("<?") {
            i = svg[i + 2..].find("?>").map(|p| i + 2 + p + 2)?;
            continue;
        }
        if svg[i..].starts_with("<![CDATA[") {
            i = svg[i + 9..].find("]]>").map(|p| i + 9 + p + 3)?;
            continue;
        }
        if svg[i..].starts_with("<!") {
            i = find_tag_end(svg, i + 2).map(|p| p + 1)?;
            continue;
        }
        let name_start = i + 1;
        let mut name_end = name_start;
        while name_end < bytes.len()
            && !bytes[name_end].is_ascii_whitespace()
            && bytes[name_end] != b'>'
            && bytes[name_end] != b'/'
        {
            name_end += 1;
        }
        let name = &svg[name_start..name_end];
        let tag_end = find_tag_end(svg, name_end)?;
        if name == "svg" || name.ends_with(":svg") {
            let mut attrs_end = tag_end;
            if attrs_end > name_end && bytes[attrs_end - 1] == b'/' {
                attrs_end -= 1;
            }
            return Some(RootTag {
                attrs_src: &svg[name_end..attrs_end],
            });
        }
        return None;
    }
    None
}

fn find_tag_end(svg: &str, from: usize) -> Option<usize> {
    let bytes = svg.as_bytes();
    let mut i = from;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => match b {
                b'"' | b'\'' => quote = Some(b),
                b'>' => return Some(i),
                _ => {}
            },
        }
        i += 1;
    }
    None
}

fn find_style_blocks(svg: &str) -> Vec<StyleBlock> {
    let mut blocks = Vec::new();
    let bytes = svg.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        if svg[i..].starts_with("<!--") {
            match svg[i + 4..].find("-->") {
                Some(p) => i += 4 + p + 3,
                None => break,
            }
            continue;
        }
        if svg[i..].starts_with("<![CDATA[") {
            match svg[i + 9..].find("]]>") {
                Some(p) => i += 9 + p + 3,
                None => break,
            }
            continue;
        }
        if svg[i..].starts_with("<?") {
            match svg[i + 2..].find("?>") {
                Some(p) => i += 2 + p + 2,
                None => break,
            }
            continue;
        }
        let name_start = i + 1;
        let mut name_end = name_start;
        while name_end < bytes.len()
            && !bytes[name_end].is_ascii_whitespace()
            && bytes[name_end] != b'>'
            && bytes[name_end] != b'/'
        {
            name_end += 1;
        }
        let name = &svg[name_start..name_end];
        if name == "style" || name.ends_with(":style") {
            let Some(open_end) = find_tag_end(svg, name_end) else {
                break;
            };
            if open_end > name_end && bytes[open_end - 1] == b'/' {
                i = open_end + 1;
                continue;
            }
            let attrs = parse_xml_attributes(&svg[name_end..open_end]);
            let is_css = attrs
                .iter()
                .find(|(k, _)| k == "type")
                .map_or(true, |(_, v)| v.trim().eq_ignore_ascii_case("text/css"));
            let content_start = open_end + 1;
            let Some(content_end) = find_style_close(svg, content_start, name) else {
                break;
            };
            blocks.push(StyleBlock {
                content_start,
                content_end,
                is_css,
            });
            i = svg[content_end..]
                .find('>')
                .map_or(bytes.len(), |p| content_end + p + 1);
            continue;
        }
        i = find_tag_end(svg, i + 1).map_or(bytes.len(), |p| p + 1);
    }
    blocks
}

fn find_style_close(svg: &str, from: usize, tag_name: &str) -> Option<usize> {
    let bytes = svg.as_bytes();
    let mut i = from;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        if svg[i..].starts_with("<![CDATA[") {
            match svg[i + 9..].find("]]>") {
                Some(p) => i += 9 + p + 3,
                None => return None,
            }
            continue;
        }
        if svg[i..].starts_with("<!--") {
            match svg[i + 4..].find("-->") {
                Some(p) => i += 4 + p + 3,
                None => return None,
            }
            continue;
        }
        if svg[i..].starts_with("</") {
            let rest = &svg[i + 2..];
            if let Some(after) = rest.strip_prefix(tag_name) {
                let first = after.as_bytes().first().copied();
                if matches!(
                    first,
                    Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r')
                ) {
                    return Some(i);
                }
            }
        }
        i += 1;
    }
    None
}

fn parse_xml_attributes(src: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
            && bytes[i] != b'>'
        {
            i += 1;
        }
        if i == name_start {
            break;
        }
        let name = &src[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let quote = bytes[i];
        if quote != b'"' && quote != b'\'' {
            continue;
        }
        i += 1;
        let val_start = i;
        while i < bytes.len() && bytes[i] != quote {
            i += 1;
        }
        let value = unescape_xml_entities(&src[val_start..i]);
        attrs.push((name.to_string(), value));
        if i < bytes.len() {
            i += 1;
        }
    }
    attrs
}

fn decode_style_content(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if let Some(rel) = raw[i..].find("<![CDATA[") {
            let cdata_start = i + rel;
            out.push_str(&unescape_xml_entities(&raw[i..cdata_start]));
            let body_start = cdata_start + 9;
            if let Some(end_rel) = raw[body_start..].find("]]>") {
                out.push_str(&raw[body_start..body_start + end_rel]);
                i = body_start + end_rel + 3;
            } else {
                out.push_str(&raw[body_start..]);
                return out;
            }
        } else {
            out.push_str(&unescape_xml_entities(&raw[i..]));
            break;
        }
    }
    out
}

fn unescape_xml_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let bytes = input.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(semi_rel) = input[i + 1..].find(';') {
                let entity = &input[i + 1..i + 1 + semi_rel];
                let decoded = match entity {
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "amp" => Some('&'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                        u32::from_str_radix(&entity[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                    }
                    _ if entity.starts_with('#') => {
                        entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                    }
                    _ => None,
                };
                if let Some(ch) = decoded {
                    out.push(ch);
                    i += semi_rel + 2;
                    continue;
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn escape_xml_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_xml_attr(input: &str, quote: u8) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if quote == b'"' => out.push_str("&quot;"),
            '\'' if quote == b'\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn parse_css_items(css: &str) -> Vec<CssItem<'_>> {
    let mut items = Vec::new();
    let bytes = css.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        i = skip_ws_and_comments(css, i);
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b'@' {
            let start = i;
            let end = consume_at_rule(css, i);
            items.push(CssItem::AtRule(&css[start..end]));
            i = end;
            continue;
        }

        let sel_start = i;
        let Some(open_brace) = find_top_level_char(css, i, b'{') else {
            break;
        };
        let selectors = css[sel_start..open_brace].trim();
        let Some(close_brace) = find_matching_brace(css, open_brace) else {
            break;
        };
        let declarations = css[open_brace + 1..close_brace].trim();
        items.push(CssItem::Rule(Rule {
            selectors,
            declarations,
        }));
        i = close_brace + 1;
    }

    items
}

fn skip_ws_and_comments(s: &str, mut i: usize) -> usize {
    let bytes = s.as_bytes();
    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i = s[i + 2..].find("*/").map_or(bytes.len(), |p| i + 2 + p + 2);
            continue;
        }
        break;
    }
    i
}

fn consume_at_rule(css: &str, start: usize) -> usize {
    let bytes = css.as_bytes();
    let mut i = start;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i = css[i + 2..]
                .find("*/")
                .map_or(bytes.len(), |p| i + 2 + p + 2);
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b';' if paren == 0 && bracket == 0 => return i + 1,
            b'{' if paren == 0 && bracket == 0 => {
                return find_matching_brace(css, i).map_or(bytes.len(), |p| p + 1);
            }
            _ => {}
        }
        i += 1;
    }
    bytes.len()
}

fn find_top_level_char(s: &str, start: usize, target: u8) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = start;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i = s[i + 2..].find("*/").map_or(bytes.len(), |p| i + 2 + p + 2);
            continue;
        }
        if paren == 0 && bracket == 0 && b == target {
            return Some(i);
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_matching_brace(s: &str, open: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = open + 1;
    let mut depth = 1usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i = s[i + 2..].find("*/").map_or(bytes.len(), |p| i + 2 + p + 2);
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_matching_paren(s: &str, open: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = open + 1;
    let mut depth = 1usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i = s[i + 2..].find("*/").map_or(bytes.len(), |p| i + 2 + p + 2);
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_matching_bracket(s: &str, open: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = open + 1;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b']' => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

fn split_top_level(s: &str, delimiter: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let bytes = s.as_bytes();
    let delim = delimiter as u8;
    let mut start = 0usize;
    let mut i = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i = s[i + 2..].find("*/").map_or(bytes.len(), |p| i + 2 + p + 2);
            continue;
        }
        if paren == 0 && bracket == 0 && brace == 0 && b == delim {
            parts.push(&s[start..i]);
            start = i + 1;
        } else {
            match b {
                b'"' | b'\'' => quote = Some(b),
                b'(' => paren += 1,
                b')' => paren = paren.saturating_sub(1),
                b'[' => bracket += 1,
                b']' => bracket = bracket.saturating_sub(1),
                b'{' => brace += 1,
                b'}' => brace = brace.saturating_sub(1),
                _ => {}
            }
        }
        i += 1;
    }
    if start <= s.len() {
        parts.push(&s[start..]);
    }
    parts
}

fn strip_css_comments(s: &str) -> Cow<'_, str> {
    if !s.contains("/*") {
        return Cow::Borrowed(s);
    }
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                out.push_str(&s[i..i + 2]);
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            let ch = s[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i = s[i + 2..].find("*/").map_or(bytes.len(), |p| i + 2 + p + 2);
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    Cow::Owned(out)
}

fn parse_declarations(raw: &str) -> Vec<Declaration<'_>> {
    let mut out = Vec::new();
    for part in split_top_level(raw, ';') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(colon) = find_top_level_char(trimmed, 0, b':') else {
            continue;
        };
        let name = trimmed[..colon].trim();
        let mut value = trimmed[colon + 1..].trim();
        if name.is_empty() {
            continue;
        }
        let mut important = false;
        if let Some(bang) = value.rfind('!') {
            if value[bang + 1..].trim().eq_ignore_ascii_case("important") {
                important = true;
                value = value[..bang].trim();
            }
        }
        out.push(Declaration {
            name,
            value,
            important,
        });
    }
    out
}

fn record_custom_prop(
    vars: &mut HashMap<String, CustomProp>,
    name: &str,
    value: &str,
    specificity: (u32, u32, u32),
    important: bool,
    order: usize,
) {
    let clean_value = strip_css_comments(value).trim().to_string();
    let should_replace = match vars.get(name) {
        None => true,
        Some(prev) => {
            if important != prev.important {
                important
            } else if specificity != prev.specificity {
                specificity > prev.specificity
            } else {
                order >= prev.order
            }
        }
    };
    if should_replace {
        vars.insert(
            name.to_string(),
            CustomProp {
                value: clean_value,
                specificity,
                important,
                order,
            },
        );
    }
}

fn resolve_all_custom_props(raw: &HashMap<String, CustomProp>) -> HashMap<String, String> {
    let mut resolved = HashMap::with_capacity(raw.len());
    let mut visiting = HashSet::new();
    for name in raw.keys() {
        let val = resolve_custom_prop(name, raw, &mut resolved, &mut visiting, 0);
        resolved.insert(name.clone(), val);
    }
    resolved
}

fn resolve_custom_prop(
    name: &str,
    raw: &HashMap<String, CustomProp>,
    resolved: &mut HashMap<String, String>,
    visiting: &mut HashSet<String>,
    depth: usize,
) -> String {
    if let Some(done) = resolved.get(name) {
        return done.clone();
    }
    if depth >= MAX_VAR_DEPTH || !visiting.insert(name.to_string()) {
        return String::new();
    }
    let val = raw.get(name).map_or("", |p| p.value.as_str());
    let expanded = substitute_vars_with_resolver(val, depth + 1, &mut |var_name, next_depth| {
        if raw.contains_key(var_name) {
            Some(resolve_custom_prop(
                var_name, raw, resolved, visiting, next_depth,
            ))
        } else {
            None
        }
    });
    visiting.remove(name);
    resolved.insert(name.to_string(), expanded.clone());
    expanded
}

fn substitute_vars(value: &str, vars: &HashMap<String, String>) -> String {
    substitute_vars_with_resolver(value, 0, &mut |name, _| vars.get(name).cloned())
}

fn substitute_vars_with_resolver(
    input: &str,
    depth: usize,
    lookup: &mut impl FnMut(&str, usize) -> Option<String>,
) -> String {
    if depth >= MAX_VAR_DEPTH || !contains_ascii_ci(input, "var(") {
        return input.to_string();
    }
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                out.push_str(&input[i..i + 2]);
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            let ch = input[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            out.push(b as char);
            i += 1;
            continue;
        }
        if i + 4 <= bytes.len()
            && bytes[i..i + 4].eq_ignore_ascii_case(b"var(")
            && !is_ident_char_before(bytes, i)
        {
            if let Some(close) = find_matching_paren(input, i + 3) {
                let inner = input[i + 4..close].trim();
                let (var_name, fallback) = split_first_top_level_comma(inner);
                let var_name = var_name.trim();
                if var_name.starts_with("--") {
                    if let Some(val) = lookup(var_name, depth + 1) {
                        if !val.trim().is_empty() {
                            if out.len() + val.len() <= MAX_VALUE_BYTES {
                                out.push_str(&val);
                            } else {
                                out.push_str(&input[i..=close]);
                            }
                            i = close + 1;
                            continue;
                        }
                    }
                    if let Some(fb) = fallback {
                        let resolved_fb =
                            substitute_vars_with_resolver(fb.trim(), depth + 1, lookup);
                        if out.len() + resolved_fb.len() <= MAX_VALUE_BYTES {
                            out.push_str(&resolved_fb);
                        } else {
                            out.push_str(&input[i..=close]);
                        }
                        i = close + 1;
                        continue;
                    }
                }
                out.push_str(&input[i..=close]);
                i = close + 1;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn split_first_top_level_comma(s: &str) -> (&str, Option<&str>) {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b',' if paren == 0 && bracket == 0 => return (&s[..i], Some(&s[i + 1..])),
            _ => {}
        }
        i += 1;
    }
    (s, None)
}

fn is_ident_char_before(bytes: &[u8], idx: usize) -> bool {
    idx > 0 && is_ident_byte(bytes[idx - 1])
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

fn rewrite_stylesheet(
    css: &str,
    vars: &HashMap<String, String>,
    strip_custom_prop_decls: bool,
) -> Option<String> {
    let items = parse_css_items(css);
    let mut out = String::with_capacity(css.len());
    let mut any_change = strip_custom_prop_decls;

    for item in items {
        match item {
            CssItem::AtRule(at_rule) => {
                // Keep @font-face / @keyframes / etc. verbatim without failing on their bodies.
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(at_rule);
            }
            CssItem::Rule(rule) => {
                let mut decl_buf = String::new();
                for decl in parse_declarations(rule.declarations) {
                    if decl.name.starts_with("--") {
                        any_change = true;
                        continue;
                    }
                    let clean_val = strip_css_comments(decl.value);
                    let normalized = normalize_declaration_value(clean_val.trim(), vars);
                    if normalized != decl.value {
                        any_change = true;
                    }
                    if !decl_buf.is_empty() {
                        decl_buf.push(' ');
                    }
                    decl_buf.push_str(decl.name);
                    decl_buf.push_str(": ");
                    decl_buf.push_str(&normalized);
                    if decl.important {
                        decl_buf.push_str(" !important");
                    }
                    decl_buf.push(';');
                }
                if decl_buf.is_empty() {
                    any_change = true;
                    continue;
                }

                let expanded_selectors = expand_selector_list(rule.selectors);
                if expanded_selectors != rule.selectors {
                    any_change = true;
                }
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(&expanded_selectors);
                out.push_str(" { ");
                out.push_str(&decl_buf);
                out.push_str(" }");
                if out.len() > MAX_OUTPUT_BYTES {
                    return None;
                }
            }
        }
    }

    any_change.then_some(out)
}

fn normalize_declaration_value(value: &str, vars: &HashMap<String, String>) -> String {
    // draw.io embeds light-mode PNG labels. Match the canvas and vector colors
    // to those labels, including when the app itself uses a dark theme.
    let value = value.trim();
    let value = if value
        .get(..11)
        .is_some_and(|s| s.eq_ignore_ascii_case("light-dark("))
        && value.ends_with(')')
    {
        match split_top_level(&value[11..value.len() - 1], ',').as_slice() {
            [light, _] => light.trim(),
            _ => value,
        }
    } else {
        value
    };
    let mut cur = substitute_vars(value, vars);
    for _ in 0..MAX_COLOR_MIX_DEPTH {
        let next = evaluate_color_mix(&cur);
        if next == cur {
            break;
        }
        cur = next;
    }
    normalize_currentcolor(&cur)
}

fn normalize_currentcolor(input: &str) -> String {
    if !contains_non_canonical_currentcolor(input) {
        return input.to_string();
    }
    let bytes = input.as_bytes();
    let needle = b"currentcolor";
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                out.push_str(&input[i..i + 2]);
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            let ch = input[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            out.push(b as char);
            i += 1;
            continue;
        }
        if i + 4 <= bytes.len()
            && bytes[i..i + 4].eq_ignore_ascii_case(b"url(")
            && !is_ident_char_before(bytes, i)
        {
            if let Some(close) = find_matching_paren(input, i + 3) {
                out.push_str(&input[i..=close]);
                i = close + 1;
                continue;
            }
        }
        if i + needle.len() <= bytes.len()
            && bytes[i..i + needle.len()].eq_ignore_ascii_case(needle)
            && !is_ident_char_before(bytes, i)
            && !(i + needle.len() < bytes.len() && is_ident_byte(bytes[i + needle.len()]))
        {
            out.push_str("currentColor");
            i += needle.len();
            continue;
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn find_inline_style_rewrites(
    svg: &str,
    style_ranges: &[(usize, usize)],
    vars: &HashMap<String, String>,
) -> Vec<(usize, usize, String)> {
    let mut rewrites = Vec::new();
    let bytes = svg.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if let Some(&(_, end)) = style_ranges.iter().find(|&&(s, e)| i >= s && i < e) {
            i = end;
            continue;
        }
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        if svg[i..].starts_with("<!--") {
            match svg[i + 4..].find("-->") {
                Some(p) => i += 4 + p + 3,
                None => break,
            }
            continue;
        }
        if svg[i..].starts_with("<![CDATA[") {
            match svg[i + 9..].find("]]>") {
                Some(p) => i += 9 + p + 3,
                None => break,
            }
            continue;
        }
        if svg[i..].starts_with("<?") {
            match svg[i + 2..].find("?>") {
                Some(p) => i += 2 + p + 2,
                None => break,
            }
            continue;
        }
        if svg[i..].starts_with("</") || svg[i..].starts_with("<!") {
            i = find_tag_end(svg, i + 2).map_or(bytes.len(), |p| p + 1);
            continue;
        }
        let Some(tag_end) = find_tag_end(svg, i + 1) else {
            break;
        };
        let mut p = i + 1;
        while p < tag_end && !bytes[p].is_ascii_whitespace() && bytes[p] != b'/' {
            p += 1;
        }
        while p < tag_end {
            while p < tag_end && bytes[p].is_ascii_whitespace() {
                p += 1;
            }
            let name_start = p;
            while p < tag_end
                && !bytes[p].is_ascii_whitespace()
                && bytes[p] != b'='
                && bytes[p] != b'/'
            {
                p += 1;
            }
            let attr_name = &svg[name_start..p];
            while p < tag_end && bytes[p].is_ascii_whitespace() {
                p += 1;
            }
            if p >= tag_end || bytes[p] != b'=' {
                p += 1;
                continue;
            }
            p += 1;
            while p < tag_end && bytes[p].is_ascii_whitespace() {
                p += 1;
            }
            if p >= tag_end {
                break;
            }
            let quote = bytes[p];
            if quote != b'"' && quote != b'\'' {
                continue;
            }
            p += 1;
            let val_start = p;
            while p < tag_end && bytes[p] != quote {
                p += 1;
            }
            let val_end = p;
            if attr_name == "style" {
                let raw_val = &svg[val_start..val_end];
                if contains_ascii_ci(raw_val, "var(")
                    || contains_ascii_ci(raw_val, "color-mix(")
                    || contains_ascii_ci(raw_val, "light-dark(")
                    || contains_non_canonical_currentcolor(raw_val)
                {
                    let decoded = unescape_xml_entities(raw_val);
                    let mut rebuilt = String::new();
                    let mut modified = false;
                    for decl in parse_declarations(&decoded) {
                        if decl.name.starts_with("--") {
                            modified = true;
                            continue;
                        }
                        let norm = normalize_declaration_value(decl.value, vars);
                        if norm != decl.value {
                            modified = true;
                        }
                        if !rebuilt.is_empty() {
                            rebuilt.push(' ');
                        }
                        rebuilt.push_str(decl.name);
                        rebuilt.push_str(": ");
                        rebuilt.push_str(&norm);
                        if decl.important {
                            rebuilt.push_str(" !important");
                        }
                        rebuilt.push(';');
                    }
                    if modified {
                        rewrites.push((val_start, val_end, escape_xml_attr(&rebuilt, quote)));
                    }
                }
            }
            p += 1;
        }
        i = tag_end + 1;
    }

    rewrites
}

fn expand_selector_list(selector_list: &str) -> String {
    let mut expanded = Vec::new();
    for raw_sel in split_top_level(selector_list, ',') {
        let sel = replace_root_pseudo(raw_sel.trim());
        if sel.is_empty() {
            continue;
        }
        let branches = expand_is_where(&sel);
        for branch in branches {
            let trimmed = branch.trim();
            if !trimmed.is_empty() {
                expanded.push(trimmed.to_string());
            }
        }
    }
    expanded.join(", ")
}

fn replace_root_pseudo(selector: &str) -> String {
    if !contains_ascii_ci(selector, ":root") {
        return selector.to_string();
    }
    let bytes = selector.as_bytes();
    let mut out = String::with_capacity(selector.len());
    let mut i = 0usize;
    let mut bracket = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                out.push_str(&selector[i..i + 2]);
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            let ch = selector[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            out.push(b as char);
            i += 1;
            continue;
        }
        if b == b'[' {
            bracket += 1;
            out.push('[');
            i += 1;
            continue;
        }
        if b == b']' {
            bracket = bracket.saturating_sub(1);
            out.push(']');
            i += 1;
            continue;
        }
        if bracket == 0
            && i + 5 <= bytes.len()
            && bytes[i..i + 5].eq_ignore_ascii_case(b":root")
            && !(i + 5 < bytes.len() && is_ident_byte(bytes[i + 5]))
        {
            out.push_str("svg");
            i += 5;
            continue;
        }
        let ch = selector[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn expand_is_where(selector: &str) -> Vec<String> {
    let mut queue = vec![selector.to_string()];
    let mut finished = Vec::new();

    while let Some(current) = queue.pop() {
        if finished.len() + queue.len() >= MAX_EXPANDED_SELECTORS {
            finished.push(current);
            continue;
        }
        let Some((fn_start, open_paren, close_paren)) = find_is_or_where(&current) else {
            finished.push(current);
            continue;
        };
        let inner = &current[open_paren + 1..close_paren];
        let alts: Vec<&str> = split_top_level(inner, ',')
            .into_iter()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if alts.is_empty() || finished.len() + queue.len() + alts.len() > MAX_EXPANDED_SELECTORS {
            finished.push(current);
            continue;
        }
        let prefix = &current[..fn_start];
        let suffix = &current[close_paren + 1..];
        for alt in alts.into_iter().rev() {
            let mut combined = String::with_capacity(prefix.len() + alt.len() + suffix.len());
            combined.push_str(prefix);
            combined.push_str(alt);
            combined.push_str(suffix);
            queue.push(combined);
        }
    }

    finished
}

fn find_is_or_where(selector: &str) -> Option<(usize, usize, usize)> {
    let bytes = selector.as_bytes();
    let mut i = 0usize;
    let mut bracket = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b':' if bracket == 0 => {
                if i + 4 <= bytes.len() && bytes[i..i + 4].eq_ignore_ascii_case(b":is(") {
                    if let Some(close) = find_matching_paren(selector, i + 3) {
                        return Some((i, i + 3, close));
                    }
                }
                if i + 7 <= bytes.len() && bytes[i..i + 7].eq_ignore_ascii_case(b":where(") {
                    if let Some(close) = find_matching_paren(selector, i + 6) {
                        return Some((i, i + 6, close));
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Returns the specificity `(id, class/attr/pseudo, type)` if `selector` matches the root `<svg>`.
fn match_root_selector(selector: &str, root_attrs: &[(String, String)]) -> Option<(u32, u32, u32)> {
    let selector = selector.trim();
    if selector.is_empty() {
        return None;
    }
    // Reject selectors containing top-level combinators (whitespace, >, +, ~).
    if has_top_level_combinator(selector) {
        return None;
    }

    let bytes = selector.as_bytes();
    let mut i = 0usize;
    let mut spec = (0u32, 0u32, 0u32);

    // Optional type selector (`*` or `svg`).
    if i < bytes.len() && bytes[i] == b'*' {
        i += 1;
    } else if i < bytes.len() && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
        let start = i;
        while i < bytes.len() && is_ident_byte(bytes[i]) {
            i += 1;
        }
        let type_name = &selector[start..i];
        if !type_name.eq_ignore_ascii_case("svg") {
            return None;
        }
        spec.2 += 1;
    }

    while i < bytes.len() {
        match bytes[i] {
            b'#' => {
                i += 1;
                let start = i;
                while i < bytes.len() && is_ident_byte(bytes[i]) {
                    i += 1;
                }
                let id = &selector[start..i];
                if id.is_empty() || attr_value(root_attrs, "id") != Some(id) {
                    return None;
                }
                spec.0 += 1;
            }
            b'.' => {
                i += 1;
                let start = i;
                while i < bytes.len() && is_ident_byte(bytes[i]) {
                    i += 1;
                }
                let cls = &selector[start..i];
                let matches = !cls.is_empty()
                    && attr_value(root_attrs, "class")
                        .is_some_and(|classes| classes.split_ascii_whitespace().any(|c| c == cls));
                if !matches {
                    return None;
                }
                spec.1 += 1;
            }
            b'[' => {
                let close = find_matching_bracket(selector, i)?;
                if !match_attribute_selector(&selector[i + 1..close], root_attrs) {
                    return None;
                }
                spec.1 += 1;
                i = close + 1;
            }
            b':' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b':' {
                    return None;
                }
                i += 1;
                let start = i;
                while i < bytes.len() && is_ident_byte(bytes[i]) {
                    i += 1;
                }
                let pseudo = &selector[start..i];
                if i < bytes.len() && bytes[i] == b'(' {
                    let close = find_matching_paren(selector, i)?;
                    let inner = selector[i + 1..close].trim();
                    match pseudo.to_ascii_lowercase().as_str() {
                        "is" => {
                            let mut best: Option<(u32, u32, u32)> = None;
                            for alt in split_top_level(inner, ',') {
                                if let Some(s) = match_root_selector(alt, root_attrs) {
                                    best = Some(best.map_or(s, |p| p.max(s)));
                                }
                            }
                            let matched_spec = best?;
                            spec = add_spec(spec, matched_spec);
                        }
                        "where" => {
                            let matched = split_top_level(inner, ',')
                                .into_iter()
                                .any(|alt| match_root_selector(alt, root_attrs).is_some());
                            if !matched {
                                return None;
                            }
                        }
                        "not" => {
                            let mut best = (0u32, 0u32, 0u32);
                            for alt in split_top_level(inner, ',') {
                                if match_root_selector(alt, root_attrs).is_some() {
                                    return None;
                                }
                                // Keep simple specificity contribution when non-matching.
                                best = best.max(estimate_simple_spec(alt));
                            }
                            spec = add_spec(spec, best);
                        }
                        "lang" => {
                            let wanted = inner.trim_matches(|c| c == '"' || c == '\'');
                            let lang = attr_value(root_attrs, "lang")
                                .or_else(|| attr_value(root_attrs, "xml:lang"))?;
                            let ok = lang.eq_ignore_ascii_case(wanted)
                                || (lang.len() > wanted.len()
                                    && lang.as_bytes()[..wanted.len()]
                                        .eq_ignore_ascii_case(wanted.as_bytes())
                                    && lang.as_bytes()[wanted.len()] == b'-');
                            if !ok {
                                return None;
                            }
                            spec.1 += 1;
                        }
                        _ => return None,
                    }
                    i = close + 1;
                } else if pseudo.eq_ignore_ascii_case("root") {
                    spec.1 += 1;
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    }

    Some(spec)
}

fn estimate_simple_spec(selector: &str) -> (u32, u32, u32) {
    let mut spec = (0u32, 0u32, 0u32);
    for b in selector.bytes() {
        match b {
            b'#' => spec.0 += 1,
            b'.' | b'[' => spec.1 += 1,
            _ => {}
        }
    }
    spec
}

fn add_spec(a: (u32, u32, u32), b: (u32, u32, u32)) -> (u32, u32, u32) {
    (a.0 + b.0, a.1 + b.1, a.2 + b.2)
}

fn has_top_level_combinator(selector: &str) -> bool {
    let bytes = selector.as_bytes();
    let mut i = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'+' | b'~' if paren == 0 && bracket == 0 => {
                return true;
            }
            _ => {}
        }
        i += 1;
    }
    false
}

fn attr_value<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn match_attribute_selector(expr: &str, attrs: &[(String, String)]) -> bool {
    let expr = expr.trim();
    if expr.is_empty() {
        return false;
    }
    let bytes = expr.as_bytes();
    let mut i = 0usize;
    while i < bytes.len()
        && !bytes[i].is_ascii_whitespace()
        && !matches!(bytes[i], b'=' | b'~' | b'|' | b'^' | b'$' | b'*')
    {
        i += 1;
    }
    let name = &expr[..i];
    let Some(actual) = attr_value(attrs, name) else {
        return false;
    };
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() {
        return true;
    }
    let op = if expr[i..].starts_with("~=") {
        i += 2;
        "~="
    } else if expr[i..].starts_with("|=") {
        i += 2;
        "|="
    } else if expr[i..].starts_with("^=") {
        i += 2;
        "^="
    } else if expr[i..].starts_with("$=") {
        i += 2;
        "$="
    } else if expr[i..].starts_with("*=") {
        i += 2;
        "*="
    } else if expr[i..].starts_with('=') {
        i += 1;
        "="
    } else {
        return false;
    };
    let rest = expr[i..].trim();
    let (expected, case_insensitive) = if let Some(q) = rest.as_bytes().first().copied() {
        if q == b'"' || q == b'\'' {
            let Some(end_rel) = rest[1..].find(q as char) else {
                return false;
            };
            let val = &rest[1..1 + end_rel];
            let flag = rest[2 + end_rel..].trim();
            (val, flag.eq_ignore_ascii_case("i"))
        } else {
            let mut parts = rest.split_ascii_whitespace();
            let val = parts.next().unwrap_or("");
            let flag = parts.next().unwrap_or("");
            (val, flag.eq_ignore_ascii_case("i"))
        }
    } else {
        return false;
    };
    let eq = |a: &str, b: &str| {
        if case_insensitive {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        }
    };
    match op {
        "=" => eq(actual, expected),
        "~=" => actual.split_ascii_whitespace().any(|tok| eq(tok, expected)),
        "|=" => {
            eq(actual, expected)
                || (actual.len() > expected.len()
                    && actual.as_bytes()[expected.len()] == b'-'
                    && if case_insensitive {
                        actual.as_bytes()[..expected.len()]
                            .eq_ignore_ascii_case(expected.as_bytes())
                    } else {
                        actual.as_bytes()[..expected.len()] == *expected.as_bytes()
                    })
        }
        "^=" => {
            !expected.is_empty()
                && actual.len() >= expected.len()
                && if case_insensitive {
                    actual.as_bytes()[..expected.len()].eq_ignore_ascii_case(expected.as_bytes())
                } else {
                    actual.as_bytes()[..expected.len()] == *expected.as_bytes()
                }
        }
        "$=" => {
            !expected.is_empty()
                && actual.len() >= expected.len()
                && if case_insensitive {
                    actual.as_bytes()[actual.len() - expected.len()..]
                        .eq_ignore_ascii_case(expected.as_bytes())
                } else {
                    actual.as_bytes()[actual.len() - expected.len()..] == *expected.as_bytes()
                }
        }
        "*=" => {
            if expected.is_empty() {
                false
            } else if case_insensitive {
                contains_ascii_ci(actual, &expected.to_ascii_lowercase())
            } else {
                actual.contains(expected)
            }
        }
        _ => false,
    }
}

fn evaluate_color_mix(input: &str) -> String {
    if !contains_ascii_ci(input, "color-mix(") {
        return input.to_string();
    }
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                out.push_str(&input[i..i + 2]);
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            let ch = input[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            out.push(b as char);
            i += 1;
            continue;
        }
        if i + 10 <= bytes.len()
            && bytes[i..i + 10].eq_ignore_ascii_case(b"color-mix(")
            && !is_ident_char_before(bytes, i)
        {
            if let Some(close) = find_matching_paren(input, i + 9) {
                let inner = &input[i + 10..close];
                if let Some(mixed) = compute_color_mix(inner) {
                    out.push_str(&mixed);
                    i = close + 1;
                    continue;
                }
                out.push_str(&input[i..=close]);
                i = close + 1;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn compute_color_mix(inner: &str) -> Option<String> {
    let args = split_top_level(inner, ',');
    if args.len() != 3 {
        return None;
    }
    let space = args[0].split_ascii_whitespace().collect::<Vec<_>>();
    if space.len() != 2
        || !space[0].eq_ignore_ascii_case("in")
        || !space[1].eq_ignore_ascii_case("srgb")
    {
        return None;
    }
    let (c1, p1) = parse_color_and_percent(args[1].trim())?;
    let (c2, p2) = parse_color_and_percent(args[2].trim())?;

    let (p1, p2) = match (p1, p2) {
        (None, None) => (50.0, 50.0),
        (Some(a), None) => (a, (100.0 - a).max(0.0)),
        (None, Some(b)) => ((100.0 - b).max(0.0), b),
        (Some(a), Some(b)) => (a, b),
    };
    if !p1.is_finite() || !p2.is_finite() || p1 < 0.0 || p2 < 0.0 {
        return None;
    }
    let sum = p1 + p2;
    if sum <= 0.0 {
        return None;
    }
    let alpha_mult = if sum < 100.0 { sum / 100.0 } else { 1.0 };
    let w1 = p1 / sum;
    let w2 = p2 / sum;

    // Premultiplied sRGB interpolation per CSS Color 4.
    let interp_a = w1 * c1.a + w2 * c2.a;
    let out_a = (interp_a * alpha_mult).clamp(0.0, 1.0);
    let (r, g, b) = if interp_a > 0.0 {
        (
            ((w1 * c1.r * c1.a + w2 * c2.r * c2.a) / interp_a).clamp(0.0, 1.0),
            ((w1 * c1.g * c1.a + w2 * c2.g * c2.a) / interp_a).clamp(0.0, 1.0),
            ((w1 * c1.b * c1.a + w2 * c2.b * c2.a) / interp_a).clamp(0.0, 1.0),
        )
    } else {
        (0.0, 0.0, 0.0)
    };
    let rb = (r * 255.0).round() as u8;
    let gb = (g * 255.0).round() as u8;
    let bb = (b * 255.0).round() as u8;
    if out_a >= 0.9995 {
        Some(format!("#{rb:02x}{gb:02x}{bb:02x}"))
    } else {
        let a_str = format!("{out_a:.3}");
        let a_trim = a_str.trim_end_matches('0').trim_end_matches('.');
        Some(format!("rgba({rb}, {gb}, {bb}, {a_trim})"))
    }
}

fn parse_color_and_percent(input: &str) -> Option<(Rgba, Option<f64>)> {
    let tokens = split_top_level_tokens(input);
    match tokens.as_slice() {
        [color] => Some((parse_css_color(color)?, None)),
        [a, b] => {
            if let Some(p) = parse_percent(b) {
                Some((parse_css_color(a)?, Some(p)))
            } else if let Some(p) = parse_percent(a) {
                Some((parse_css_color(b)?, Some(p)))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn split_top_level_tokens(s: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut paren = 0usize;
    let mut start: Option<usize> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if paren == 0 && b.is_ascii_whitespace() {
            if let Some(st) = start.take() {
                tokens.push(&s[st..i]);
            }
        } else {
            if start.is_none() {
                start = Some(i);
            }
            if b == b'(' {
                paren += 1;
            } else if b == b')' {
                paren = paren.saturating_sub(1);
            }
        }
        i += 1;
    }
    if let Some(st) = start {
        tokens.push(&s[st..]);
    }
    tokens
}

fn parse_percent(s: &str) -> Option<f64> {
    let num = s.strip_suffix('%')?.parse::<f64>().ok()?;
    num.is_finite().then_some(num)
}

fn parse_css_color(raw: &str) -> Option<Rgba> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        return parse_hex_color(hex);
    }
    let lower = s.to_ascii_lowercase();
    if let Some(args) = lower.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        return parse_rgb_func(args);
    }
    if let Some(args) = lower
        .strip_prefix("rgba(")
        .and_then(|r| r.strip_suffix(')'))
    {
        return parse_rgb_func(args);
    }
    match lower.as_str() {
        "transparent" => Some(Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }),
        "black" => Some(Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        }),
        "white" => Some(Rgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        }),
        "gray" | "grey" => Some(Rgba {
            r: 128.0 / 255.0,
            g: 128.0 / 255.0,
            b: 128.0 / 255.0,
            a: 1.0,
        }),
        "red" => Some(Rgba {
            r: 1.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        }),
        "green" => Some(Rgba {
            r: 0.0,
            g: 128.0 / 255.0,
            b: 0.0,
            a: 1.0,
        }),
        "blue" => Some(Rgba {
            r: 0.0,
            g: 0.0,
            b: 1.0,
            a: 1.0,
        }),
        _ => None,
    }
}

fn parse_hex_color(hex: &str) -> Option<Rgba> {
    let nibble = |b: u8| -> Option<f64> {
        let v = (b as char).to_digit(16)?;
        Some((v * 17) as f64 / 255.0)
    };
    let pair = |s: &str| -> Option<f64> { Some(u8::from_str_radix(s, 16).ok()? as f64 / 255.0) };
    let hb = hex.as_bytes();
    match hex.len() {
        3 => Some(Rgba {
            r: nibble(hb[0])?,
            g: nibble(hb[1])?,
            b: nibble(hb[2])?,
            a: 1.0,
        }),
        4 => Some(Rgba {
            r: nibble(hb[0])?,
            g: nibble(hb[1])?,
            b: nibble(hb[2])?,
            a: nibble(hb[3])?,
        }),
        6 => Some(Rgba {
            r: pair(&hex[0..2])?,
            g: pair(&hex[2..4])?,
            b: pair(&hex[4..6])?,
            a: 1.0,
        }),
        8 => Some(Rgba {
            r: pair(&hex[0..2])?,
            g: pair(&hex[2..4])?,
            b: pair(&hex[4..6])?,
            a: pair(&hex[6..8])?,
        }),
        _ => None,
    }
}

fn parse_rgb_func(args: &str) -> Option<Rgba> {
    let (channels, alpha_str): (Vec<&str>, Option<&str>) = if args.contains(',') {
        let parts: Vec<&str> = args.split(',').map(str::trim).collect();
        match parts.as_slice() {
            [r, g, b] => (vec![r, g, b], None),
            [r, g, b, a] => (vec![r, g, b], Some(a)),
            _ => return None,
        }
    } else if let Some((rgb_part, a_part)) = args.split_once('/') {
        let parts: Vec<&str> = rgb_part.split_ascii_whitespace().collect();
        if parts.len() != 3 {
            return None;
        }
        (parts, Some(a_part.trim()))
    } else {
        let parts: Vec<&str> = args.split_ascii_whitespace().collect();
        match parts.as_slice() {
            [r, g, b] => (vec![r, g, b], None),
            [r, g, b, a] => (vec![r, g, b], Some(a)),
            _ => return None,
        }
    };

    let parse_chan = |s: &str| -> Option<f64> {
        if let Some(p) = parse_percent(s) {
            Some((p / 100.0).clamp(0.0, 1.0))
        } else {
            let v = s.parse::<f64>().ok()?;
            v.is_finite().then_some((v / 255.0).clamp(0.0, 1.0))
        }
    };
    let a = match alpha_str {
        None => 1.0,
        Some(s) => {
            if let Some(p) = parse_percent(s) {
                (p / 100.0).clamp(0.0, 1.0)
            } else {
                let v = s.parse::<f64>().ok()?;
                v.is_finite().then_some(v.clamp(0.0, 1.0))?
            }
        }
    };
    Some(Rgba {
        r: parse_chan(channels[0])?,
        g: parse_chan(channels[1])?,
        b: parse_chan(channels[2])?,
        a,
    })
}
