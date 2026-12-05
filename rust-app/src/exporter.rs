use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Write};
use std::sync::OnceLock;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use image::GenericImageView;
use regex::Regex;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::models::NoteDetail;
use crate::storage::Storage;
use crate::syntax::{highlight_code_html, highlight_code_lines};

fn img_pattern_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^!\[([^\]]*)\]\(/api/assets/([a-zA-Z0-9._-]+\.(?:png|jpg|jpeg|webp))(?:\?[^)]*)?\)$")
            .expect("valid img regex")
    })
}

fn heading_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(#{1,4})\s+(.*)$").expect("valid heading regex"))
}

fn table_sep_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\|[\s:\-|]+\|$").expect("valid table sep regex"))
}

fn list_item_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^([-*+]|\d+\.)\s+").expect("valid list item regex"))
}

fn ordered_item_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\d+\.\s+").expect("valid ordered item regex"))
}

fn inline_bold_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\*\*(.+?)\*\*").expect("valid bold regex"))
}

fn inline_italic_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\*(.+?)\*").expect("valid italic regex"))
}

fn inline_code_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"`([^`]+)`").expect("valid code regex"))
}

fn inline_tokens_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(\*\*[^*]+\*\*|`[^`]+`|\*[^*]+\*)").expect("valid inline tokens regex")
    })
}

fn checkbox_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[-*+]\s+\[([ xX])\]\s+(.*)$").expect("valid checkbox regex"))
}

fn callout_head_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\[!([A-Za-zÀ-ÖØ-öø-ÿ_]+)\]\s*(.*)$").expect("valid callout regex")
    })
}

#[derive(Debug, Clone)]
enum Block {
    Heading { level: usize, text: String },
    Paragraph { text: String },
    Quote { text: String },
    Callout { kind: String, title: String, text: String },
    Code { lang: String, text: String },
    List { ordered: bool, items: Vec<String> },
    CheckItem { checked: bool, text: String },
    Table { header: Vec<String>, rows: Vec<Vec<String>> },
    Image { alt: String, filename: String },
}

#[derive(Debug, Clone)]
enum InlineSpan {
    Plain(String),
    Bold(String),
    Italic(String),
    Code(String),
}

fn parse_blocks(markdown_text: &str) -> Vec<Block> {
    let lines: Vec<&str> = markdown_text.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0usize;
    let n = lines.len();

    while i < n {
        let stripped = lines[i].trim();
        if stripped.is_empty() {
            i += 1;
            continue;
        }

        // Bloc de code ```lang
        if let Some(rest) = stripped.strip_prefix("```") {
            let lang = rest.trim().to_string();
            let mut code_lines = Vec::new();
            i += 1;
            while i < n && !lines[i].trim().starts_with("```") {
                code_lines.push(lines[i]);
                i += 1;
            }
            if i < n {
                i += 1;
            }
            blocks.push(Block::Code {
                lang,
                text: code_lines.join("\n"),
            });
            continue;
        }

        // Citation > ou Callout > [!TYPE]
        if stripped.starts_with('>') {
            let mut q_lines = Vec::new();
            while i < n && lines[i].trim().starts_with('>') {
                let q = lines[i].trim().trim_start_matches('>').trim();
                q_lines.push(q);
                i += 1;
            }
            if let Some(first) = q_lines.first() {
                if let Some(cap) = callout_head_re().captures(first) {
                    let kind = cap.get(1).map_or("NOTE", |m| m.as_str()).to_uppercase();
                    let title = cap.get(2).map_or("", |m| m.as_str()).trim().to_string();
                    let final_title = if title.is_empty() { kind.clone() } else { title };
                    let body_text = q_lines[1..].join("\n");
                    blocks.push(Block::Callout {
                        kind,
                        title: final_title,
                        text: body_text,
                    });
                    continue;
                }
            }
            blocks.push(Block::Quote {
                text: q_lines.join("\n"),
            });
            continue;
        }

        // Cases à cocher - [ ] / - [x]
        if let Some(cap) = checkbox_re().captures(stripped) {
            let checked = cap.get(1).map_or(" ", |m| m.as_str()).eq_ignore_ascii_case("x");
            let text = cap.get(2).map_or("", |m| m.as_str()).to_string();
            blocks.push(Block::CheckItem { checked, text });
            i += 1;
            continue;
        }

        // Bloc image seule
        if let Some(cap) = img_pattern_re().captures(stripped) {
            let alt = cap
                .get(1)
                .map(|m| m.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("Schéma")
                .to_string();
            let filename = cap.get(2).map(|m| m.as_str()).unwrap_or("").to_string();
            blocks.push(Block::Image { alt, filename });
            i += 1;
            continue;
        }

        // Titres # / ## / ### / ####
        if let Some(cap) = heading_re().captures(stripped) {
            let level = cap.get(1).map_or(1, |m| m.as_str().len());
            let text = cap.get(2).map_or("", |m| m.as_str()).trim().to_string();
            blocks.push(Block::Heading { level, text });
            i += 1;
            continue;
        }

        // Tableau Markdown | ... |
        if stripped.starts_with('|') && i + 1 < n && table_sep_re().is_match(lines[i + 1].trim()) {
            let header = parse_table_row(stripped);
            i += 2;
            let mut rows = Vec::new();
            while i < n && lines[i].trim().starts_with('|') {
                rows.push(parse_table_row(lines[i].trim()));
                i += 1;
            }
            blocks.push(Block::Table { header, rows });
            continue;
        }

        // Liste à puces ou numérotée
        if list_item_re().is_match(stripped) {
            let ordered = ordered_item_re().is_match(stripped);
            let mut items = Vec::new();
            while i < n && list_item_re().is_match(lines[i].trim()) {
                let item = list_item_re().replace(lines[i].trim(), "").to_string();
                items.push(item);
                i += 1;
            }
            blocks.push(Block::List { ordered, items });
            continue;
        }

        // Paragraphe standard
        let mut para_lines = vec![stripped];
        i += 1;
        while i < n {
            let next = lines[i].trim();
            if next.is_empty()
                || next.starts_with("```")
                || next.starts_with('#')
                || next.starts_with('>')
                || next.starts_with('|')
                || list_item_re().is_match(next)
                || img_pattern_re().is_match(next)
            {
                break;
            }
            para_lines.push(next);
            i += 1;
        }
        blocks.push(Block::Paragraph {
            text: para_lines.join(" "),
        });
    }

    blocks
}

fn parse_table_row(line: &str) -> Vec<String> {
    line.trim_matches('|')
        .split('|')
        .map(|c| c.trim().to_string())
        .collect()
}

fn strip_inline_md(text: &str) -> String {
    let s1 = inline_bold_re().replace_all(text, "$1");
    let s2 = inline_italic_re().replace_all(&s1, "$1");
    inline_code_re().replace_all(&s2, "$1").into_owned()
}

