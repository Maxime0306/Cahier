use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

use regex::Regex;
use zip::ZipArchive;

fn xml_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<[^>]+>").expect("valid xml tag regex"))
}

fn docx_p_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<w:p\b[^>]*>(.*?)</w:p>").expect("valid docx p regex"))
}

fn docx_tbl_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<w:tbl\b[^>]*>(.*?)</w:tbl>").expect("valid docx tbl regex"))
}

fn docx_tr_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<w:tr\b[^>]*>(.*?)</w:tr>").expect("valid docx tr regex"))
}

fn docx_tc_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<w:tc\b[^>]*>(.*?)</w:tc>").expect("valid docx tc regex"))
}

fn docx_style_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"<w:pStyle\s+w:val="([^"]+)""#).expect("valid pstyle regex"))
}

fn unescape_xml(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn extract_plain_xml_text(xml_fragment: &str) -> String {
    let with_breaks = xml_fragment
        .replace("<w:tab/>", "  ")
        .replace("<w:br/>", "\n");
    let stripped = xml_tag_re().replace_all(&with_breaks, "");
    unescape_xml(&stripped).trim().to_string()
}

fn title_from_path(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.replace(['_', '-'], " ").trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Document importé".to_string())
}

/// Convertit un fichier `.docx` local en Markdown structuré `(titre, markdown)`.
pub fn import_docx_to_markdown(path: &Path) -> Result<(String, String), String> {
    let file = fs::File::open(path).map_err(|e| format!("Impossible d'ouvrir le DOCX : {e}"))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| format!("Archive DOCX invalide : {e}"))?;
    let mut doc_entry = archive
        .by_name("word/document.xml")
        .map_err(|_| "word/document.xml introuvable dans le DOCX".to_string())?;
    let mut xml = String::new();
    doc_entry
        .read_to_string(&mut xml)
        .map_err(|e| format!("Erreur lecture word/document.xml : {e}"))?;

    let mut md_blocks = Vec::new();
    let without_tables = docx_tbl_re().replace_all(&xml, |caps: &regex::Captures<'_>| {
        let tbl_xml = caps.get(1).map_or("", |m| m.as_str());
        let mut md_rows: Vec<Vec<String>> = Vec::new();
        for tr_cap in docx_tr_re().captures_iter(tbl_xml) {
            let tr_xml = tr_cap.get(1).map_or("", |m| m.as_str());
            let mut row = Vec::new();
            for tc_cap in docx_tc_re().captures_iter(tr_xml) {
                let tc_xml = tc_cap.get(1).map_or("", |m| m.as_str());
                let txt = extract_plain_xml_text(tc_xml).replace('\n', " ");
                row.push(txt);
            }
            if !row.is_empty() {
                md_rows.push(row);
            }
        }
        if md_rows.is_empty() {
            return String::new();
        }
        let cols = md_rows.iter().map(|r| r.len()).max().unwrap_or(1);
        let mut tbl_md = String::new();
        for (idx, row) in md_rows.iter().enumerate() {
            let mut padded = row.clone();
            padded.resize(cols, String::new());
            tbl_md.push_str("| ");
            tbl_md.push_str(&padded.join(" | "));
            tbl_md.push_str(" |\n");
            if idx == 0 {
                tbl_md.push_str("| ");
                tbl_md.push_str(&vec!["---"; cols].join(" | "));
                tbl_md.push_str(" |\n");
            }
        }
        format!("<w:p><w:t>{}</w:t></w:p>", tbl_md.replace('<', "&lt;").replace('>', "&gt;"))
    });

    for p_cap in docx_p_re().captures_iter(&without_tables) {
        let p_xml = p_cap.get(1).map_or("", |m| m.as_str());
        let text = extract_plain_xml_text(p_xml);
        if text.is_empty() {
            continue;
        }
        let style = docx_style_re()
            .captures(p_xml)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_lowercase())
            .unwrap_or_default();

        if style.contains("heading1") || style == "titre1" || style == "title" {
            md_blocks.push(format!("# {text}"));
        } else if style.contains("heading2") || style == "titre2" {
            md_blocks.push(format!("## {text}"));
        } else if style.contains("heading3") || style == "titre3" {
            md_blocks.push(format!("### {text}"));
        } else if p_xml.contains("<w:numPr>") {
            md_blocks.push(format!("- {text}"));
        } else {
            md_blocks.push(text);
        }
    }

    let title = title_from_path(path);
    let markdown = if md_blocks.is_empty() {
        format!("# {title}\n\n_(Document DOCX sans texte extractible)_\n")
    } else {
        format!("{}\n", md_blocks.join("\n\n"))
    };
    Ok((title, markdown))
}

/// Convertit un fichier `.pdf` local en Markdown via `pdftotext` (`poppler`).
pub fn import_pdf_to_markdown(path: &Path) -> Result<(String, String), String> {
    let out = Command::new("pdftotext")
        .arg("-layout")
        .arg(path)
        .arg("-")
        .output()
        .or_else(|_| Command::new("pdftotext").arg(path).arg("-").output())
        .map_err(|_| "Outil `pdftotext` (poppler) introuvable pour lire le PDF localement.".to_string())?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Échec extraction PDF : {stderr}"));
    }

    let raw = String::from_utf8_lossy(&out.stdout);
    let pages: Vec<&str> = raw.split('\x0C').collect();
    let mut sections = Vec::new();
    let total_pages = pages.iter().filter(|p| !p.trim().is_empty()).count();

    for (idx, page) in pages.iter().enumerate() {
        let trimmed = page.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cleaned_lines: Vec<&str> = trimmed.lines().map(|l| l.trim_end()).collect();
        if total_pages > 1 {
            sections.push(format!("## Page {}\n\n{}", idx + 1, cleaned_lines.join("\n")));
        } else {
            sections.push(cleaned_lines.join("\n"));
        }
    }

    let title = title_from_path(path);
    let md = if sections.is_empty() {
        format!("# {title}\n\n_(PDF scanné sans couche texte — utilisez Convertir PDF / DOCX avec Gemini)_\n")
    } else {
        format!("# {title}\n\n{}\n", sections.join("\n\n"))
    };
    Ok((title, md))
}
