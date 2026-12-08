use crate::ast::{BlockElement, InlineGroup, InlineItem};

#[derive(Debug, Clone, PartialEq, Eq)]
enum HtmlToken {
    Text(String),
    Tag {
        name: String,
        is_closing: bool,
        is_self_closing: bool,
        attrs: Vec<(String, String)>,
    },
}

#[derive(Debug, Clone)]
struct ParsedCell {
    is_th: bool,
    colspan: usize,
    rowspan: usize,
    tokens: Vec<HtmlToken>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TableSection {
    Head,
    Body,
    Foot,
}

#[derive(Debug, Clone)]
struct ParsedRow {
    section: TableSection,
    cells: Vec<ParsedCell>,
}

#[derive(Debug, Clone)]
struct ExpandedRow {
    section: TableSection,
    all_th: bool,
    cells: Vec<InlineGroup>,
}

fn is_void_tag(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn is_wrapper_tag(name: &str) -> bool {
    matches!(
        name,
        "div" | "center" | "figure" | "section" | "article" | "span"
    )
}

fn is_ignored_table_child(name: &str) -> bool {
    matches!(name, "colgroup" | "col" | "caption" | "script" | "style")
}

fn is_cell_block_tag(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "li"
            | "ul"
            | "ol"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "blockquote"
            | "pre"
            | "tr"
    )
}

fn decode_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut pos = 0;
    let bytes = input.as_bytes();
    while pos < bytes.len() {
        if bytes[pos] == b'&' {
            if let Some(rel_semi) = input[pos + 1..].find(';') {
                if rel_semi > 0 && rel_semi <= 16 {
                    let entity = &input[pos + 1..pos + 1 + rel_semi];
                    if !entity
                        .bytes()
                        .any(|b| b.is_ascii_whitespace() || b == b'<' || b == b'&')
                    {
                        if let Some(decoded) = decode_single_entity(entity) {
                            out.push_str(&decoded);
                            pos += 1 + rel_semi + 1;
                            continue;
                        }
                    }
                }
            }
        }
        let ch = input[pos..].chars().next().unwrap();
        out.push(ch);
        pos += ch.len_utf8();
    }
    out
}

fn decode_single_entity(entity: &str) -> Option<String> {
    if let Some(hex) = entity.strip_prefix("#x").or_else(|| entity.strip_prefix("#X")) {
        let code = u32::from_str_radix(hex, 16).ok()?;
        return valid_html_char(code).map(|c| c.to_string());
    }
    if let Some(dec) = entity.strip_prefix('#') {
        let code = dec.parse::<u32>().ok()?;
        return valid_html_char(code).map(|c| c.to_string());
    }
    let named = match entity {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        "mdash" => "\u{2014}",
        "ndash" => "\u{2013}",
        "hellip" => "\u{2026}",
        "times" => "\u{00D7}",
        "divide" => "\u{00F7}",
        "plusmn" => "\u{00B1}",
        "le" => "\u{2264}",
        "ge" => "\u{2265}",
        "ne" => "\u{2260}",
        "rarr" => "\u{2192}",
        "larr" => "\u{2190}",
        "harr" => "\u{2194}",
        "copy" => "\u{00A9}",
        "reg" => "\u{00AE}",
        "trade" => "\u{2122}",
        "middot" => "\u{00B7}",
        "bull" => "\u{2022}",
        _ => return None,
    };
    Some(named.to_string())
}

fn valid_html_char(code: u32) -> Option<char> {
    if code == 0 {
        return Some('\u{FFFD}');
    }
    char::from_u32(code)
}

fn find_tag_end(raw: &str, after_lt: usize) -> Option<usize> {
    let bytes = raw.as_bytes();
    let mut i = after_lt;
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

fn split_tag_head(inner: &str) -> Option<(String, bool, bool, &str)> {
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (is_closing, rest) = if let Some(after_slash) = trimmed.strip_prefix('/') {
        (true, after_slash.trim_start())
    } else {
        (false, trimmed)
    };
    let name_end = rest
        .find(|c: char| c.is_ascii_whitespace() || c == '/')
        .unwrap_or(rest.len());
    if name_end == 0 {
        return None;
    }
    let name = rest[..name_end].to_ascii_lowercase();
    let mut attr_str = rest[name_end..].trim_end();
    let mut is_self_closing = false;
    if !is_closing {
        if let Some(stripped) = attr_str.strip_suffix('/') {
            let last_tok_has_eq = stripped
                .rsplit(|c: char| c.is_ascii_whitespace())
                .next()
                .is_some_and(|tok| tok.contains('='));
            let is_self_close_slash = stripped.is_empty()
                || stripped.ends_with(|c: char| c.is_ascii_whitespace() || c == '"' || c == '\'')
                || !last_tok_has_eq;
            if is_self_close_slash {
                is_self_closing = true;
                attr_str = stripped.trim_end();
            }
        }
        if is_void_tag(&name) {
            is_self_closing = true;
        }
    }
    Some((name, is_closing, is_self_closing, attr_str))
}

fn parse_tag_contents(inner: &str) -> Option<HtmlToken> {
    let (name, is_closing, is_self_closing, attr_str) = split_tag_head(inner)?;
    let attrs = if is_closing {
        Vec::new()
    } else {
        parse_attributes(attr_str)
    };
    Some(HtmlToken::Tag {
        name,
        is_closing,
        is_self_closing,
        attrs,
    })
}

fn parse_attributes(input: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let name_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let name = input[name_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let value = if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let val_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                let raw_val = &input[val_start..i];
                if i < bytes.len() && bytes[i] == q {
                    i += 1;
                }
                decode_html_entities(raw_val)
            } else {
                let val_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                decode_html_entities(&input[val_start..i])
            }
        } else {
            String::new()
        };
        if !name.is_empty() {
            attrs.push((name, value));
        }
    }
    attrs
}

