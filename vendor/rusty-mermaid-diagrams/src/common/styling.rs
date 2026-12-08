use winnow::combinator::{opt, separated};
use winnow::prelude::*;
use winnow::token::take_while;

use super::tokens::{class_name, identifier, ws};

/// A single CSS-like style property, e.g. `fill:#f9f` or `stroke-width:4px`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleProperty {
    pub key: String,
    pub value: String,
}

/// A `classDef` statement: `classDef className fill:#f9f,stroke:#333`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassDef {
    pub name: String,
    pub styles: Vec<StyleProperty>,
}

/// A `style` statement: `style nodeId fill:#f9f`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleStmt {
    pub ids: Vec<String>,
    pub styles: Vec<StyleProperty>,
}

/// A `class` statement: `class nodeId1,nodeId2 className`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassApply {
    pub ids: Vec<String>,
    pub class_name: String,
}

/// Parse a style property key (allows hyphens: `stroke-width`).
fn style_key<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    take_while(1.., |c: char| {
        c.is_ascii_alphanumeric() || c == '-' || c == '_'
    })
    .parse_next(input)
}

/// Parse a style property value (everything until `,` or end of statement).
fn style_value<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    take_while(1.., |c: char| {
        c != ',' && c != ';' && c != '\n' && c != '\r'
    })
    .parse_next(input)
}

/// Parse `key:value`.
fn style_property(input: &mut &str) -> ModalResult<StyleProperty> {
    (style_key, opt(ws), ':', opt(ws), style_value)
        .map(
            |(key, _, _, _, value): (&str, _, _, _, &str)| StyleProperty {
                key: key.to_string(),
                value: value.trim().to_string(),
            },
        )
        .parse_next(input)
}

/// Parse comma-separated style properties: `fill:#f9f,stroke:#333,stroke-width:4px`.
pub fn style_properties(input: &mut &str) -> ModalResult<Vec<StyleProperty>> {
    separated(1.., style_property, (opt(ws), ',', opt(ws))).parse_next(input)
}

/// Parse comma-separated identifiers: `nodeId1,nodeId2`.
fn id_list(input: &mut &str) -> ModalResult<Vec<String>> {
    separated(
        1..,
        identifier.map(|s: &str| s.to_string()),
        (opt(ws), ',', opt(ws)),
    )
    .parse_next(input)
}

/// Parse `classDef className fill:#f9f,stroke:#333`.
/// The `classDef` keyword should already be consumed.
pub fn class_def_body(input: &mut &str) -> ModalResult<ClassDef> {
    (
        ws,
        class_name,
        ws,
        style_properties,
    )
        .map(|(_, name, _, styles): (_, &str, _, _)| ClassDef {
            name: name.to_string(),
            styles,
        })
        .parse_next(input)
}

/// Parse `style nodeId1,nodeId2 fill:#f9f`.
/// The `style` keyword should already be consumed.
pub fn style_stmt_body(input: &mut &str) -> ModalResult<StyleStmt> {
    (ws, id_list, ws, style_properties)
        .map(|(_, ids, _, styles)| StyleStmt { ids, styles })
        .parse_next(input)
}

/// Parse `class nodeId1,nodeId2 className`.
/// The `class` keyword should already be consumed.
pub fn class_apply_body(input: &mut &str) -> ModalResult<ClassApply> {
    (ws, id_list, ws, class_name)
        .map(|(_, ids, _, class_name): (_, _, _, &str)| ClassApply {
            ids,
            class_name: class_name.to_string(),
        })
        .parse_next(input)
}

