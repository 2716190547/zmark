use super::{render_with_theme, DiagramColor};

pub(super) fn diagram_theme(is_dark: bool) -> rusty_mermaid::Theme {
    let mut theme = mermaid_theme(is_dark);
    if !is_dark {
        theme.note_stroke = DiagramColor::rgb(128, 125, 55);
        theme.muted_text = DiagramColor::rgb(96, 94, 89);
        theme.lifeline_stroke = DiagramColor::rgb(139, 128, 161);
    }
    theme
}

pub(super) fn mermaid_theme(dark: bool) -> rusty_mermaid::Theme {
    let mut theme = if dark { rusty_mermaid::Theme::dark() } else { rusty_mermaid::Theme::light() };
    // Edges are painted first. Solid default nodes hide routes crossing behind labels.
    theme.node_fill.a = 255;
    theme.edge_label_bg.a = 255;
    theme
}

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
pub(super) struct MermaidInit {
    pub(super) theme: Option<String>,
    pub(super) theme_variables: std::collections::HashMap<String, serde_json::Value>,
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

pub(super) fn parse_init_directive(code: &str) -> Option<MermaidInit> {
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

pub(super) fn apply_init_theme(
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