fn tokenize_html(raw: &str) -> Vec<HtmlToken> {
    let mut tokens = Vec::new();
    let bytes = raw.as_bytes();
    let mut pos = 0;
    while pos < bytes.len() {
        if let Some(rel_lt) = raw[pos..].find('<') {
            if rel_lt > 0 {
                tokens.push(HtmlToken::Text(decode_html_entities(
                    &raw[pos..pos + rel_lt],
                )));
                pos += rel_lt;
            }
            if raw[pos..].starts_with("<!--") {
                if let Some(rel_end) = raw[pos + 4..].find("-->") {
                    pos = pos + 4 + rel_end + 3;
                } else {
                    break;
                }
                continue;
            }
            let next_byte = bytes.get(pos + 1).copied();
            let looks_like_tag = match next_byte {
                Some(b) if b.is_ascii_alphabetic() => true,
                Some(b'/') => bytes
                    .get(pos + 2)
                    .is_some_and(|b| b.is_ascii_alphabetic()),
                Some(b'!') | Some(b'?') => true,
                _ => false,
            };
            if looks_like_tag {
                if let Some(gt_pos) = find_tag_end(raw, pos + 1) {
                    if !matches!(next_byte, Some(b'!') | Some(b'?')) {
                        if let Some(tok) = parse_tag_contents(&raw[pos + 1..gt_pos]) {
                            tokens.push(tok);
                        }
                    }
                    pos = gt_pos + 1;
                    continue;
                }
            }
            // Literal '<' that does not start a valid tag.
            tokens.push(HtmlToken::Text("<".to_string()));
            pos += 1;
        } else {
            tokens.push(HtmlToken::Text(decode_html_entities(&raw[pos..])));
            break;
        }
    }
    tokens
}

pub(crate) struct HtmlTableDepthTracker {
    depth: isize,
    ignored_tag: Option<String>,
    pending: String,
}

impl HtmlTableDepthTracker {
    pub(crate) fn new() -> Self {
        Self {
            depth: 0,
            ignored_tag: None,
            pending: String::new(),
        }
    }

    pub(crate) fn depth(&self) -> isize {
        self.depth
    }

    pub(crate) fn feed(&mut self, chunk: &str) {
        let owned;
        let buf: &str = if self.pending.is_empty() {
            chunk
        } else {
            let mut s = std::mem::take(&mut self.pending);
            s.push_str(chunk);
            owned = s;
            &owned
        };

        let bytes = buf.as_bytes();
        let mut pos = 0;
        while pos < bytes.len() {
            let Some(rel_lt) = buf[pos..].find('<') else {
                break;
            };
            pos += rel_lt;

            if buf[pos..].starts_with("<!--") {
                if let Some(rel_end) = buf[pos + 4..].find("-->") {
                    pos = pos + 4 + rel_end + 3;
                    continue;
                }
                self.pending = buf[pos..].to_string();
                return;
            }

            let next_byte = bytes.get(pos + 1).copied();
            if next_byte.is_none()
                || (next_byte == Some(b'/') && bytes.get(pos + 2).is_none())
            {
                self.pending = buf[pos..].to_string();
                return;
            }

            let looks_like_tag = match next_byte {
                Some(b) if b.is_ascii_alphabetic() => true,
                Some(b'/') => bytes
                    .get(pos + 2)
                    .is_some_and(|b| b.is_ascii_alphabetic()),
                Some(b'!') | Some(b'?') => true,
                _ => false,
            };

            if looks_like_tag {
                if let Some(gt_pos) = find_tag_end(buf, pos + 1) {
                    if !matches!(next_byte, Some(b'!') | Some(b'?')) {
                        if let Some((name, is_closing, is_self_closing, _)) =
                            split_tag_head(&buf[pos + 1..gt_pos])
                        {
                            self.apply_tag(&name, is_closing, is_self_closing);
                        }
                    }
                    pos = gt_pos + 1;
                    continue;
                }
                self.pending = buf[pos..].to_string();
                return;
            }

            pos += 1;
        }
    }

