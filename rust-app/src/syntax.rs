use std::sync::OnceLock;

use syntect::easy::HighlightLines;
use syntect::highlighting::{Style, Theme, ThemeSet};
use syntect::parsing::{SyntaxReference, SyntaxSet};

/// Fragment de texte coloré produit par `syntect`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightSpan {
    pub text: String,
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

fn syntax_set() -> &'static SyntaxSet {
    static SS: OnceLock<SyntaxSet> = OnceLock::new();
    SS.get_or_init(SyntaxSet::load_defaults_newlines)
}

fn theme_set() -> &'static ThemeSet {
    static TS: OnceLock<ThemeSet> = OnceLock::new();
    TS.get_or_init(ThemeSet::load_defaults)
}

fn select_theme(dark: bool) -> &'static Theme {
    let ts = theme_set();
    let name = if dark {
        "base16-ocean.dark"
    } else {
        "InspiredGitHub"
    };
    ts.themes
        .get(name)
        .or_else(|| ts.themes.values().next())
        .expect("syntect default themes")
}

fn find_syntax<'a>(ss: &'a SyntaxSet, lang: &str) -> &'a SyntaxReference {
    let lowered = lang.trim().to_lowercase();
    let normalized = match lowered.as_str() {
        "py" | "python3" => "python",
        "rs" => "rust",
        "js" | "mjs" | "cjs" => "javascript",
        "ts" | "tsx" => "javascript",
        "sh" | "zsh" | "shell" | "bash" => "bash",
        "c++" | "cxx" | "hpp" => "cpp",
        "h" => "c",
        "yml" => "yaml",
        "md" => "markdown",
        other => other,
    };

    if !normalized.is_empty() {
        if let Some(s) = ss.find_syntax_by_token(normalized) {
            return s;
        }
        if let Some(s) = ss.find_syntax_by_name(normalized) {
            return s;
        }
    }
    ss.find_syntax_plain_text()
}

/// Colore un bloc de code ligne par ligne pour l'aperçu natif et l'export PDF.
pub fn highlight_code_lines(code: &str, lang: &str, dark: bool) -> Vec<Vec<HighlightSpan>> {
    let ss = syntax_set();
    let syntax = find_syntax(ss, lang);
    let theme = select_theme(dark);
    let mut highlighter = HighlightLines::new(syntax, theme);
    let fallback_fg = if dark { (245, 245, 247) } else { (29, 29, 31) };

    let mut out = Vec::new();
    for raw_line in code.lines() {
        let line_with_nl = format!("{raw_line}\n");
        let spans = match highlighter.highlight_line(&line_with_nl, ss) {
            Ok(ranges) => {
                let mut line_spans: Vec<HighlightSpan> = Vec::new();
                for (style, text) in ranges {
                    let clean = text.trim_end_matches(['\r', '\n']);
                    if clean.is_empty() {
                        continue;
                    }
                    if let Some(prev) = line_spans.last_mut() {
                        if (prev.r, prev.g, prev.b)
                            == (style.foreground.r, style.foreground.g, style.foreground.b)
                        {
                            prev.text.push_str(clean);
                            continue;
                        }
                    }
                    line_spans.push(HighlightSpan {
                        text: clean.to_string(),
                        r: style.foreground.r,
                        g: style.foreground.g,
                        b: style.foreground.b,
                    });
                }
                if line_spans.is_empty() {
                    line_spans.push(HighlightSpan {
                        text: " ".to_string(),
                        r: fallback_fg.0,
                        g: fallback_fg.1,
                        b: fallback_fg.2,
                    });
                }
                line_spans
            }
            Err(_) => vec![HighlightSpan {
                text: raw_line.to_string(),
                r: fallback_fg.0,
                g: fallback_fg.1,
                b: fallback_fg.2,
            }],
        };
        out.push(spans);
    }

    if out.is_empty() {
        out.push(vec![HighlightSpan {
            text: " ".to_string(),
            r: fallback_fg.0,
            g: fallback_fg.1,
            b: fallback_fg.2,
        }]);
    }
    out
}

fn escape_html_inline(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Colore un bloc de code en HTML inline (`<span style="color:#rrggbb">...</span>`).
pub fn highlight_code_html(code: &str, lang: &str) -> String {
    let ss = syntax_set();
    let syntax = find_syntax(ss, lang);
    let theme = select_theme(false);
    let mut highlighter = HighlightLines::new(syntax, theme);
    let mut out = String::new();

    for (idx, line) in code.lines().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let line_with_nl = format!("{line}\n");
        if let Ok(ranges) = highlighter.highlight_line(&line_with_nl, ss) {
            for (Style { foreground, .. }, text) in ranges {
                let clean = text.trim_end_matches(['\r', '\n']);
                if clean.is_empty() {
                    continue;
                }
                out.push_str(&format!(
                    "<span style=\"color:#{:02x}{:02x}{:02x}\">{}</span>",
                    foreground.r,
                    foreground.g,
                    foreground.b,
                    escape_html_inline(clean)
                ));
            }
        } else {
            out.push_str(&escape_html_inline(line));
        }
    }
    out
}
