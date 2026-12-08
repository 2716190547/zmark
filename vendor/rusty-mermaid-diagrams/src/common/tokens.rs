use rusty_mermaid_core::Direction;
use winnow::combinator::{alt, opt, repeat};
use winnow::prelude::*;
use winnow::token::{any, take_while};

/// Skip horizontal whitespace (spaces and tabs, NOT newlines).
pub fn ws<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    take_while(0.., |c: char| c == ' ' || c == '\t').parse_next(input)
}

/// Skip whitespace including newlines.
pub fn ws_nl<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    take_while(0.., |c: char| c.is_ascii_whitespace()).parse_next(input)
}

/// Skip a `%%` line comment (consumes through end of line, not the newline itself).
pub fn line_comment<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    ("%%", take_while(0.., |c: char| c != '\n'))
        .take()
        .parse_next(input)
}

/// Skip any combination of whitespace, newlines, and `%%` comments.
pub fn skip<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    repeat::<_, _, (), _, _>(
        0..,
        alt((
            take_while(1.., |c: char| c.is_ascii_whitespace()),
            line_comment,
        )),
    )
    .take()
    .parse_next(input)
}

/// Statement separator: semicolon or newline (with surrounding whitespace/comments).
pub fn separator(input: &mut &str) -> ModalResult<()> {
    (
        ws,
        opt(line_comment),
        alt((
            ";".void(),
            winnow::combinator::peek(winnow::token::one_of(['\n', '\r'])).void(),
            winnow::combinator::eof.void(),
        )),
    )
        .void()
        .parse_next(input)
}

/// Parse an identifier: `[a-zA-Z_][a-zA-Z0-9_]*` (including Unicode letters/digits).
pub fn identifier<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    (
        any.verify(|c: &char| c.is_alphabetic() || *c == '_'),
        take_while(0.., |c: char| c.is_alphanumeric() || c == '_'),
    )
        .take()
        .parse_next(input)
}

/// Parse a mermaid node ID: alphanumeric, underscore, hyphen (not before `>`/`.`).
/// More permissive than `identifier` to match mermaid's node ID rules.
pub fn node_id<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    (
        any.verify(|c: &char| c.is_alphanumeric() || *c == '_'),
        take_while(0.., |c: char| c.is_alphanumeric() || c == '_' || c == '-'),
    )
        .take()
        .parse_next(input)
}

/// Parse a double-quoted string, returning the content between quotes.
pub fn quoted_string<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    ('"', take_while(0.., |c: char| c != '"'), '"')
        .map(|(_, content, _): (_, &str, _)| content)
        .parse_next(input)
}

/// Convert `\uXXXX` escape sequences to actual Unicode characters.
/// Leaves other backslash sequences (e.g. `\n`, `\\`) untouched.
pub fn unescape_unicode(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            // Peek at next char
            let mut peek = chars.clone();
            if peek.next() == Some('u') {
                let hex: String = peek.clone().take(4).collect();
                if hex.len() == 4
                    && hex.chars().all(|h| h.is_ascii_hexdigit())
                    && let Some(decoded) =
                        u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
                {
                    result.push(decoded);
                    // Advance past 'u' + 4 hex digits
                    chars.next(); // 'u'
                    for _ in 0..4 {
                        chars.next();
                    }
                    continue;
                }
            }
            result.push(c);
        } else {
            result.push(c);
        }
    }
    result
}

/// Parse a direction keyword: TB, TD, BT, LR, RL.
pub fn direction(input: &mut &str) -> ModalResult<Direction> {
    alt((
        "TB".value(Direction::TB),
        "TD".value(Direction::TB),
        "BT".value(Direction::BT),
        "LR".value(Direction::LR),
        "RL".value(Direction::RL),
    ))
    .parse_next(input)
}

/// Consume text until hitting `close_delim`, handling nested quotes.
/// Returns the content (not including the delimiter).
pub fn text_until<'i>(close_delim: char, input: &mut &'i str) -> ModalResult<&'i str> {
    let mut depth = 0usize;
    let mut in_quotes = false;
    let start = *input;

    loop {
        if input.is_empty() {
            return Err(winnow::error::ErrMode::Backtrack(
                winnow::error::ContextError::new(),
            ));
        }
        let Some(c) = input.chars().next() else {
            return Err(winnow::error::ErrMode::Backtrack(
                winnow::error::ContextError::new(),
            ));
        };
        if c == '"' {
            in_quotes = !in_quotes;
            *input = &input[input.chars().next().map_or(0, char::len_utf8)..];
        } else if in_quotes {
            *input = &input[c.len_utf8()..];
        } else if c == close_delim && depth == 0 {
            let consumed = &start[..start.len() - input.len()];
            // `A[("text")]` and `-->|"text"|` quote the whole label; the quotes are
            // syntax, not content.
            let unquoted = consumed
                .strip_prefix('"')
                .and_then(|inner| inner.strip_suffix('"'))
                .filter(|inner| !inner.contains('"'))
                .unwrap_or(consumed);
            return Ok(unquoted);
        } else {
            if c == '[' || c == '(' || c == '{' {
                depth += 1;
            } else if (c == ']' || c == ')' || c == '}') && depth > 0 {
                depth -= 1;
            }
            *input = &input[c.len_utf8()..];
        }
    }
}

/// Strip HTML tags from label text for text measurement.
/// `<b>Bold</b>` → `Bold`, `Line 1<br/>Line 2` → `Line 1\nLine 2`.
pub fn strip_html_tags(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        // Check for HTML entity at this position (before checking for tag)
        let before_tag = &rest[..start];
        // Decode entities in the text before the <
        result.push_str(&decode_html_entities(before_tag));
        let after_lt = &rest[start + 1..];
        let looks_like_tag_start = {
            let mut chars = after_lt.chars();
            match chars.next() {
                Some(c) if c.is_ascii_alphabetic() => true,
                Some('/') => chars.next().is_some_and(|c| c.is_ascii_alphabetic()),
                _ => false,
            }
        };
        let closing = if looks_like_tag_start {
            after_lt
                .find('>')
                .filter(|&end| !after_lt[..end].contains(['<', '\n']))
        } else {
            None
        };
        if let Some(end_after_lt) = closing {
            let tag = &rest[start..start + 1 + end_after_lt + 1];
            // Convert line-break tags to newlines for multi-line rendering
            if tag.eq_ignore_ascii_case("<br>")
                || tag.eq_ignore_ascii_case("<br/>")
                || tag.eq_ignore_ascii_case("<br />")
            {
                result.push('\n');
            }
            rest = &after_lt[end_after_lt + 1..];
        } else {
            // Bare '<' (e.g. comparison operator) — keep literally
            result.push('<');
            rest = after_lt;
        }
    }
    result.push_str(&decode_html_entities(rest));
    result
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// Parse `:::className`, returning the class name.
pub fn style_class<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    (":::", class_name).map(|(_, name)| name).parse_next(input)
}

pub fn class_name<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    take_while(1.., |c: char| c.is_alphanumeric() || c == '_' || c == '-').parse_next(input)
}

#[cfg(test)]
#[path = "tokens_tests.rs"]
mod tokens_tests;