    fn apply_tag(&mut self, name: &str, is_closing: bool, is_self_closing: bool) {
        if let Some(ref ign) = self.ignored_tag {
            if is_closing && name == ign {
                self.ignored_tag = None;
            }
            return;
        }
        if !is_closing && !is_self_closing && (name == "script" || name == "style") {
            self.ignored_tag = Some(name.to_string());
            return;
        }
        if name == "table" {
            if is_closing {
                self.depth = (self.depth - 1).max(0);
            } else if !is_self_closing {
                self.depth += 1;
            }
        }
    }
}

fn line_has_closing_table_tag(line: &str) -> bool {
    let bytes = line.as_bytes();
    let needle = b"</table";
    let mut i = 0;
    while i + needle.len() < bytes.len() {
        if bytes[i..i + needle.len()].eq_ignore_ascii_case(needle) {
            let after = bytes[i + needle.len()];
            if after == b'>' || after.is_ascii_whitespace() {
                return true;
            }
        }
        i += 1;
    }
    false
}

pub(crate) fn has_closing_table_tag(s: &str) -> bool {
    let mut fence: Option<(u8, usize)> = None;
    for line in s.lines() {
        let stripped = line.trim_start_matches(|c: char| c == ' ' || c == '\t' || c == '>');
        let fence_byte = stripped.as_bytes().first().copied();
        if matches!(fence_byte, Some(b'`' | b'~')) {
            let marker = fence_byte.unwrap();
            let count = stripped.bytes().take_while(|&b| b == marker).count();
            if count >= 3 {
                match fence {
                    None => {
                        let info = &stripped[count..];
                        if marker == b'~' || !info.contains('`') {
                            fence = Some((marker, count));
                            continue;
                        }
                    }
                    Some((open_ch, open_len)) if open_ch == marker && count >= open_len => {
                        if stripped[count..].trim().is_empty() {
                            fence = None;
                            continue;
                        }
                    }
                    _ => {}
                }
            }
        }
        if fence.is_none() && line_has_closing_table_tag(line) {
            return true;
        }
    }
    false
}

fn attr_value<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn parse_span_attr(attrs: &[(String, String)], key: &str) -> usize {
    attr_value(attrs, key)
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 64)
}

fn flush_cell(current_row: &mut Option<ParsedRow>, current_cell: &mut Option<ParsedCell>) {
    if let Some(cell) = current_cell.take() {
        if let Some(row) = current_row.as_mut() {
            row.cells.push(cell);
        }
    }
}

fn flush_row(
    rows: &mut Vec<ParsedRow>,
    current_row: &mut Option<ParsedRow>,
    current_cell: &mut Option<ParsedCell>,
) {
    flush_cell(current_row, current_cell);
    if let Some(row) = current_row.take() {
        if !row.cells.is_empty() {
            rows.push(row);
        }
    }
}