/// Parse a CSS color literal (`#hex`, `rgb(...)`, `rgba(...)`, or named colors).
pub fn parse_css_color(raw: &str) -> Option<rusty_mermaid_core::Color> {
    use rusty_mermaid_core::Color;

    let s = raw.split("%%").next().unwrap_or(raw).trim();
    if s.is_empty() {
        return None;
    }

    let lower = s.to_ascii_lowercase();
    if lower.starts_with("rgba(") || lower.starts_with("rgb(") {
        let open = s.find('(')?;
        let close = s.rfind(')')?;
        if close <= open {
            return None;
        }
        let inner = &s[open + 1..close];
        let normalized = inner.replace([',', '/'], " ");
        let parts: Vec<&str> = normalized.split_whitespace().collect();
        if parts.len() == 3 || parts.len() == 4 {
            let parse_channel = |token: &str| -> Option<u8> {
                if let Some(pct) = token.strip_suffix('%') {
                    let v = pct.trim().parse::<f64>().ok()?;
                    Some((v.clamp(0.0, 100.0) * 2.55).round() as u8)
                } else {
                    let v = token.trim().parse::<f64>().ok()?;
                    Some(v.round().clamp(0.0, 255.0) as u8)
                }
            };
            let r = parse_channel(parts[0])?;
            let g = parse_channel(parts[1])?;
            let b = parse_channel(parts[2])?;
            let a = if let Some(alpha_tok) = parts.get(3) {
                if let Some(pct) = alpha_tok.strip_suffix('%') {
                    let v = pct.trim().parse::<f64>().ok()?;
                    (v.clamp(0.0, 100.0) / 100.0 * 255.0).round() as u8
                } else {
                    let v = alpha_tok.trim().parse::<f64>().ok()?;
                    (v.clamp(0.0, 1.0) * 255.0).round() as u8
                }
            } else {
                255
            };
            return Some(Color::rgba(r, g, b, a));
        }
    }

    match lower.as_str() {
        "lightblue" => Some(Color::rgb(173, 216, 230)),
        "lightgreen" => Some(Color::rgb(144, 238, 144)),
        "lightyellow" => Some(Color::rgb(255, 255, 224)),
        "lightpink" => Some(Color::rgb(255, 182, 193)),
        "lightcoral" => Some(Color::rgb(240, 128, 128)),
        "lightcyan" => Some(Color::rgb(224, 255, 255)),
        "lavender" => Some(Color::rgb(230, 230, 250)),
        "aliceblue" => Some(Color::rgb(240, 248, 255)),
        "beige" => Some(Color::rgb(245, 245, 220)),
        "honeydew" => Some(Color::rgb(240, 255, 240)),
        "mintcream" => Some(Color::rgb(245, 255, 250)),
        "mistyrose" => Some(Color::rgb(255, 228, 225)),
        "oldlace" => Some(Color::rgb(253, 245, 230)),
        "seashell" => Some(Color::rgb(255, 245, 238)),
        "whitesmoke" => Some(Color::rgb(245, 245, 245)),
        "wheat" => Some(Color::rgb(245, 222, 179)),
        "khaki" => Some(Color::rgb(240, 230, 140)),
        "palegreen" => Some(Color::rgb(152, 251, 152)),
        "paleturquoise" => Some(Color::rgb(175, 238, 238)),
        "powderblue" => Some(Color::rgb(176, 224, 230)),
        "skyblue" => Some(Color::rgb(135, 206, 235)),
        "thistle" => Some(Color::rgb(216, 191, 216)),
        "plum" => Some(Color::rgb(221, 160, 221)),
        "salmon" => Some(Color::rgb(250, 128, 114)),
        "coral" => Some(Color::rgb(255, 127, 80)),
        "gold" => Some(Color::rgb(255, 215, 0)),
        "indigo" => Some(Color::rgb(75, 0, 130)),
        "violet" => Some(Color::rgb(238, 130, 238)),
        "turquoise" => Some(Color::rgb(64, 224, 208)),
        "tan" => Some(Color::rgb(210, 180, 140)),
        "ivory" => Some(Color::rgb(255, 255, 240)),
        "linen" => Some(Color::rgb(250, 240, 230)),
        "azure" => Some(Color::rgb(240, 255, 255)),
        "cornsilk" => Some(Color::rgb(255, 248, 220)),
        "gainsboro" => Some(Color::rgb(220, 220, 220)),
        _ => Color::from_css(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_style_property() {
        let mut input = "fill:#f9f";
        let prop = style_property.parse_next(&mut input).unwrap();
        assert_eq!(prop.key, "fill");
        assert_eq!(prop.value, "#f9f");
    }

    #[test]
    fn parse_style_properties_list() {
        let mut input = "fill:#f9f,stroke:#333,stroke-width:4px";
        let props = style_properties.parse_next(&mut input).unwrap();
        assert_eq!(props.len(), 3);
        assert_eq!(props[0].key, "fill");
        assert_eq!(props[2].key, "stroke-width");
        assert_eq!(props[2].value, "4px");
    }

    #[test]
    fn parse_class_def() {
        let mut input = " myClass fill:#f9f,stroke:#333";
        let cd = class_def_body.parse_next(&mut input).unwrap();
        assert_eq!(cd.name, "myClass");
        assert_eq!(cd.styles.len(), 2);
    }

    #[test]
    fn parse_class_def_default() {
        let mut input = " default fill:#aaa";
        let cd = class_def_body.parse_next(&mut input).unwrap();
        assert_eq!(cd.name, "default");
    }

    #[test]
    fn parse_style_stmt() {
        let mut input = " A,B fill:#f9f";
        let ss = style_stmt_body.parse_next(&mut input).unwrap();
        assert_eq!(ss.ids, vec!["A", "B"]);
        assert_eq!(ss.styles.len(), 1);
    }

    #[test]
    fn parse_class_apply() {
        let mut input = " A,B myClass";
        let ca = class_apply_body.parse_next(&mut input).unwrap();
        assert_eq!(ca.ids, vec!["A", "B"]);
        assert_eq!(ca.class_name, "myClass");
    }
}