fn tokenize_inline(text: &str) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    let mut last = 0usize;
    for m in inline_tokens_re().find_iter(text) {
        if m.start() > last {
            spans.push(InlineSpan::Plain(text[last..m.start()].to_string()));
        }
        let tok = m.as_str();
        if tok.starts_with("**") && tok.ends_with("**") && tok.len() >= 4 {
            spans.push(InlineSpan::Bold(tok[2..tok.len() - 2].to_string()));
        } else if tok.starts_with('`') && tok.ends_with('`') && tok.len() >= 2 {
            spans.push(InlineSpan::Code(tok[1..tok.len() - 1].to_string()));
        } else if tok.starts_with('*') && tok.ends_with('*') && tok.len() >= 2 {
            spans.push(InlineSpan::Italic(tok[1..tok.len() - 1].to_string()));
        } else {
            spans.push(InlineSpan::Plain(tok.to_string()));
        }
        last = m.end();
    }
    if last < text.len() {
        spans.push(InlineSpan::Plain(text[last..].to_string()));
    }
    spans
}

fn escape_html(input: &str) -> String {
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

fn render_inline_html(text: &str) -> String {
    let mut out = String::new();
    for span in tokenize_inline(text) {
        match span {
            InlineSpan::Plain(s) => out.push_str(&escape_html(&s)),
            InlineSpan::Bold(s) => {
                out.push_str("<strong>");
                out.push_str(&escape_html(&s));
                out.push_str("</strong>");
            }
            InlineSpan::Italic(s) => {
                out.push_str("<em>");
                out.push_str(&escape_html(&s));
                out.push_str("</em>");
            }
            InlineSpan::Code(s) => {
                out.push_str("<code>");
                out.push_str(&escape_html(&s));
                out.push_str("</code>");
            }
        }
    }
    out
}

/// Exporte une note en Markdown enrichi de son en-tête de métadonnées.
pub fn export_markdown(note: &NoteDetail) -> Vec<u8> {
    let mut header = format!(
        "# {}\n\n> Matière : {} | Type : {}",
        note.title, note.subject, note.kind
    );
    if !note.tags.is_empty() {
        header.push_str(&format!(" | Tags : {}", note.tags.join(", ")));
    }
    format!("{header}\n\n{}\n", note.content.trim()).into_bytes()
}

/// Exporte une note en texte brut sans balisage inline.
pub fn export_txt(note: &NoteDetail) -> Vec<u8> {
    let sep = "=".repeat(50);
    let body = strip_inline_md(&note.content);
    let raw = format!(
        "{}\nMatière : {} | Type : {}\n{}\n\n{}",
        note.title.to_uppercase(),
        note.subject,
        note.kind,
        sep,
        body
    );
    format!("{}\n", raw.trim()).into_bytes()
}

/// Exporte une note en HTML autonome (KaTeX + schémas PNG embarqués en base64).
pub fn export_html(note: &NoteDetail, storage: &Storage) -> Vec<u8> {
    let blocks = parse_blocks(&note.content);
    let mut body_parts = Vec::new();

    for block in blocks {
        match block {
            Block::Heading { level, text } => {
                let lvl = level.clamp(1, 4);
                body_parts.push(format!("<h{lvl}>{}</h{lvl}>", render_inline_html(&text)));
            }
            Block::Paragraph { text } => {
                body_parts.push(format!("<p>{}</p>", render_inline_html(&text)));
            }
            Block::Quote { text } => {
                let formatted = render_inline_html(&text).replace('\n', "<br>");
                body_parts.push(format!("<blockquote>{formatted}</blockquote>"));
            }
            Block::Callout { kind, title, text } => {
                let cls = if kind.contains("ATTENTION") || kind.contains("WARNING") {
                    "callout callout-danger"
                } else {
                    "callout"
                };
                let formatted = render_inline_html(&text).replace('\n', "<br>");
                body_parts.push(format!(
                    "<div class=\"{cls}\"><div class=\"callout-title\">{}</div><div>{formatted}</div></div>",
                    escape_html(&title)
                ));
            }
            Block::CheckItem { checked, text } => {
                let mark = if checked { "☑" } else { "☐" };
                body_parts.push(format!(
                    "<div class=\"check-item\"><span>{mark}</span> <span>{}</span></div>",
                    render_inline_html(&text)
                ));
            }
            Block::Code { lang, text } => {
                body_parts.push(format!(
                    "<pre><code>{}</code></pre>",
                    highlight_code_html(&text, &lang)
                ));
            }
            Block::List { ordered, items } => {
                let tag = if ordered { "ol" } else { "ul" };
                let lis: String = items
                    .iter()
                    .map(|it| format!("<li>{}</li>", render_inline_html(it)))
                    .collect();
                body_parts.push(format!("<{tag}>{lis}</{tag}>"));
            }
            Block::Table { header, rows } => {
                let ths: String = header
                    .iter()
                    .map(|c| format!("<th>{}</th>", render_inline_html(c)))
                    .collect();
                let mut trs = String::new();
                for row in rows {
                    let tds: String = row
                        .iter()
                        .map(|c| format!("<td>{}</td>", render_inline_html(c)))
                        .collect();
                    trs.push_str(&format!("<tr>{tds}</tr>"));
                }
                body_parts.push(format!(
                    "<table><thead><tr>{ths}</tr></thead><tbody>{trs}</tbody></table>"
                ));
            }
            Block::Image { alt, filename } => {
                if let Some(asset_path) = storage.get_asset_path(&filename) {
                    if let Ok(bytes) = fs::read(&asset_path) {
                        let ext = asset_path
                            .extension()
                            .and_then(|e| e.to_str())
                            .unwrap_or("png")
                            .to_lowercase();
                        let mime = match ext.as_str() {
                            "jpg" | "jpeg" => "image/jpeg",
                            "webp" => "image/webp",
                            _ => "image/png",
                        };
                        let b64 = BASE64_STANDARD.encode(&bytes);
                        let alt_esc = escape_html(&alt);
                        body_parts.push(format!(
                            "<figure><img src=\"data:{mime};base64,{b64}\" alt=\"{alt_esc}\" /><figcaption>{alt_esc}</figcaption></figure>"
                        ));
                    }
                }
            }
        }
    }

    let tags_html = if note.tags.is_empty() {
        String::new()
    } else {
        let joined: Vec<String> = note.tags.iter().map(|t| escape_html(t)).collect();
        format!(" · {}", joined.join(", "))
    };

    let title_esc = escape_html(&note.title);
    let subject_esc = escape_html(&note.subject);
    let kind_esc = escape_html(note.kind.as_str());
    let body_html = body_parts.join("");

    let doc = format!(
        r#"<!DOCTYPE html>
<html lang="fr">
<head>
  <meta charset="UTF-8" />
  <title>{title_esc}</title>
  <link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/katex.min.css" />
  <script defer src="https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/katex.min.js"></script>
  <script defer src="https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/contrib/auto-render.min.js"
    onload="renderMathInElement(document.body, {{delimiters:[{{left:'$$',right:'$$',display:true}},{{left:'$',right:'$',display:false}}],throwOnError:false}});"></script>
  <style>
    body {{ font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Helvetica, Arial, sans-serif; color: #37352f; max-width: 780px; margin: 40px auto; padding: 0 24px; line-height: 1.7; }}
    .meta {{ color: #787774; font-size: 13px; border-bottom: 1px solid #e9e9e7; padding-bottom: 12px; margin-bottom: 24px; }}
    h1 {{ font-size: 30px; margin-bottom: 6px; }}
    pre {{ background: #f7f6f3; padding: 14px; border-radius: 6px; overflow-x: auto; border: 1px solid #e9e9e7; }}
    code {{ font-family: ui-monospace, SFMono-Regular, Menlo, monospace; background: #f7f6f3; padding: 2px 5px; border-radius: 4px; font-size: 0.9em; }}
    pre code {{ background: transparent; padding: 0; }}
    blockquote {{ border-left: 3px solid #37352f; margin: 12px 0; padding: 4px 14px; color: #555; }}
    .callout {{ border: 1px solid #d0e2ff; border-left: 4px solid #007aff; background: #f5f9ff; border-radius: 10px; padding: 10px 14px; margin: 12px 0; }}
    .callout-danger {{ border-color: #ffd5d2; border-left-color: #ff3b30; background: #fff6f5; }}
    .callout-title {{ font-weight: 700; margin-bottom: 4px; }}
    .check-item {{ margin: 4px 0; }}
    table {{ border-collapse: collapse; width: 100%; margin: 14px 0; }}
    th, td {{ border: 1px solid #e9e9e7; padding: 7px 10px; text-align: left; }}
    th {{ background: #f7f7f5; }}
    figure {{ margin: 16px 0; text-align: center; }}
    figure img {{ max-width: 100%; border: 1px solid #e9e9e7; border-radius: 6px; }}
    figcaption {{ font-size: 12px; color: #787774; margin-top: 4px; }}
  </style>
</head>
<body>
  <h1>{title_esc}</h1>
  <div class="meta">{subject_esc} · {kind_esc}{tags_html}</div>
  {body_html}
</body>
</html>"#
    );

    doc.into_bytes()
}

// =============================================================================
// Export DOCX (OOXML pur Rust)
// =============================================================================

fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        // Filtrer les caractères de contrôle interdits en XML 1.0
        if ch.is_control() && ch != '\t' && ch != '\n' && ch != '\r' {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn docx_run_plain(text: &str, rpr: &str) -> String {
    let mut out = String::from("<w:r>");
    if !rpr.is_empty() {
        out.push_str("<w:rPr>");
        out.push_str(rpr);
        out.push_str("</w:rPr>");
    }
    let lines: Vec<&str> = text.split('\n').collect();
    for (idx, line) in lines.iter().enumerate() {
        if idx > 0 {
            out.push_str("<w:br/>");
        }
        out.push_str("<w:t xml:space=\"preserve\">");
        out.push_str(&escape_xml(line));
        out.push_str("</w:t>");
    }
    out.push_str("</w:r>");
    out
}

fn docx_inline_runs(text: &str) -> String {
    let mut out = String::new();
    for span in tokenize_inline(text) {
        match span {
            InlineSpan::Plain(s) => out.push_str(&docx_run_plain(&s, "")),
            InlineSpan::Bold(s) => out.push_str(&docx_run_plain(&s, "<w:b/>")),
            InlineSpan::Italic(s) => out.push_str(&docx_run_plain(&s, "<w:i/>")),
            InlineSpan::Code(s) => out.push_str(&docx_run_plain(
                &s,
                "<w:rFonts w:ascii=\"Courier New\" w:hAnsi=\"Courier New\"/><w:sz w:val=\"19\"/>",
            )),
        }
    }
    out
}

struct DocxImagePart {
    rid: String,
    zip_path: String,
    media_name: String,
    bytes: Vec<u8>,
}

fn measure_image_emu(bytes: &[u8]) -> (u64, u64) {
    const TARGET_WIDTH_EMU: u64 = 5_303_520; // 5.8 inches * 914400 EMU/inch
    const DEFAULT_HEIGHT_EMU: u64 = 3_200_400; // 3.5 inches

    if let Ok(img) = image::load_from_memory(bytes) {
        let (w, h) = img.dimensions();
        if w > 0 && h > 0 {
            let cy = (TARGET_WIDTH_EMU * (h as u64)) / (w as u64);
            return (TARGET_WIDTH_EMU, cy.max(91440));
        }
    }
    (TARGET_WIDTH_EMU, DEFAULT_HEIGHT_EMU)
}

/// Exporte une note au format OOXML `.docx` valide (archive ZIP complète).
pub fn export_docx(note: &NoteDetail, storage: &Storage) -> Result<Vec<u8>, String> {
    let blocks = parse_blocks(&note.content);
    let mut body = String::new();
    let mut images: Vec<DocxImagePart> = Vec::new();
    let mut next_rid = 2usize; // rId1 réservé à styles.xml
    let mut doc_pr_id = 1usize;

    // Titre principal
    body.push_str(&format!(
        "<w:p><w:pPr><w:pStyle w:val=\"Title\"/></w:pPr>{}</w:p>",
        docx_run_plain(&note.title, "")
    ));

    // Ligne de métadonnées
    let mut meta_text = format!("Matière : {}  |  Type : {}", note.subject, note.kind);
    if !note.tags.is_empty() {
        meta_text.push_str(&format!("  |  Tags : {}", note.tags.join(", ")));
    }
    body.push_str(&format!(
        "<w:p>{}</w:p>",
        docx_run_plain(&meta_text, "<w:color w:val=\"787774\"/><w:sz w:val=\"20\"/>")
    ));

    for block in blocks {
        match block {
            Block::Heading { level, text } => {
                let lvl = level.clamp(1, 4);
                let clean = strip_inline_md(&text);
                body.push_str(&format!(
                    "<w:p><w:pPr><w:pStyle w:val=\"Heading{lvl}\"/></w:pPr>{}</w:p>",
                    docx_run_plain(&clean, "")
                ));
            }
            Block::Paragraph { text } => {
                body.push_str(&format!("<w:p>{}</w:p>", docx_inline_runs(&text)));
            }
            Block::Quote { text } => {
                body.push_str(&format!(
                    "<w:p><w:pPr><w:pStyle w:val=\"Quote\"/></w:pPr>{}</w:p>",
                    docx_inline_runs(&text)
                ));
            }
            Block::Callout { kind, title, text } => {
                let is_danger = kind.contains("ATTENTION") || kind.contains("WARNING");
                let bar = if is_danger { "FF3B30" } else { "007AFF" };
                let fill = if is_danger { "FFF6F5" } else { "F5F9FF" };
                body.push_str(&format!(
                    "<w:p><w:pPr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{fill}\"/><w:pBdr><w:left w:val=\"single\" w:sz=\"18\" w:space=\"8\" w:color=\"{bar}\"/></w:pBdr></w:pPr>{}</w:p>",
                    docx_run_plain(&format!("[{kind}] {title}"), &format!("<w:b/><w:color w:val=\"{bar}\"/>"))
                ));
                if !text.is_empty() {
                    body.push_str(&format!(
                        "<w:p><w:pPr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{fill}\"/><w:pBdr><w:left w:val=\"single\" w:sz=\"18\" w:space=\"8\" w:color=\"{bar}\"/></w:pBdr></w:pPr>{}</w:p>",
                        docx_inline_runs(&text)
                    ));
                }
            }
            Block::CheckItem { checked, text } => {
                let box_ch = if checked { "☑ " } else { "☐ " };
                body.push_str(&format!(
                    "<w:p><w:pPr><w:ind w:left=\"360\"/></w:pPr>{}{}</w:p>",
                    docx_run_plain(box_ch, ""),
                    docx_inline_runs(&text)
                ));
            }
            Block::Code { text, .. } => {
                body.push_str(&format!(
                    "<w:p><w:pPr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F7F6F3\"/><w:spacing w:before=\"120\" w:after=\"120\"/></w:pPr>{}</w:p>",
                    docx_run_plain(
                        &text,
                        "<w:rFonts w:ascii=\"Courier New\" w:hAnsi=\"Courier New\"/><w:sz w:val=\"19\"/>"
                    )
                ));
            }
            Block::List { ordered, items } => {
                for (idx, item) in items.iter().enumerate() {
                    let prefix = if ordered {
                        format!("{}. ", idx + 1)
                    } else {
                        "• ".to_string()
                    };
                    body.push_str(&format!(
                        "<w:p><w:pPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr>{}{}</w:p>",
                        docx_run_plain(&prefix, ""),
                        docx_inline_runs(item)
                    ));
                }
            }
            Block::Table { header, rows } => {
                let cols = header.len().max(1);
                let col_w = 9026 / cols;
                body.push_str("<w:tbl><w:tblPr><w:tblW w:w=\"9026\" w:type=\"dxa\"/><w:tblBorders><w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"D3D3D0\"/><w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"D3D3D0\"/><w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"D3D3D0\"/><w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"D3D3D0\"/><w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"E9E9E7\"/><w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"E9E9E7\"/></w:tblBorders></w:tblPr><w:tblGrid>");
                for _ in 0..cols {
                    body.push_str(&format!("<w:gridCol w:w=\"{col_w}\"/>"));
                }
                body.push_str("</w:tblGrid>");

                // Header row
                body.push_str("<w:tr>");
                for c_idx in 0..cols {
                    let cell_text = header.get(c_idx).map_or("", String::as_str);
                    let clean = strip_inline_md(cell_text);
                    body.push_str(&format!(
                        "<w:tc><w:tcPr><w:tcW w:w=\"{col_w}\" w:type=\"dxa\"/><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F7F7F5\"/></w:tcPr><w:p>{}</w:p></w:tc>",
                        docx_run_plain(&clean, "<w:b/>")
                    ));
                }
                body.push_str("</w:tr>");

                // Body rows
                for row in rows {
                    body.push_str("<w:tr>");
                    for c_idx in 0..cols {
                        let cell_text = row.get(c_idx).map_or("", String::as_str);
                        let clean = strip_inline_md(cell_text);
                        body.push_str(&format!(
                            "<w:tc><w:tcPr><w:tcW w:w=\"{col_w}\" w:type=\"dxa\"/></w:tcPr><w:p>{}</w:p></w:tc>",
                            docx_run_plain(&clean, "")
                        ));
                    }
                    body.push_str("</w:tr>");
                }
                body.push_str("</w:tbl>");
            }
            Block::Image { alt, filename } => {
                if let Some(asset_path) = storage.get_asset_path(&filename) {
                    if let Ok(img_bytes) = fs::read(&asset_path) {
                        let ext = asset_path
                            .extension()
                            .and_then(|e| e.to_str())
                            .unwrap_or("png")
                            .to_lowercase();
                        let rid = format!("rId{next_rid}");
                        let img_num = images.len() + 1;
                        let media_name = format!("image{img_num}.{ext}");
                        let zip_path = format!("word/media/{media_name}");
                        let (cx, cy) = measure_image_emu(&img_bytes);
                        let pr_id = doc_pr_id;
                        next_rid += 1;
                        doc_pr_id += 1;

                        body.push_str(&format!(
                            "<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><wp:docPr id=\"{pr_id}\" name=\"Picture {pr_id}\"/><wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" noChangeAspect=\"1\"/></wp:cNvGraphicFramePr><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:nvPicPr><pic:cNvPr id=\"{pr_id}\" name=\"{media_name}\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
                        ));
                        body.push_str(&format!(
                            "<w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr>{}</w:p>",
                            docx_run_plain(
                                &alt,
                                "<w:i/><w:color w:val=\"787774\"/><w:sz w:val=\"18\"/>"
                            )
                        ));

                        images.push(DocxImagePart {
                            rid,
                            zip_path,
                            media_name,
                            bytes: img_bytes,
                        });
                    }
                }
            }
        }
    }

    let document_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
        xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
        xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
        xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
        xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
        <w:body>{body}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\"/></w:sectPr></w:body></w:document>"
    );

    let content_types_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="png" ContentType="image/png"/>
  <Default Extension="jpg" ContentType="image/jpeg"/>
  <Default Extension="jpeg" ContentType="image/jpeg"/>
  <Default Extension="webp" ContentType="image/webp"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
</Types>"#;

    let root_rels_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

    let mut doc_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
           <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\n",
    );
    for img in &images {
        doc_rels.push_str(&format!(
            "  <Relationship Id=\"{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/{}\"/>\n",
            img.rid, img.media_name
        ));
    }
    doc_rels.push_str("</Relationships>");

    let styles_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults>
    <w:rPrDefault>
      <w:rPr>
        <w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/>
        <w:sz w:val="22"/>
        <w:color w:val="37352F"/>
      </w:rPr>
    </w:rPrDefault>
    <w:pPrDefault>
      <w:pPr>
        <w:spacing w:after="120" w:line="276" w:lineRule="auto"/>
      </w:pPr>
    </w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal">
    <w:name w:val="Normal"/>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Title">
    <w:name w:val="Title"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:spacing w:before="0" w:after="120"/></w:pPr>
    <w:rPr><w:b/><w:sz w:val="44"/><w:color w:val="2D2B26"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading1">
    <w:name w:val="heading 1"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:before="240" w:after="100"/><w:outlineLvl w:val="0"/></w:pPr>
    <w:rPr><w:b/><w:sz w:val="32"/><w:color w:val="2D2B26"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading2">
    <w:name w:val="heading 2"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:before="200" w:after="80"/><w:outlineLvl w:val="1"/></w:pPr>
    <w:rPr><w:b/><w:sz w:val="28"/><w:color w:val="2D2B26"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading3">
    <w:name w:val="heading 3"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:before="160" w:after="60"/><w:outlineLvl w:val="2"/></w:pPr>
    <w:rPr><w:b/><w:sz w:val="24"/><w:color w:val="37352F"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Heading4">
    <w:name w:val="heading 4"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr><w:keepNext/><w:spacing w:before="140" w:after="60"/><w:outlineLvl w:val="3"/></w:pPr>
    <w:rPr><w:b/><w:sz w:val="22"/><w:color w:val="37352F"/></w:rPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="Quote">
    <w:name w:val="Quote"/>
    <w:basedOn w:val="Normal"/>
    <w:pPr>
      <w:ind w:left="360"/>
      <w:pBdr><w:left w:val="single" w:sz="12" w:space="8" w:color="37352F"/></w:pBdr>
    </w:pPr>
    <w:rPr><w:i/><w:color w:val="5F5E5A"/></w:rPr>
  </w:style>
</w:styles>"#;

    let buf = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(buf);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let entries: [(&str, &[u8]); 5] = [
        ("[Content_Types].xml", content_types_xml.as_bytes()),
        ("_rels/.rels", root_rels_xml.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
        ("word/styles.xml", styles_xml.as_bytes()),
        ("word/document.xml", document_xml.as_bytes()),
    ];

    for (name, data) in entries {
        zip.start_file(name, opts)
            .map_err(|e| format!("Erreur création entrée DOCX '{name}' : {e}"))?;
        zip.write_all(data)
            .map_err(|e| format!("Erreur écriture entrée DOCX '{name}' : {e}"))?;
    }

    for img in images {
        zip.start_file(&img.zip_path, opts)
            .map_err(|e| format!("Erreur création média DOCX '{}' : {e}", img.zip_path))?;
        zip.write_all(&img.bytes)
            .map_err(|e| format!("Erreur écriture média DOCX '{}' : {e}", img.zip_path))?;
    }

    let finished = zip
        .finish()
        .map_err(|e| format!("Erreur finalisation archive DOCX : {e}"))?;
    Ok(finished.into_inner())
}

// =============================================================================
// Export PDF 1.4 pur Rust (WinAnsi / Latin-1)
// =============================================================================

#[derive(Debug, Clone, Copy)]
enum PdfFont {
    Helvetica,
    HelveticaBold,
    HelveticaOblique,
    Courier,
}

impl PdfFont {
    fn resource_name(self) -> &'static str {
        match self {
            PdfFont::Helvetica => "F1",
            PdfFont::HelveticaBold => "F2",
            PdfFont::HelveticaOblique => "F3",
            PdfFont::Courier => "F4",
        }
    }
}

fn push_winansi_char(out: &mut Vec<u8>, ch: char) {
    match ch {
        '\t' => out.extend_from_slice(b"    "),
        '\u{00A0}' | '\u{202F}' | '\u{2009}' => out.push(b' '),
        ' '..='~' => out.push(ch as u8),
        '\u{00A1}'..='\u{00FF}' => out.push(ch as u8),
        // Plage WinAnsi 0x80..0x9F
        '€' => out.push(0x80),
        '‚' => out.push(0x82),
        'ƒ' => out.push(0x83),
        '„' => out.push(0x84),
        '…' => out.push(0x85),
        '†' => out.push(0x86),
        '‡' => out.push(0x87),
        'ˆ' => out.push(0x88),
        '‰' => out.push(0x89),
        'Š' => out.push(0x8A),
        '‹' => out.push(0x8B),
        'Œ' => out.push(0x8C),
        'Ž' => out.push(0x8E),
        '‘' => out.push(0x91),
        '’' => out.push(0x92),
        '“' => out.push(0x93),
        '”' => out.push(0x94),
        '•' => out.push(0x95),
        '–' => out.push(0x96),
        '—' => out.push(0x97),
        '˜' => out.push(0x98),
        '™' => out.push(0x99),
        'š' => out.push(0x9A),
        '›' => out.push(0x9B),
        'œ' => out.push(0x9C),
        'ž' => out.push(0x9E),
        'Ÿ' => out.push(0x9F),
        // Remplacements lisibles pour symboles fréquents hors WinAnsi
        '│' | '┃' | '║' => out.push(b'|'),
        '→' => out.extend_from_slice(b"->"),
        '←' => out.extend_from_slice(b"<-"),
        '↔' => out.extend_from_slice(b"<->"),
        '⇒' => out.extend_from_slice(b"=>"),
        '⇔' => out.extend_from_slice(b"<=>"),
        '⟹' => out.extend_from_slice(b"==>"),
        '≤' => out.extend_from_slice(b"<="),
        '≥' => out.extend_from_slice(b">="),
        '≠' => out.extend_from_slice(b"!="),
        '≈' => out.push(b'~'),
        '∞' => out.extend_from_slice(b"inf"),
        '∑' => out.extend_from_slice(b"Sum"),
        '∏' => out.extend_from_slice(b"Prod"),
        '√' => out.extend_from_slice(b"sqrt"),
        '∈' => out.extend_from_slice(b"in"),
        '∉' => out.extend_from_slice(b"not in"),
        '∅' => out.extend_from_slice(b"{}"),
        '∀' => out.extend_from_slice(b"forall"),
        '∃' => out.extend_from_slice(b"exists"),
        'α' => out.extend_from_slice(b"alpha"),
        'β' => out.extend_from_slice(b"beta"),
        'γ' => out.extend_from_slice(b"gamma"),
        'δ' => out.extend_from_slice(b"delta"),
        'ε' => out.extend_from_slice(b"eps"),
        'θ' => out.extend_from_slice(b"theta"),
        'λ' => out.extend_from_slice(b"lambda"),
        'μ' => out.extend_from_slice(b"mu"),
        'π' => out.extend_from_slice(b"pi"),
        'σ' => out.extend_from_slice(b"sigma"),
        'φ' => out.extend_from_slice(b"phi"),
        'ω' => out.extend_from_slice(b"omega"),
        'Δ' => out.extend_from_slice(b"Delta"),
        'Σ' => out.extend_from_slice(b"Sigma"),
        'Ω' => out.extend_from_slice(b"Omega"),
        '✓' | '✔' => out.extend_from_slice(b"[v]"),
        '✗' | '✘' => out.extend_from_slice(b"[x]"),
        '\r' | '\n' => {}
        _ => out.push(b'?'),
    }
}

fn to_winansi_bytes(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for ch in s.chars() {
        push_winansi_char(&mut out, ch);
    }
    out
}

fn format_pdf_literal(s: &str) -> String {
    let bytes = to_winansi_bytes(s);
    let mut out = String::with_capacity(bytes.len() + 2);
    out.push('(');
    for b in bytes {
        match b {
            b'(' => out.push_str("\\("),
            b')' => out.push_str("\\)"),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7E => out.push(b as char),
            other => out.push_str(&format!("\\{:03o}", other)),
        }
    }
    out.push(')');
    out
}

fn char_width_factor(b: u8, font: PdfFont) -> f64 {
    if matches!(font, PdfFont::Courier) {
        return 0.60;
    }
    let scale = if matches!(font, PdfFont::HelveticaBold) {
        1.06
    } else {
        1.0
    };
    let w = match b {
        b' ' => 0.28,
        b'!' | b'.' | b',' | b':' | b';' | b'\'' | b'|' | b'i' | b'l' | b'j' | b'I' => 0.28,
        b'f' | b'r' | b't' | b'(' | b')' | b'[' | b']' | b'-' | b'/' => 0.34,
        b'm' | b'w' | b'M' | b'W' => 0.84,
        b'A'..=b'Z' => 0.67,
        b'0'..=b'9' => 0.56,
        _ => 0.53,
    };
    w * scale
}

fn estimate_text_width(s: &str, font: PdfFont, font_size: f64) -> f64 {
    let bytes = to_winansi_bytes(s);
    let units: f64 = bytes.iter().map(|&b| char_width_factor(b, font)).sum();
    units * font_size
}

fn wrap_text(text: &str, max_width: f64, font: PdfFont, font_size: f64) -> Vec<String> {
    let mut result = Vec::new();
    for raw_line in text.split('\n') {
        if raw_line.is_empty() {
            result.push(String::new());
            continue;
        }
        if matches!(font, PdfFont::Courier) {
            // Préserver l'indentation des blocs de code tout en coupant les lignes trop longues
            let mut current = String::new();
            for ch in raw_line.chars() {
                let mut candidate = current.clone();
                candidate.push(ch);
                if !current.is_empty() && estimate_text_width(&candidate, font, font_size) > max_width {
                    result.push(current);
                    current = ch.to_string();
                } else {
                    current = candidate;
                }
            }
            result.push(current);
            continue;
        }

        let mut current_line = String::new();
        for word in raw_line.split_whitespace() {
            if current_line.is_empty() {
                if estimate_text_width(word, font, font_size) <= max_width {
                    current_line.push_str(word);
                } else {
                    // Mot plus large que la ligne : coupure caractère par caractère
                    let mut chunk = String::new();
                    for ch in word.chars() {
                        let mut cand = chunk.clone();
                        cand.push(ch);
                        if !chunk.is_empty() && estimate_text_width(&cand, font, font_size) > max_width {
                            result.push(chunk);
                            chunk = ch.to_string();
                        } else {
                            chunk = cand;
                        }
                    }
                    current_line = chunk;
                }
            } else {
                let candidate = format!("{current_line} {word}");
                if estimate_text_width(&candidate, font, font_size) <= max_width {
                    current_line = candidate;
                } else {
                    result.push(current_line);
                    current_line = word.to_string();
                }
            }
        }
        if !current_line.is_empty() {
            result.push(current_line);
        }
    }
    if result.is_empty() {
        result.push(String::new());
    }
    result
}

struct PdfImageResource {
    name: String,
    width_px: u32,
    height_px: u32,
    rgb_bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy)]
struct PdfTextStyle {
    font: PdfFont,
    font_size: f64,
    line_height: f64,
    indent: f64,
    rgb: (f64, f64, f64),
    bg_rgb: Option<(f64, f64, f64)>,
    left_bar_rgb: Option<(f64, f64, f64)>,
}

impl Default for PdfTextStyle {
    fn default() -> Self {
        Self {
            font: PdfFont::Helvetica,
            font_size: 11.0,
            line_height: 16.5,
            indent: 0.0,
            rgb: (0.216, 0.208, 0.184),
            bg_rgb: None,
            left_bar_rgb: None,
        }
    }
}

struct PdfBuilder {
    page_w: f64,
    page_h: f64,
    margin_x: f64,
    margin_top: f64,
    margin_bottom: f64,
    cursor_y: f64,
    pages: Vec<String>,
    current_stream: String,
    images: Vec<PdfImageResource>,
    image_map: HashMap<String, usize>,
}

impl PdfBuilder {
    fn new() -> Self {
        let page_h = 842.0;
        let margin_top = 45.0;
        Self {
            page_w: 595.0,
            page_h,
            margin_x: 45.0,
            margin_top,
            margin_bottom: 45.0,
            cursor_y: page_h - margin_top,
            pages: Vec::new(),
            current_stream: String::new(),
            images: Vec::new(),
            image_map: HashMap::new(),
        }
    }

    fn usable_w(&self) -> f64 {
        self.page_w - 2.0 * self.margin_x
    }

    fn new_page(&mut self) {
        let finished = std::mem::take(&mut self.current_stream);
        self.pages.push(finished);
        self.cursor_y = self.page_h - self.margin_top;
    }

    fn ensure_space(&mut self, needed: f64) {
        if self.cursor_y - needed < self.margin_bottom {
            self.new_page();
        }
    }

    fn space(&mut self, pts: f64) {
        if self.cursor_y - pts < self.margin_bottom {
            self.new_page();
        } else {
            self.cursor_y -= pts;
        }
    }

    fn draw_text_block(&mut self, text: &str, style: PdfTextStyle) {
        let max_w = (self.usable_w() - style.indent).max(60.0);
        let lines = wrap_text(text, max_w, style.font, style.font_size);
        let x = self.margin_x + style.indent;

        for line in lines {
            self.ensure_space(style.line_height);
            let top_y = self.cursor_y;
            let baseline_y = top_y - style.font_size * 0.85;

            if let Some((br, bg, bb)) = style.bg_rgb {
                self.current_stream.push_str(&format!(
                    "{br:.3} {bg:.3} {bb:.3} rg {x:.2} {:.2} {max_w:.2} {:.2} re f\n",
                    top_y - style.line_height,
                    style.line_height
                ));
            }
            if let Some((lr, lg, lb)) = style.left_bar_rgb {
                self.current_stream.push_str(&format!(
                    "{lr:.3} {lg:.3} {lb:.3} rg {:.2} {:.2} 2.0 {:.2} re f\n",
                    x - 8.0,
                    top_y - style.line_height,
                    style.line_height
                ));
            }

            let lit = format_pdf_literal(&line);
            let (r, g, b) = style.rgb;
            self.current_stream.push_str(&format!(
                "BT /{font_res} {fs:.1} Tf {r:.3} {g:.3} {b:.3} rg {x:.2} {baseline_y:.2} Td {lit} Tj ET\n",
                font_res = style.font.resource_name(),
                fs = style.font_size
            ));
            self.cursor_y -= style.line_height;
        }
    }

    fn draw_centered_text(&mut self, text: &str, font: PdfFont, font_size: f64, line_height: f64, rgb: (f64, f64, f64)) {
        let lines = wrap_text(text, self.usable_w(), font, font_size);
        for line in lines {
            self.ensure_space(line_height);
            let w = estimate_text_width(&line, font, font_size);
            let x = self.margin_x + ((self.usable_w() - w) / 2.0).max(0.0);
            let baseline_y = self.cursor_y - font_size * 0.85;
            let lit = format_pdf_literal(&line);
            let (r, g, b) = rgb;
            self.current_stream.push_str(&format!(
                "BT /{font_res} {font_size:.1} Tf {r:.3} {g:.3} {b:.3} rg {x:.2} {baseline_y:.2} Td {lit} Tj ET\n",
                font_res = font.resource_name()
            ));
            self.cursor_y -= line_height;
        }
    }

    fn register_or_get_image(&mut self, key: &str, bytes: &[u8]) -> Option<(String, u32, u32)> {
        if let Some(&idx) = self.image_map.get(key) {
            let res = &self.images[idx];
            return Some((res.name.clone(), res.width_px, res.height_px));
        }
        let dyn_img = image::load_from_memory(bytes).ok()?;
        let rgba = dyn_img.to_rgba8();
        let (w, h) = rgba.dimensions();
        if w == 0 || h == 0 {
            return None;
        }
        // Composer sur fond blanc (DeviceRGB sans alpha)
        let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
        for px in rgba.pixels() {
            let a = px[3] as u32;
            let inv = 255 - a;
            rgb.push(((px[0] as u32 * a + 255 * inv) / 255) as u8);
            rgb.push(((px[1] as u32 * a + 255 * inv) / 255) as u8);
            rgb.push(((px[2] as u32 * a + 255 * inv) / 255) as u8);
        }
        let idx = self.images.len();
        let name = format!("Im{}", idx + 1);
        self.images.push(PdfImageResource {
            name: name.clone(),
            width_px: w,
            height_px: h,
            rgb_bytes: rgb,
        });
        self.image_map.insert(key.to_string(), idx);
        Some((name, w, h))
    }

    fn draw_image(&mut self, key: &str, bytes: &[u8], caption: &str) {
        let Some((name, w_px, h_px)) = self.register_or_get_image(key, bytes) else {
            return;
        };
        let max_w = self.usable_w().min(450.0);
        let max_h = (self.page_h - self.margin_top - self.margin_bottom - 30.0).max(80.0);
        let mut draw_w = max_w;
        let mut draw_h = draw_w * (h_px as f64) / (w_px as f64);
        if draw_h > max_h {
            draw_h = max_h;
            draw_w = draw_h * (w_px as f64) / (h_px as f64);
        }

        self.ensure_space(draw_h + 18.0);
        let x = self.margin_x;
        let y = self.cursor_y - draw_h;
        self.current_stream.push_str(&format!(
            "q {draw_w:.2} 0 0 {draw_h:.2} {x:.2} {y:.2} cm /{name} Do Q\n"
        ));
        self.cursor_y -= draw_h + 6.0;

        self.draw_centered_text(caption, PdfFont::Helvetica, 9.0, 12.0, (0.47, 0.467, 0.455));
        self.space(6.0);
    }

    fn draw_highlighted_code(&mut self, code: &str, lang: &str) {
        let lines = highlight_code_lines(code, lang, false);
        let x = self.margin_x + 6.0;
        let max_w = self.usable_w() - 6.0;
        let font_size = 9.0;
        let line_height = 13.5;

        for spans in lines {
            self.ensure_space(line_height);
            let top_y = self.cursor_y;
            let baseline_y = top_y - font_size * 0.85;
            self.current_stream.push_str(&format!(
                "0.969 0.965 0.953 rg {x:.2} {:.2} {max_w:.2} {line_height:.2} re f\n",
                top_y - line_height
            ));
            let mut cur_x = x + 4.0;
            for sp in spans {
                let lit = format_pdf_literal(&sp.text);
                let r = (sp.r as f64) / 255.0;
                let g = (sp.g as f64) / 255.0;
                let b = (sp.b as f64) / 255.0;
                self.current_stream.push_str(&format!(
                    "BT /F4 {font_size:.1} Tf {r:.3} {g:.3} {b:.3} rg {cur_x:.2} {baseline_y:.2} Td {lit} Tj ET\n"
                ));
                cur_x += estimate_text_width(&sp.text, PdfFont::Courier, font_size);
                if cur_x > self.margin_x + self.usable_w() - 10.0 {
                    break;
                }
            }
            self.cursor_y -= line_height;
        }
    }

    fn build(mut self) -> Vec<u8> {
        if !self.current_stream.is_empty() || self.pages.is_empty() {
            let last = std::mem::take(&mut self.current_stream);
            self.pages.push(last);
        }

        // Disposition des objets :
        // 1: Catalog
        // 2: Pages
        // 3: F1 Helvetica
        // 4: F2 Helvetica-Bold
        // 5: F3 Helvetica-Oblique
        // 6: F4 Courier
        // 7..7+I: Image XObjects
        // Ensuite paires (Page, ContentStream)
        let first_img_obj = 7usize;
        let first_page_obj = first_img_obj + self.images.len();

        let mut xobject_dict = String::new();
        for (idx, img) in self.images.iter().enumerate() {
            xobject_dict.push_str(&format!("/{} {} 0 R ", img.name, first_img_obj + idx));
        }

        let page_ids: Vec<usize> = (0..self.pages.len())
            .map(|p| first_page_obj + p * 2)
            .collect();
        let kids_str: String = page_ids
            .iter()
            .map(|id| format!("{id} 0 R"))
            .collect::<Vec<_>>()
            .join(" ");

        let total_objs = first_page_obj + self.pages.len() * 2 - 1;
        let mut pdf: Vec<u8> = Vec::new();
        let mut offsets: Vec<usize> = Vec::with_capacity(total_objs + 1);
        offsets.push(0); // objet 0 libre

        pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

        let mut write_obj = |id: usize, body: &[u8]| {
            debug_assert_eq!(offsets.len(), id);
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
            pdf.extend_from_slice(body);
            pdf.extend_from_slice(b"\nendobj\n");
        };

        write_obj(1, b"<< /Type /Catalog /Pages 2 0 R >>");
        write_obj(
            2,
            format!("<< /Type /Pages /Kids [ {kids_str} ] /Count {} >>", self.pages.len()).as_bytes(),
        );
        write_obj(3, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>");
        write_obj(4, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>");
        write_obj(5, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Oblique /Encoding /WinAnsiEncoding >>");
        write_obj(6, b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>");

        for (idx, img) in self.images.iter().enumerate() {
            let mut obj_bytes = format!(
                "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {} >>\nstream\n",
                img.width_px,
                img.height_px,
                img.rgb_bytes.len()
            )
            .into_bytes();
            obj_bytes.extend_from_slice(&img.rgb_bytes);
            obj_bytes.extend_from_slice(b"\nendstream");
            write_obj(first_img_obj + idx, &obj_bytes);
        }

        for (p_idx, stream) in self.pages.iter().enumerate() {
            let page_id = first_page_obj + p_idx * 2;
            let content_id = page_id + 1;

            let xobj_entry = if xobject_dict.is_empty() {
                String::new()
            } else {
                format!(" /XObject << {xobject_dict}>>")
            };

            let page_dict = format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.0} {:.0}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R >>{xobj_entry} >> /Contents {content_id} 0 R >>",
                self.page_w, self.page_h
            );
            write_obj(page_id, page_dict.as_bytes());

            let stream_bytes = stream.as_bytes();
            let mut content_obj = format!("<< /Length {} >>\nstream\n", stream_bytes.len()).into_bytes();
            content_obj.extend_from_slice(stream_bytes);
            content_obj.extend_from_slice(b"\nendstream");
            write_obj(content_id, &content_obj);
        }

        let xref_offset = pdf.len();
        pdf.extend_from_slice(format!("xref\n0 {}\n", total_objs + 1).as_bytes());
        pdf.extend_from_slice(b"0000000000 65535 f \n");
        for off in &offsets[1..] {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
                total_objs + 1
            )
            .as_bytes(),
        );

        pdf
    }
}

/// Exporte une note en document PDF 1.4 pur Rust (WinAnsi / Latin-1).
pub fn export_pdf(note: &NoteDetail, storage: &Storage) -> Result<Vec<u8>, String> {
    let mut pdf = PdfBuilder::new();
    let text_color = (0.216, 0.208, 0.184);

    // Titre & métadonnées
    pdf.draw_text_block(
        &note.title,
        PdfTextStyle {
            font: PdfFont::HelveticaBold,
            font_size: 20.0,
            line_height: 26.0,
            rgb: (0.176, 0.169, 0.149),
            ..Default::default()
        },
    );

    let mut meta_text = format!("{}  ·  {}", note.subject, note.kind);
    if !note.tags.is_empty() {
        meta_text.push_str(&format!("  ·  {}", note.tags.join(", ")));
    }
    pdf.draw_text_block(
        &meta_text,
        PdfTextStyle {
            font: PdfFont::Helvetica,
            font_size: 10.0,
            line_height: 15.0,
            rgb: (0.471, 0.467, 0.455),
            ..Default::default()
        },
    );
    pdf.space(10.0);

    for block in parse_blocks(&note.content) {
        match block {
            Block::Heading { level, text } => {
                let size = match level {
                    1 => 16.0,
                    2 => 14.0,
                    3 => 12.0,
                    _ => 11.0,
                };
                pdf.space(8.0);
                pdf.draw_text_block(
                    &strip_inline_md(&text),
                    PdfTextStyle {
                        font: PdfFont::HelveticaBold,
                        font_size: size,
                        line_height: size + 7.0,
                        rgb: text_color,
                        ..Default::default()
                    },
                );
            }
            Block::Paragraph { text } => {
                pdf.draw_text_block(&strip_inline_md(&text), PdfTextStyle::default());
                pdf.space(5.0);
            }
            Block::Quote { text } => {
                let clean = strip_inline_md(&text);
                pdf.draw_text_block(
                    &clean,
                    PdfTextStyle {
                        font: PdfFont::HelveticaOblique,
                        font_size: 10.5,
                        line_height: 16.0,
                        indent: 16.0,
                        rgb: (0.373, 0.369, 0.353),
                        bg_rgb: None,
                        left_bar_rgb: Some(text_color),
                    },
                );
                pdf.space(5.0);
            }
            Block::Callout { kind, title, text } => {
                let is_danger = kind.contains("ATTENTION") || kind.contains("WARNING");
                let bar = if is_danger { (0.95, 0.23, 0.19) } else { (0.0, 0.48, 1.0) };
                let bg = if is_danger { (1.0, 0.96, 0.96) } else { (0.95, 0.97, 1.0) };
                pdf.draw_text_block(
                    &format!("[{kind}] {title}"),
                    PdfTextStyle {
                        font: PdfFont::HelveticaBold,
                        font_size: 10.5,
                        line_height: 16.0,
                        indent: 14.0,
                        rgb: bar,
                        bg_rgb: Some(bg),
                        left_bar_rgb: Some(bar),
                    },
                );
                if !text.is_empty() {
                    pdf.draw_text_block(
                        &strip_inline_md(&text),
                        PdfTextStyle {
                            font: PdfFont::Helvetica,
                            font_size: 10.0,
                            line_height: 15.0,
                            indent: 14.0,
                            rgb: text_color,
                            bg_rgb: Some(bg),
                            left_bar_rgb: Some(bar),
                        },
                    );
                }
                pdf.space(6.0);
            }
            Block::CheckItem { checked, text } => {
                let mark = if checked { "[x] " } else { "[ ] " };
                pdf.draw_text_block(
                    &format!("{mark}{}", strip_inline_md(&text)),
                    PdfTextStyle {
                        line_height: 16.0,
                        indent: 14.0,
                        ..Default::default()
                    },
                );
            }
            Block::Code { lang, text } => {
                pdf.draw_highlighted_code(&text, &lang);
                pdf.space(6.0);
            }
            Block::List { ordered, items } => {
                for (idx, item) in items.iter().enumerate() {
                    let prefix = if ordered {
                        format!("{}. ", idx + 1)
                    } else {
                        "• ".to_string()
                    };
                    let line = format!("{prefix}{}", strip_inline_md(item));
                    pdf.draw_text_block(
                        &line,
                        PdfTextStyle {
                            line_height: 16.0,
                            indent: 14.0,
                            ..Default::default()
                        },
                    );
                }
                pdf.space(5.0);
            }
            Block::Table { header, rows } => {
                let head_line = header
                    .iter()
                    .map(|c| strip_inline_md(c))
                    .collect::<Vec<_>>()
                    .join(" | ");
                pdf.draw_text_block(
                    &head_line,
                    PdfTextStyle {
                        font: PdfFont::HelveticaBold,
                        font_size: 10.0,
                        line_height: 15.5,
                        bg_rgb: Some((0.969, 0.969, 0.961)),
                        ..Default::default()
                    },
                );
                for row in rows {
                    let row_line = row
                        .iter()
                        .map(|c| strip_inline_md(c))
                        .collect::<Vec<_>>()
                        .join(" | ");
                    pdf.draw_text_block(
                        &row_line,
                        PdfTextStyle {
                            font_size: 10.0,
                            line_height: 15.0,
                            ..Default::default()
                        },
                    );
                }
                pdf.space(6.0);
            }
            Block::Image { alt, filename } => {
                if let Some(asset_path) = storage.get_asset_path(&filename) {
                    if let Ok(img_bytes) = fs::read(&asset_path) {
                        pdf.space(4.0);
                        pdf.draw_image(&filename, &img_bytes, &alt);
                    }
                }
            }
        }
    }

    Ok(pdf.build())
}

/// Exporte tous les cours d'une matière sous forme d'un polycopié PDF unique (page de garde + sommaire).
pub fn export_subject_polycopie_pdf(
    subject: &str,
    notes: &[NoteDetail],
    storage: &Storage,
) -> Result<Vec<u8>, String> {
    let mut combined = format!(
        "> [!NOTE] Sommaire du polycopié ({} chapitre(s))\n",
        notes.len()
    );
    for (idx, n) in notes.iter().enumerate() {
        combined.push_str(&format!("> {}. {} ({})\n", idx + 1, n.title, n.kind));
    }
    combined.push('\n');
    for (idx, n) in notes.iter().enumerate() {
        combined.push_str(&format!("# {}. {}\n\n{}\n\n", idx + 1, n.title, n.content.trim()));
    }
    let synthetic = NoteDetail {
        id: format!("{subject}/polycopie"),
        title: format!("Polycopié — {subject}"),
        subject: subject.to_string(),
        tags: vec!["polycopié".to_string()],
        kind: crate::models::NoteKind::Cours,
        created_at: String::new(),
        updated_at: String::new(),
        excerpt: String::new(),
        content: combined,
    };
    export_pdf(&synthetic, storage)
}

/// Exporte tous les cours d'une matière sous forme d'un polycopié Word `.docx` unique (sommaire + chapitres).
pub fn export_subject_polycopie_docx(
    subject: &str,
    notes: &[NoteDetail],
    storage: &Storage,
) -> Result<Vec<u8>, String> {
    let mut combined = format!(
        "> [!NOTE] Sommaire du polycopié ({} chapitre(s))\n",
        notes.len()
    );
    for (idx, n) in notes.iter().enumerate() {
        combined.push_str(&format!("> {}. {} ({})\n", idx + 1, n.title, n.kind));
    }
    combined.push('\n');
    for (idx, n) in notes.iter().enumerate() {
        combined.push_str(&format!("# {}. {}\n\n{}\n\n", idx + 1, n.title, n.content.trim()));
    }
    let synthetic = NoteDetail {
        id: format!("{subject}/polycopie"),
        title: format!("Polycopié — {subject}"),
        subject: subject.to_string(),
        tags: vec!["polycopié".to_string()],
        kind: crate::models::NoteKind::Cours,
        created_at: String::new(),
        updated_at: String::new(),
        excerpt: String::new(),
        content: combined,
    };
    export_docx(&synthetic, storage)
}