pub(crate) fn parse_html_table(raw: &str) -> Option<BlockElement> {
    let tokens = tokenize_html(raw);
    let mut table_depth: usize = 0;
    let mut started_outer_table = false;
    let mut ignored_stack: Vec<String> = Vec::new();
    let mut section = TableSection::Body;
    let mut parsed_rows: Vec<ParsedRow> = Vec::new();
    let mut current_row: Option<ParsedRow> = None;
    let mut current_cell: Option<ParsedCell> = None;

    for tok in tokens {
        if table_depth == 0 {
            if started_outer_table {
                break;
            }
            match tok {
                HtmlToken::Text(t) => {
                    if !t.trim().is_empty() {
                        return None;
                    }
                }
                HtmlToken::Tag {
                    name,
                    is_closing,
                    is_self_closing,
                    ..
                } => {
                    if name == "table" && !is_closing && !is_self_closing {
                        table_depth = 1;
                        started_outer_table = true;
                    } else if is_wrapper_tag(&name) || name == "br" {
                        continue;
                    } else {
                        return None;
                    }
                }
            }
            continue;
        }

        if let Some(top_ignored) = ignored_stack.last() {
            if let HtmlToken::Tag {
                name,
                is_closing,
                is_self_closing,
                ..
            } = &tok
            {
                if *is_closing && name == top_ignored {
                    ignored_stack.pop();
                } else if !*is_closing && !*is_self_closing && name == top_ignored {
                    ignored_stack.push(name.clone());
                }
            }
            continue;
        }

        match tok {
            HtmlToken::Text(ref t) => {
                if let Some(cell) = current_cell.as_mut() {
                    if !(cell.tokens.is_empty() && t.trim().is_empty()) {
                        cell.tokens.push(tok);
                    }
                }
            }
            HtmlToken::Tag {
                ref name,
                is_closing,
                is_self_closing,
                ref attrs,
            } => {
                if name == "script" || name == "style" {
                    if !is_closing && !is_self_closing {
                        ignored_stack.push(name.clone());
                    }
                    continue;
                }

                if name == "table" {
                    if is_closing {
                        table_depth = table_depth.saturating_sub(1);
                        if table_depth == 0 {
                            flush_row(&mut parsed_rows, &mut current_row, &mut current_cell);
                            break;
                        } else if let Some(cell) = current_cell.as_mut() {
                            cell.tokens.push(tok);
                        }
                    } else if !is_self_closing {
                        table_depth += 1;
                        if let Some(cell) = current_cell.as_mut() {
                            cell.tokens.push(tok);
                        }
                    }
                    continue;
                }

                if table_depth > 1 {
                    if let Some(cell) = current_cell.as_mut() {
                        cell.tokens.push(tok);
                    }
                    continue;
                }

                if current_cell.is_none() && is_ignored_table_child(name) {
                    if !is_closing && !is_self_closing {
                        ignored_stack.push(name.clone());
                    }
                    continue;
                }

                match name.as_str() {
                    "thead" => {
                        flush_row(&mut parsed_rows, &mut current_row, &mut current_cell);
                        section = if is_closing {
                            TableSection::Body
                        } else {
                            TableSection::Head
                        };
                    }
                    "tbody" => {
                        flush_row(&mut parsed_rows, &mut current_row, &mut current_cell);
                        section = TableSection::Body;
                    }
                    "tfoot" => {
                        flush_row(&mut parsed_rows, &mut current_row, &mut current_cell);
                        section = if is_closing {
                            TableSection::Body
                        } else {
                            TableSection::Foot
                        };
                    }
                    "tr" => {
                        flush_row(&mut parsed_rows, &mut current_row, &mut current_cell);
                        if !is_closing {
                            current_row = Some(ParsedRow {
                                section,
                                cells: Vec::new(),
                            });
                        }
                    }
                    "th" | "td" => {
                        if is_closing {
                            flush_cell(&mut current_row, &mut current_cell);
                        } else {
                            flush_cell(&mut current_row, &mut current_cell);
                            if current_row.is_none() {
                                current_row = Some(ParsedRow {
                                    section,
                                    cells: Vec::new(),
                                });
                            }
                            let is_th = name == "th";
                            let colspan = parse_span_attr(attrs, "colspan");
                            let rowspan = parse_span_attr(attrs, "rowspan");
                            let mut new_cell = ParsedCell {
                                is_th,
                                colspan,
                                rowspan,
                                tokens: Vec::new(),
                            };
                            if is_self_closing {
                                if let Some(row) = current_row.as_mut() {
                                    row.cells.push(new_cell);
                                }
                            } else {
                                new_cell.tokens.reserve(4);
                                current_cell = Some(new_cell);
                            }
                        }
                    }
                    _ => {
                        if let Some(cell) = current_cell.as_mut() {
                            cell.tokens.push(tok);
                        }
                    }
                }
            }
        }
    }

    flush_row(&mut parsed_rows, &mut current_row, &mut current_cell);

    if !started_outer_table || parsed_rows.is_empty() {
        return None;
    }

    let expanded = expand_rows(&parsed_rows);
    build_table_block(expanded)
}

fn expand_rows(parsed_rows: &[ParsedRow]) -> Vec<ExpandedRow> {
    let mut pending_rowspans: Vec<usize> = Vec::new();
    let mut out = Vec::with_capacity(parsed_rows.len());

    for row in parsed_rows {
        let mut cells = Vec::new();
        let mut col = 0usize;
        let all_th = !row.cells.is_empty() && row.cells.iter().all(|c| c.is_th);

        for cell in &row.cells {
            while col < pending_rowspans.len() && pending_rowspans[col] > 0 {
                pending_rowspans[col] -= 1;
                cells.push(InlineGroup::new());
                col += 1;
            }
            let content = parse_cell_inlines(&cell.tokens);
            cells.push(content);
            for _ in 1..cell.colspan {
                cells.push(InlineGroup::new());
            }
            if pending_rowspans.len() < col + cell.colspan {
                pending_rowspans.resize(col + cell.colspan, 0);
            }
            let carry = cell.rowspan.saturating_sub(1);
            for slot in &mut pending_rowspans[col..col + cell.colspan] {
                *slot = (*slot).max(carry);
            }
            col += cell.colspan;
        }

        while col < pending_rowspans.len() {
            if pending_rowspans[col] > 0 {
                pending_rowspans[col] -= 1;
                cells.push(InlineGroup::new());
            }
            col += 1;
        }

        out.push(ExpandedRow {
            section: row.section,
            all_th,
            cells,
        });
    }

    out
}

