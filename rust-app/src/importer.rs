use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::models::DeckType;

fn fenced_json_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?is)```(?:json)?\s*(.*?)```").expect("valid fenced json regex"))
}

fn qr_question_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?im)^[ \t]*(?:\*\*)?Q(?:uestion)?[ \t]*\d*[ \t]*[:\-][ \t]*(?:\*\*)?[ \t]*")
            .expect("valid Q regex")
    })
}

fn qr_answer_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?im)\r?\n[ \t]*(?:\*\*)?R(?:éponse|eponse)?[ \t]*\d*[ \t]*[:\-][ \t]*(?:\*\*)?[ \t]*",
        )
        .expect("valid R regex")
    })
}

fn value_to_trimmed_string(val: Option<&Value>) -> String {
    match val {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn first_non_empty_str(obj: &Map<String, Value>, keys: &[&str]) -> String {
    for &key in keys {
        let s = value_to_trimmed_string(obj.get(key));
        if !s.is_empty() {
            return s;
        }
    }
    String::new()
}

fn parse_answer_index(val: Option<&Value>, choices_len: usize) -> usize {
    let parsed: Option<i64> = match val {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        _ => None,
    };
    match parsed {
        Some(idx) if idx >= 0 && (idx as usize) < choices_len => idx as usize,
        _ => 0,
    }
}

fn normalize_flashcard(raw: &Value) -> Option<Value> {
    let obj = raw.as_object()?;
    let front = first_non_empty_str(obj, &["front", "question", "q"]);
    let back = first_non_empty_str(obj, &["back", "answer", "reponse", "r"]);
    if front.is_empty() || back.is_empty() {
        return None;
    }
    Some(json!({
        "front": front,
        "back": back,
    }))
}

fn normalize_qcm(raw: &Value) -> Option<Value> {
    let obj = raw.as_object()?;
    let question = value_to_trimmed_string(obj.get("question"));
    if question.is_empty() {
        return None;
    }
    let choices_arr = obj
        .get("choices")
        .or_else(|| obj.get("options"))
        .and_then(Value::as_array)?;
    if choices_arr.len() < 2 {
        return None;
    }
    let clean_choices: Vec<String> = choices_arr
        .iter()
        .map(|c| value_to_trimmed_string(Some(c)))
        .filter(|c| !c.is_empty())
        .collect();
    if clean_choices.len() < 2 {
        return None;
    }
    let answer_index = parse_answer_index(obj.get("answer_index"), clean_choices.len());
    let explanation = first_non_empty_str(obj, &["explanation", "explication"]);
    Some(json!({
        "question": question,
        "choices": clean_choices,
        "answer_index": answer_index,
        "explanation": explanation,
    }))
}

/// Extrait un ou plusieurs decks (`flashcards` / `qcm`) depuis une réponse collée de Gemini.
/// Supporte les blocs ```` ```json ... ``` ````, le JSON brut, et le fallback Markdown `Q: ... / R: ...`.
pub fn extract_revision_decks(raw_text: &str) -> Vec<(DeckType, String, Vec<Value>)> {
    let mut found: Vec<(DeckType, String, Vec<Value>)> = Vec::new();

    // 1. Blocs JSON fenced
    let mut candidates: Vec<&str> = fenced_json_re()
        .captures_iter(raw_text)
        .filter_map(|cap| cap.get(1).map(|m| m.as_str()))
        .collect();

    // Si aucun bloc fenced, tenter de parser le texte entier comme JSON
    let stripped = raw_text.trim();
    if candidates.is_empty() && (stripped.starts_with('{') || stripped.starts_with('[')) {
        candidates.push(stripped);
    }

    for block in candidates {
        let Ok(data) = serde_json::from_str::<Value>(block.trim()) else {
            continue;
        };

        let objects: Vec<&Value> = match &data {
            Value::Array(arr) => arr.iter().collect(),
            other => vec![other],
        };

        for val in objects {
            let Some(obj) = val.as_object() else {
                continue;
            };
            let raw_type = value_to_trimmed_string(obj.get("type")).to_lowercase();
            let Some(raw_items) = obj.get("items").and_then(Value::as_array) else {
                continue;
            };
            if raw_items.is_empty() {
                continue;
            }
            let title = value_to_trimmed_string(obj.get("title"));
            let first_obj = raw_items[0].as_object();

            let is_flashcards = raw_type == "flashcards"
                || (raw_type.is_empty()
                    && first_obj.is_some_and(|o| o.contains_key("front") || o.contains_key("back")));
            let is_qcm = raw_type == "qcm"
                || (raw_type.is_empty() && first_obj.is_some_and(|o| o.contains_key("choices")));

            if is_flashcards {
                let items: Vec<Value> = raw_items.iter().filter_map(normalize_flashcard).collect();
                if !items.is_empty() {
                    found.push((DeckType::Flashcards, title, items));
                }
            } else if is_qcm {
                let items: Vec<Value> = raw_items.iter().filter_map(normalize_qcm).collect();
                if !items.is_empty() {
                    found.push((DeckType::Qcm, title, items));
                }
            }
        }
    }

    if !found.is_empty() {
        return found;
    }

    // 2. Fallback Markdown simple : paires Q: ... / R: ...
    let q_matches: Vec<_> = qr_question_re().find_iter(raw_text).collect();
    let mut qr_items: Vec<Value> = Vec::new();

    for (idx, q_match) in q_matches.iter().enumerate() {
        let chunk_end = q_matches
            .get(idx + 1)
            .map_or(raw_text.len(), |next| next.start());
        let body_slice = &raw_text[q_match.end()..chunk_end];
        if let Some(r_match) = qr_answer_re().find(body_slice) {
            let front = body_slice[..r_match.start()].trim();
            let back = body_slice[r_match.end()..].trim();
            if !front.is_empty() && !back.is_empty() {
                qr_items.push(json!({
                    "front": front,
                    "back": back,
                }));
            }
        }
    }

    if !qr_items.is_empty() {
        found.push((
            DeckType::Flashcards,
            "Flashcards importées".to_string(),
            qr_items,
        ));
    }

    found
}
