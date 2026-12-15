struct EdgeMatch {
    start: usize,
    end: usize,
    edge_str: String,
}

/// Mermaid accepts `;` as a statement terminator (`classDef a fill:#fff;`, `A --> B;`),
/// but the parser rejects it. Drops trailing `;` and spaces from a line, keeping the `;`
/// of an HTML entity such as `&amp;` that a label may end with.
pub(super) fn strip_statement_terminator(line: &str) -> String {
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