fn build_table_block(expanded: Vec<ExpandedRow>) -> Option<BlockElement> {
    let mut head_rows = Vec::new();
    let mut body_rows = Vec::new();
    let mut foot_rows = Vec::new();

    for row in expanded {
        match row.section {
            TableSection::Head => head_rows.push(row),
            TableSection::Body => body_rows.push(row),
            TableSection::Foot => foot_rows.push(row),
        }
    }

    let (mut headers, mut rows): (Vec<InlineGroup>, Vec<Vec<InlineGroup>>) =
        if !head_rows.is_empty() {
            let mut head_iter = head_rows.into_iter();
            let first = head_iter.next().unwrap().cells;
            let mut combined = Vec::new();
            for extra in head_iter {
                combined.push(extra.cells);
            }
            for b in body_rows {
                combined.push(b.cells);
            }
            for f in foot_rows {
                combined.push(f.cells);
            }
            (first, combined)
        } else if body_rows.first().is_some_and(|r| r.all_th) {
            let mut body_iter = body_rows.into_iter();
            let first = body_iter.next().unwrap().cells;
            let mut combined: Vec<Vec<InlineGroup>> = body_iter.map(|r| r.cells).collect();
            for f in foot_rows {
                combined.push(f.cells);
            }
            (first, combined)
        } else {
            let mut combined: Vec<Vec<InlineGroup>> = body_rows.into_iter().map(|r| r.cells).collect();
            for f in foot_rows {
                combined.push(f.cells);
            }
            (Vec::new(), combined)
        };

    if headers.is_empty() && rows.is_empty() {
        return None;
    }

    let max_cols = headers
        .len()
        .max(rows.iter().map(Vec::len).max().unwrap_or(0));
    if max_cols == 0 {
        return None;
    }

    if !headers.is_empty() {
        headers.resize_with(max_cols, InlineGroup::new);
    }
    for row in &mut rows {
        row.resize_with(max_cols, InlineGroup::new);
    }

    Some(BlockElement::Table { headers, rows })
}

struct InlineCellBuilder {
    items: Vec<InlineItem>,
    pending_space: bool,
    pending_bullet: bool,
    code_depth: usize,
}

impl InlineCellBuilder {
    fn new() -> Self {
        Self {
            items: Vec::new(),
            pending_space: false,
            pending_bullet: false,
            code_depth: 0,
        }
    }

    fn has_visible_content(&self) -> bool {
        !self.items.is_empty()
    }

    fn ends_with_line_break(&self) -> bool {
        matches!(self.items.last(), Some(InlineItem::LineBreak))
    }

    fn push_line_break(&mut self) {
        self.pending_space = false;
        self.pending_bullet = false;
        if self.items.is_empty() || self.ends_with_line_break() {
            return;
        }
        self.items.push(InlineItem::LineBreak);
    }

    fn flush_pending_before_inline(&mut self) {
        if self.pending_bullet {
            self.pending_bullet = false;
            self.pending_space = false;
            self.push_plain_text("• ");
            return;
        }
        if self.pending_space {
            self.pending_space = false;
            if self.has_visible_content() && !self.ends_with_line_break() {
                self.push_plain_text(" ");
            }
        }
    }

    fn push_plain_text(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        if let Some(InlineItem::Text(existing)) = self.items.last_mut() {
            existing.push_str(s);
        } else {
            self.items.push(InlineItem::Text(s.to_string()));
        }
    }

    fn push_text_run(&mut self, s: &str) {
        if self.code_depth > 0 {
            self.flush_pending_before_inline();
            self.push_plain_text(s);
            return;
        }
        let mut collapsed = String::new();
        let mut saw_ws = false;
        let mut starts_with_ws = false;
        let mut ends_with_ws = false;
        let mut first = true;

        for ch in s.chars() {
            if ch.is_ascii_whitespace() {
                if first {
                    starts_with_ws = true;
                }
                saw_ws = true;
                ends_with_ws = true;
            } else {
                if saw_ws && !collapsed.is_empty() {
                    collapsed.push(' ');
                }
                saw_ws = false;
                ends_with_ws = false;
                collapsed.push(ch);
            }
            first = false;
        }

        if collapsed.is_empty() {
            if saw_ws && self.has_visible_content() && !self.ends_with_line_break() {
                self.pending_space = true;
            }
            return;
        }

        if starts_with_ws && self.has_visible_content() && !self.ends_with_line_break() {
            self.pending_space = true;
        }
        self.flush_pending_before_inline();
        self.push_plain_text(&collapsed);
        if ends_with_ws {
            self.pending_space = true;
        }
    }

    fn push_item(&mut self, item: InlineItem) {
        self.flush_pending_before_inline();
        self.items.push(item);
    }

