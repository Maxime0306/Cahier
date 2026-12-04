use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use serde_json::Value;

use crate::models::{GrammarCheckResult, GrammarMatch};

pub const LANGUAGETOOL_URL: &str = "https://api.languagetool.org/v2/check";

fn fenced_code_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)```.*?```").expect("valid fenced code regex"))
}

fn block_latex_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)\$\$.*?\$\$").expect("valid block latex regex"))
}

fn inline_code_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"`[^`\n]+`").expect("valid inline code regex"))
}

fn url_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"https?://\S+").expect("valid url regex"))
}

fn byte_to_char_idx(char_byte_starts: &[usize], total_bytes: usize, byte_idx: usize) -> usize {
    if byte_idx >= total_bytes {
        return char_byte_starts.len();
    }
    char_byte_starts.binary_search(&byte_idx).unwrap_or_else(|i| i)
}

fn mask_regex_matches(
    text: &str,
    char_byte_starts: &[usize],
    chars: &mut [char],
    re: &Regex,
) {
    let total_bytes = text.len();
    for m in re.find_iter(text) {
        let start = byte_to_char_idx(char_byte_starts, total_bytes, m.start());
        let end = byte_to_char_idx(char_byte_starts, total_bytes, m.end());
        for ch in &mut chars[start..end] {
            if *ch != '\n' {
                *ch = ' ';
            }
        }
    }
}

fn mask_inline_latex(orig: &[char], chars: &mut [char]) {
    let n = orig.len();
    let mut i = 0usize;
    while i < n {
        if orig[i] == '$' {
            let prev_is_dollar = i > 0 && orig[i - 1] == '$';
            let next_is_dollar = i + 1 < n && orig[i + 1] == '$';
            if !prev_is_dollar && !next_is_dollar {
                let mut j = i + 1;
                let mut closed = None;
                while j < n {
                    if orig[j] == '\n' {
                        break;
                    }
                    if orig[j] == '$' {
                        if j > i + 1 && (j + 1 == n || orig[j + 1] != '$') {
                            closed = Some(j);
                        }
                        break;
                    }
                    j += 1;
                }
                if let Some(end_idx) = closed {
                    for ch in &mut chars[i..=end_idx] {
                        if *ch != '\n' {
                            *ch = ' ';
                        }
                    }
                    i = end_idx + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
}

/// Remplace les blocs de code, le code inline, les formules LaTeX (`$$...$$`, `$...$`)
/// et les URLs par des espaces en préservant exactement les sauts de ligne et la longueur en caractères.
pub fn mask_markdown_non_prose(text: &str) -> String {
    let orig: Vec<char> = text.chars().collect();
    let mut chars = orig.clone();
    let char_byte_starts: Vec<usize> = text.char_indices().map(|(b, _)| b).collect();

    mask_regex_matches(text, &char_byte_starts, &mut chars, fenced_code_re());
    mask_regex_matches(text, &char_byte_starts, &mut chars, block_latex_re());
    mask_regex_matches(text, &char_byte_starts, &mut chars, inline_code_re());
    mask_inline_latex(&orig, &mut chars);
    mask_regex_matches(text, &char_byte_starts, &mut chars, url_re());

    chars.into_iter().collect()
}

fn char_slice(chars: &[char], offset: usize, length: usize) -> String {
    if offset >= chars.len() || length == 0 {
        return String::new();
    }
    let end = offset.saturating_add(length).min(chars.len());
    chars[offset..end].iter().collect()
}

/// Interroge l'API LanguageTool pour détecter les fautes d'orthographe et de grammaire (`fr` ou `en`).
/// Retourne proprement `offline: true` si le service réseau est indisponible.
pub fn check_grammar(text: &str, language: &str) -> GrammarCheckResult {
    check_grammar_at(text, language, LANGUAGETOOL_URL)
}

/// Variante testable permettant de cibler une URL personnalisée (ou injoignable).
pub fn check_grammar_at(text: &str, language: &str, endpoint_url: &str) -> GrammarCheckResult {
    let lt_lang = match language {
        "en" => "en-US",
        _ => "fr",
    };

    let masked = mask_markdown_non_prose(text);
    if masked.trim().is_empty() {
        return GrammarCheckResult {
            language: language.to_string(),
            matches: Vec::new(),
            offline: false,
            error: None,
        };
    }

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(12))
        .build();

    let response = agent
        .post(endpoint_url)
        .set("Accept", "application/json")
        .send_form(&[("text", masked.as_str()), ("language", lt_lang)]);

    let payload: Value = match response {
        Ok(resp) => match resp.into_json::<Value>() {
            Ok(json) => json,
            Err(err) => {
                return GrammarCheckResult {
                    language: language.to_string(),
                    matches: Vec::new(),
                    offline: true,
                    error: Some(format!("Réponse LanguageTool invalide ({err}).")),
                };
            }
        },
        Err(err) => {
            return GrammarCheckResult {
                language: language.to_string(),
                matches: Vec::new(),
                offline: true,
                error: Some(format!("Service de correction indisponible ({err}).")),
            };
        }
    };

    let text_chars: Vec<char> = text.chars().collect();
    let mut matches = Vec::new();

    if let Some(raw_matches) = payload.get("matches").and_then(Value::as_array) {
        for m in raw_matches {
            let offset = m.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
            let length = m.get("length").and_then(Value::as_u64).unwrap_or(0) as usize;
            let replacements = m
                .get("replacements")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .take(5)
                        .filter_map(|r| r.get("value").and_then(Value::as_str))
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();

            let category = m
                .get("rule")
                .and_then(|r| r.get("category"))
                .and_then(|c| c.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            matches.push(GrammarMatch {
                offset,
                length,
                original: char_slice(&text_chars, offset, length),
                message: m
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                short_message: m
                    .get("shortMessage")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                category,
                replacements,
            });
        }
    }

    GrammarCheckResult {
        language: language.to_string(),
        matches,
        offline: false,
        error: None,
    }
}