    fn finish(mut self) -> InlineGroup {
        while matches!(self.items.first(), Some(InlineItem::LineBreak)) {
            self.items.remove(0);
        }
        while matches!(self.items.last(), Some(InlineItem::LineBreak)) {
            self.items.pop();
        }
        if let Some(InlineItem::Text(first)) = self.items.first_mut() {
            let trimmed = first.trim_start().to_string();
            *first = trimmed;
        }
        if let Some(InlineItem::Text(last)) = self.items.last_mut() {
            let trimmed = last.trim_end().to_string();
            *last = trimmed;
        }
        self.items
            .retain(|item| !matches!(item, InlineItem::Text(s) if s.is_empty()));
        InlineGroup(self.items)
    }
}

fn find_matching_close(tokens: &[HtmlToken], start_idx: usize, tag_name: &str) -> usize {
    let mut depth = 1usize;
    let mut i = start_idx;
    while i < tokens.len() {
        if let HtmlToken::Tag {
            name,
            is_closing,
            is_self_closing,
            ..
        } = &tokens[i]
        {
            if name == tag_name {
                if *is_closing {
                    depth -= 1;
                    if depth == 0 {
                        return i;
                    }
                } else if !*is_self_closing {
                    depth += 1;
                }
            }
        }
        i += 1;
    }
    tokens.len()
}

fn collect_inline_text(tokens: &[HtmlToken], preserve_code_ws: bool) -> String {
    let mut builder = InlineCellBuilder::new();
    if preserve_code_ws {
        builder.code_depth = 1;
    }
    process_inline_tokens(tokens, &mut builder);
    builder.finish().plain_text()
}

fn process_inline_tokens(tokens: &[HtmlToken], builder: &mut InlineCellBuilder) {
    let mut i = 0;
    while i < tokens.len() {
        match &tokens[i] {
            HtmlToken::Text(t) => {
                builder.push_text_run(t);
                i += 1;
            }
            HtmlToken::Tag {
                name,
                is_closing,
                is_self_closing,
                attrs,
            } => {
                if *is_closing {
                    if is_cell_block_tag(name) {
                        builder.push_line_break();
                    }
                    i += 1;
                    continue;
                }

                match name.as_str() {
                    "br" => {
                        builder.push_line_break();
                        i += 1;
                    }
                    "img" => {
                        let url = attr_value(attrs, "src").unwrap_or("").trim().to_string();
                        let alt = attr_value(attrs, "alt").unwrap_or("").to_string();
                        let title = attr_value(attrs, "title")
                            .filter(|v| !v.is_empty())
                            .map(ToString::to_string);
                        if !url.is_empty() {
                            builder.push_item(InlineItem::Image {
                                alt,
                                url,
                                title,
                                source_range: None,
                            });
                        } else if !alt.is_empty() {
                            builder.push_text_run(&alt);
                        }
                        i += 1;
                    }
                    "code" | "kbd" | "tt" | "samp" | "var" if !*is_self_closing => {
                        let end = find_matching_close(tokens, i + 1, name);
                        let code_text = collect_inline_text(&tokens[i + 1..end], true);
                        if !code_text.is_empty() {
                            builder.push_item(InlineItem::Code(code_text));
                        }
                        i = if end < tokens.len() { end + 1 } else { end };
                    }
                    "strong" | "b" if !*is_self_closing => {
                        let end = find_matching_close(tokens, i + 1, name);
                        let inner = collect_inline_text(&tokens[i + 1..end], false);
                        if !inner.is_empty() {
                            builder.push_item(InlineItem::Bold(inner));
                        }
                        i = if end < tokens.len() { end + 1 } else { end };
                    }
                    "em" | "i" if !*is_self_closing => {
                        let end = find_matching_close(tokens, i + 1, name);
                        let inner = collect_inline_text(&tokens[i + 1..end], false);
                        if !inner.is_empty() {
                            builder.push_item(InlineItem::Italic(inner));
                        }
                        i = if end < tokens.len() { end + 1 } else { end };
                    }
                    "del" | "s" | "strike" if !*is_self_closing => {
                        let end = find_matching_close(tokens, i + 1, name);
                        let inner = collect_inline_text(&tokens[i + 1..end], false);
                        if !inner.is_empty() {
                            builder.push_item(InlineItem::Strikethrough(inner));
                        }
                        i = if end < tokens.len() { end + 1 } else { end };
                    }
                    "a" if !*is_self_closing => {
                        let end = find_matching_close(tokens, i + 1, name);
                        let url = attr_value(attrs, "href").unwrap_or("").trim().to_string();
                        let title = attr_value(attrs, "title")
                            .filter(|v| !v.is_empty())
                            .map(ToString::to_string);
                        let inner = collect_inline_text(&tokens[i + 1..end], false);
                        if !url.is_empty() {
                            let link_text = if inner.is_empty() {
                                url.clone()
                            } else {
                                inner
                            };
                            builder.push_item(InlineItem::Link {
                                text: link_text,
                                url,
                                title,
                            });
                        } else if !inner.is_empty() {
                            builder.push_text_run(&inner);
                        }
                        i = if end < tokens.len() { end + 1 } else { end };
                    }
                    _ => {
                        if is_cell_block_tag(name) {
                            builder.push_line_break();
                            if name == "li" {
                                builder.pending_bullet = true;
                            }
                        }
                        i += 1;
                    }
                }
            }
        }
    }
}

fn parse_cell_inlines(tokens: &[HtmlToken]) -> InlineGroup {
    let mut builder = InlineCellBuilder::new();
    process_inline_tokens(tokens, &mut builder);
    builder.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::parse_markdown;

    #[test]
    fn parses_workflow_table_matching_user_screenshot() {
        let html = r#"<table style="width:100%; border-collapse:collapse; font-size:14px; line-height:1.5;">
<colgroup>
<col style="width:24%">
<col style="width:14%">
<col style="width:36%">
<col style="width:16%">
<col style="width:10%">
</colgroup>
<thead>
<tr style="background:#E6F1FB; color:#1E3A8A;">
<th style="border:1px solid #C9D6E5; padding:6px 8px; text-align:left; font-weight:700;">工作流（key）</th>
<th style="border:1px solid #C9D6E5; padding:6px 8px; text-align:left; font-weight:700;">业务目标</th>
<th style="border:1px solid #C9D6E5; padding:6px 8px; text-align:left; font-weight:700;">参与 Agent</th>
<th style="border:1px solid #C9D6E5; padding:6px 8px; text-align:left; font-weight:700;">必需上下文</th>
<th style="border:1px solid #C9D6E5; padding:6px 8px; text-align:left; font-weight:700;">风险级</th>
</tr>
</thead>
<tbody>
<tr>
<td style="border:1px solid #E2E8F0; padding:6px 8px;"><code>product_diagnosis</code></td>
<td style="border:1px solid #E2E8F0; padding:6px 8px;">商品诊断与优化</td>
<td style="border:1px solid #E2E8F0; padding:6px 8px;">策略师、质检员</td>
<td style="border:1px solid #E2E8F0; padding:6px 8px;">商品 ID</td>
<td style="border:1px solid #E2E8F0; padding:6px 8px;">R2</td>
</tr>
</tbody>
</table>"#;

        let doc = parse_markdown(html);
        assert_eq!(doc.blocks.len(), 1);
        match &doc.blocks[0] {
            BlockElement::Table { headers, rows } => {
                assert_eq!(headers.len(), 5);
                assert_eq!(headers[0].plain_text(), "工作流（key）");
                assert_eq!(headers[4].plain_text(), "风险级");
                assert_eq!(rows.len(), 1);
                assert_eq!(
                    rows[0][0].0,
                    vec![InlineItem::Code("product_diagnosis".to_string())]
                );
                assert_eq!(rows[0][1].plain_text(), "商品诊断与优化");
                assert_eq!(rows[0][4].plain_text(), "R2");
            }
            other => panic!("expected Table, got {other:?}"),
        }
    }

    #[test]
    fn decodes_entities_and_inline_formatting_inside_cells() {
        let html = r#"<table>
<thead>
<tr><th>API</th><th>Notes</th></tr>
</thead>
<tbody>
<tr>
<td><code>a &lt; b &amp; c</code></td>
<td><strong>Bold</strong> <em>Italics</em> <del>Old</del><br/>See <a href="https://example.com?a=1&amp;b=2">Docs</a> &mdash; &#39;ok&#39; &#x2014; end&nbsp;!</td>
</tr>
</tbody>
</table>"#;

        let BlockElement::Table { headers, rows } = parse_html_table(html).expect("table") else {
            panic!("expected Table");
        };
        assert_eq!(headers[0].plain_text(), "API");
        assert_eq!(rows[0][0].0, vec![InlineItem::Code("a < b & c".to_string())]);
        assert!(rows[0][1].0.contains(&InlineItem::Bold("Bold".to_string())));
        assert!(rows[0][1].0.contains(&InlineItem::Italic("Italics".to_string())));
        assert!(rows[0][1]
            .0
            .contains(&InlineItem::Strikethrough("Old".to_string())));
        assert!(rows[0][1].0.contains(&InlineItem::LineBreak));
        assert!(rows[0][1].0.contains(&InlineItem::Link {
            text: "Docs".to_string(),
            url: "https://example.com?a=1&b=2".to_string(),
            title: None,
        }));
        let plain = rows[0][1].plain_text();
        assert!(plain.contains("'ok'"));
        assert!(plain.contains("\u{2014} end !"));
    }

    #[test]
    fn handles_headerless_th_first_colspan_rowspan_and_wrapper() {
        let headerless = "<table><tr><td>1</td><td>2</td></tr><tr><td>3</td><td>4</td></tr></table>";
        let BlockElement::Table { headers, rows } = parse_html_table(headerless).unwrap() else {
            panic!("expected Table");
        };
        assert!(headers.is_empty());
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][0].plain_text(), "1");
        assert_eq!(rows[1][1].plain_text(), "4");

        let th_first = "<div><table><tr><th>H1</th><th>H2</th></tr><tr><td>A</td><td>B</td></tr></table></div>";
        let BlockElement::Table { headers, rows } = parse_html_table(th_first).unwrap() else {
            panic!("expected Table");
        };
        assert_eq!(headers.len(), 2);
        assert_eq!(headers[0].plain_text(), "H1");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0][1].plain_text(), "B");

        let spanned = "<table><thead><tr><th colspan=\"2\">Merged</th><th>C</th></tr></thead><tbody><tr><td rowspan=\"2\">L</td><td>M1</td><td>R1</td></tr><tr><td>M2</td><td>R2</td></tr></tbody></table>";
        let BlockElement::Table { headers, rows } = parse_html_table(spanned).unwrap() else {
            panic!("expected Table");
        };
        assert_eq!(headers.len(), 3);
        assert_eq!(headers[0].plain_text(), "Merged");
        assert_eq!(headers[1].plain_text(), "");
        assert_eq!(headers[2].plain_text(), "C");
        assert_eq!(rows[0][0].plain_text(), "L");
        assert_eq!(rows[0][1].plain_text(), "M1");
        assert_eq!(rows[1][0].plain_text(), "");
        assert_eq!(rows[1][1].plain_text(), "M2");
    }

    #[test]
    fn parses_table_split_by_blank_lines_in_markdown() {
        let md = "<table>\n\n<thead>\n<tr><th>A</th><th>B</th></tr>\n</thead>\n\n<tbody>\n<tr><td>1</td><td>2</td></tr>\n</tbody>\n\n</table>\n\nAfter paragraph.";
        let doc = parse_markdown(md);
        assert_eq!(doc.blocks.len(), 2);
        match &doc.blocks[0] {
            BlockElement::Table { headers, rows } => {
                assert_eq!(headers[0].plain_text(), "A");
                assert_eq!(rows[0][1].plain_text(), "2");
            }
            other => panic!("expected Table, got {other:?}"),
        }
        assert!(matches!(doc.blocks[1], BlockElement::Paragraph(_)));
    }

    #[test]
    fn unquoted_attribute_ending_in_slash_is_not_treated_as_self_closing() {
        let html = "<table><tr><th>Link</th><th>Dir</th></tr><tr><td><a href=https://example.com/>Docs</a></td><td data-dir=foo/>hello</td></tr></table>";
        let BlockElement::Table { headers, rows } = parse_html_table(html).unwrap() else {
            panic!("expected Table");
        };
        assert_eq!(headers[0].plain_text(), "Link");
        assert_eq!(
            rows[0][0].0,
            vec![InlineItem::Link {
                text: "Docs".to_string(),
                url: "https://example.com/".to_string(),
                title: None,
            }]
        );
        assert_eq!(rows[0][1].plain_text(), "hello");
    }

    #[test]
    fn unclosed_table_does_not_swallow_following_sections_or_break_blockquote() {
        let md = "<table><tr><td>open</td></tr>\n\n## Next Section\n\n```html\n</table>\n```\n\n> <table>\n>\n> quoted text";
        let doc = parse_markdown(md);
        assert!(
            doc.blocks.iter().any(|b| matches!(b, BlockElement::Heading { .. })),
            "heading after unclosed table must survive: {:?}",
            doc.blocks
        );
        assert!(
            doc.blocks.iter().any(|b| matches!(b, BlockElement::FencedCode { .. })),
            "code block containing </table> must survive: {:?}",
            doc.blocks
        );
        assert!(
            doc.blocks.iter().any(|b| matches!(b, BlockElement::BlockQuote(_))),
            "blockquote after unclosed table must remain intact: {:?}",
            doc.blocks
        );
    }

    #[test]
    fn blank_line_table_cell_preserves_inline_backtick_code() {
        let md = "<table>\n<tr><td>\n\nUse `foo` here\n\n</td></tr>\n</table>";
        let doc = parse_markdown(md);
        assert_eq!(doc.blocks.len(), 1);
        let BlockElement::Table { rows, .. } = &doc.blocks[0] else {
            panic!("expected Table, got {:?}", doc.blocks[0]);
        };
        assert!(
            rows[0][0].0.contains(&InlineItem::Code("foo".to_string())),
            "expected InlineItem::Code(\"foo\") in {:?}",
            rows[0][0]
        );
    }
}
