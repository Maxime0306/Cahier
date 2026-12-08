from __future__ import annotations

import base64
import hashlib
import html
from io import BytesIO
import json
from pathlib import Path
import re
import sqlite3
import tempfile
import time
import uuid
import zipfile
import zlib

from docx import Document
from docx.shared import Inches, Pt, RGBColor
from fpdf import FPDF

from backend.models import NoteDetail, RevisionDeck
from backend.storage import Storage, sanitize_segment

IMG_PATTERN = re.compile(r"!\[([^\]]*)\]\(/api/assets/([a-zA-Z0-9._-]+\.(?:png|jpg|jpeg|webp))(?:\?[^)]*)?\)")


def _parse_blocks(markdown_text: str) -> list[dict]:
    """Parse le Markdown en blocs structurés (titres, code, citations, listes, tableaux, images, paragraphes)."""
    lines = markdown_text.splitlines()
    blocks: list[dict] = []
    i = 0
    n = len(lines)

    while i < n:
        line = lines[i]
        stripped = line.strip()

        if not stripped:
            i += 1
            continue

        # Bloc de code ```
        if stripped.startswith("```"):
            lang = stripped[3:].strip()
            code_lines: list[str] = []
            i += 1
            while i < n and not lines[i].strip().startswith("```"):
                code_lines.append(lines[i])
                i += 1
            i += 1  # skip closing ```
            blocks.append({"type": "code", "lang": lang, "text": "\n".join(code_lines)})
            continue

        # Bloc image seule
        img_m = IMG_PATTERN.fullmatch(stripped)
        if img_m:
            blocks.append({"type": "image", "alt": img_m.group(1) or "Schéma", "filename": img_m.group(2)})
            i += 1
            continue

        # Titres # / ## / ###
        h_m = re.match(r"^(#{1,4})\s+(.*)$", stripped)
        if h_m:
            blocks.append({"type": "heading", "level": len(h_m.group(1)), "text": h_m.group(2).strip()})
            i += 1
            continue

        # Citation >
        if stripped.startswith(">"):
            q_lines = []
            while i < n and lines[i].strip().startswith(">"):
                q_lines.append(lines[i].strip().lstrip(">").strip())
                i += 1
            blocks.append({"type": "quote", "text": "\n".join(q_lines)})
            continue

        # Tableau Markdown | ... |
        if stripped.startswith("|") and i + 1 < n and re.match(r"^\|[\s:\-|]+\|$", lines[i + 1].strip()):
            header = [c.strip() for c in stripped.strip("|").split("|")]
            i += 2
            rows = []
            while i < n and lines[i].strip().startswith("|"):
                rows.append([c.strip() for c in lines[i].strip().strip("|").split("|")])
                i += 1
            blocks.append({"type": "table", "header": header, "rows": rows})
            continue

        # Liste à puces ou numérotée
        if re.match(r"^([-*+]|\d+\.)\s+", stripped):
            items = []
            ordered = bool(re.match(r"^\d+\.\s+", stripped))
            while i < n and re.match(r"^([-*+]|\d+\.)\s+", lines[i].strip()):
                items.append(re.sub(r"^([-*+]|\d+\.)\s+", "", lines[i].strip()))
                i += 1
            blocks.append({"type": "list", "ordered": ordered, "items": items})
            continue

        # Paragraphe standard
        para_lines = [stripped]
        i += 1
        while (
            i < n
            and lines[i].strip()
            and not lines[i].strip().startswith(("```", "#", ">", "|"))
            and not re.match(r"^([-*+]|\d+\.)\s+", lines[i].strip())
            and not IMG_PATTERN.fullmatch(lines[i].strip())
        ):
            para_lines.append(lines[i].strip())
            i += 1
        blocks.append({"type": "paragraph", "text": " ".join(para_lines)})

    return blocks


def _strip_inline_md(text: str) -> str:
    text = re.sub(r"\*\*(.+?)\*\*", r"\1", text)
    text = re.sub(r"\*(.+?)\*", r"\1", text)
    text = re.sub(r"`([^`]+)`", r"\1", text)
    return text


def _add_inline_runs_docx(paragraph, text: str) -> None:
    tokens = re.split(r"(\*\*[^*]+\*\*|`[^`]+`|\*[^*]+\*)", text)
    for tok in tokens:
        if not tok:
            continue
        if tok.startswith("**") and tok.endswith("**"):
            run = paragraph.add_run(tok[2:-2])
            run.bold = True
        elif tok.startswith("`") and tok.endswith("`"):
            run = paragraph.add_run(tok[1:-1])
            run.font.name = "Courier New"
            run.font.size = Pt(9.5)
        elif tok.startswith("*") and tok.endswith("*"):
            run = paragraph.add_run(tok[1:-1])
            run.italic = True
        else:
            paragraph.add_run(tok)


def export_markdown(note: NoteDetail) -> bytes:
    header = f"# {note.title}\n\n> Matière : {note.subject} | Type : {note.kind}"
    if note.tags:
        header += f" | Tags : {', '.join(note.tags)}"
    return f"{header}\n\n{note.content.strip()}\n".encode("utf-8")


def export_txt(note: NoteDetail) -> bytes:
    lines = [
        note.title.upper(),
        f"Matière : {note.subject} | Type : {note.kind}",
        "=" * 50,
        "",
        _strip_inline_md(note.content),
    ]
    return ("\n".join(lines).strip() + "\n").encode("utf-8")


def export_html(note: NoteDetail, storage: Storage) -> bytes:
    blocks = _parse_blocks(note.content)
    body_parts: list[str] = []

    def esc_inline(t: str) -> str:
        s = html.escape(t)
        s = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", s)
        s = re.sub(r"`([^`]+)`", r"<code>\1</code>", s)
        s = re.sub(r"\*(.+?)\*", r"<em>\1</em>", s)
        return s

    for b in blocks:
        t = b["type"]
        if t == "heading":
            lvl = min(4, max(1, b["level"]))
            body_parts.append(f"<h{lvl}>{esc_inline(b['text'])}</h{lvl}>")
        elif t == "paragraph":
            body_parts.append(f"<p>{esc_inline(b['text'])}</p>")
        elif t == "quote":
            body_parts.append(f"<blockquote>{esc_inline(b['text']).replace(chr(10), '<br>')}</blockquote>")
        elif t == "code":
            body_parts.append(f"<pre><code>{html.escape(b['text'])}</code></pre>")
        elif t == "list":
            tag = "ol" if b["ordered"] else "ul"
            lis = "".join(f"<li>{esc_inline(item)}</li>" for item in b["items"])
            body_parts.append(f"<{tag}>{lis}</{tag}>")
        elif t == "table":
            ths = "".join(f"<th>{esc_inline(c)}</th>" for c in b["header"])
            trs = ""
            for row in b["rows"]:
                tds = "".join(f"<td>{esc_inline(c)}</td>" for c in row)
                trs += f"<tr>{tds}</tr>"
            body_parts.append(f"<table><thead><tr>{ths}</tr></thead><tbody>{trs}</tbody></table>")
        elif t == "image":
            asset = storage.get_asset_path(b["filename"])
            if asset:
                b64 = base64.b64encode(asset.read_bytes()).decode("ascii")
                alt = html.escape(b["alt"])
                body_parts.append(
                    f'<figure><img src="data:image/png;base64,{b64}" alt="{alt}" />'
                    f"<figcaption>{alt}</figcaption></figure>"
                )

    tags_html = f" · {', '.join(html.escape(t) for t in note.tags)}" if note.tags else ""
    doc = f"""<!DOCTYPE html>
<html lang="fr">
<head>
  <meta charset="UTF-8" />
  <title>{html.escape(note.title)}</title>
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
    table {{ border-collapse: collapse; width: 100%; margin: 14px 0; }}
    th, td {{ border: 1px solid #e9e9e7; padding: 7px 10px; text-align: left; }}
    th {{ background: #f7f7f5; }}
    figure {{ margin: 16px 0; text-align: center; }}
    figure img {{ max-width: 100%; border: 1px solid #e9e9e7; border-radius: 6px; }}
    figcaption {{ font-size: 12px; color: #787774; margin-top: 4px; }}
  </style>
</head>
<body>
  <h1>{html.escape(note.title)}</h1>
  <div class="meta">{html.escape(note.subject)} · {html.escape(note.kind)}{tags_html}</div>
  {''.join(body_parts)}
</body>
</html>"""
    return doc.encode("utf-8")


def export_docx(note: NoteDetail, storage: Storage) -> bytes:
    doc = Document()
    doc.add_heading(note.title, level=0)

    meta_text = f"Matière : {note.subject}  |  Type : {note.kind}"
    if note.tags:
        meta_text += f"  |  Tags : {', '.join(note.tags)}"
    meta_p = doc.add_paragraph(meta_text)
    if meta_p.runs:
        meta_p.runs[0].font.color.rgb = RGBColor(120, 119, 116)
        meta_p.runs[0].font.size = Pt(10)

    for b in _parse_blocks(note.content):
        t = b["type"]
        if t == "heading":
            doc.add_heading(_strip_inline_md(b["text"]), level=min(4, max(1, b["level"])))
        elif t == "paragraph":
            p = doc.add_paragraph()
            _add_inline_runs_docx(p, b["text"])
        elif t == "quote":
            p = doc.add_paragraph(style="Quote")
            _add_inline_runs_docx(p, b["text"])
        elif t == "code":
            p = doc.add_paragraph()
            run = p.add_run(b["text"])
            run.font.name = "Courier New"
            run.font.size = Pt(9.5)
        elif t == "list":
            style = "List Number" if b["ordered"] else "List Bullet"
            for item in b["items"]:
                p = doc.add_paragraph(style=style)
                _add_inline_runs_docx(p, item)
        elif t == "table":
            cols = max(1, len(b["header"]))
            table = doc.add_table(rows=1 + len(b["rows"]), cols=cols)
            table.style = "Table Grid"
            for c_idx, cell_text in enumerate(b["header"][:cols]):
                cell = table.rows[0].cells[c_idx]
                cell.text = _strip_inline_md(cell_text)
                if cell.paragraphs and cell.paragraphs[0].runs:
                    cell.paragraphs[0].runs[0].bold = True
            for r_idx, row in enumerate(b["rows"], start=1):
                for c_idx, cell_text in enumerate(row[:cols]):
                    table.rows[r_idx].cells[c_idx].text = _strip_inline_md(cell_text)
        elif t == "image":
            asset = storage.get_asset_path(b["filename"])
            if asset:
                doc.add_picture(str(asset), width=Inches(5.8))
                cap = doc.add_paragraph(b["alt"])
                if cap.runs:
                    cap.runs[0].italic = True
                    cap.runs[0].font.size = Pt(9)
                    cap.runs[0].font.color.rgb = RGBColor(120, 119, 116)

    buf = BytesIO()
    doc.save(buf)
    return buf.getvalue()


def _find_font(candidates: list[str]) -> str | None:
    for path in candidates:
        if Path(path).exists():
            return path
    return None


def export_pdf(note: NoteDetail, storage: Storage) -> bytes:
    pdf = FPDF()
    pdf.set_auto_page_break(auto=True, margin=16)
    pdf.add_page()

    reg_font = _find_font([
        "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ])
    bold_font = _find_font([
        "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    ])
    mono_font = _find_font([
        "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ])

    if reg_font:
        pdf.add_font("Sans", "", reg_font)
        pdf.add_font("Sans", "B", bold_font or reg_font)
        base_family = "Sans"
    else:
        base_family = "Helvetica"

    if mono_font:
        pdf.add_font("Mono", "", mono_font)
        mono_family = "Mono"
    else:
        mono_family = "Courier"

    def safe_text(s: str) -> str:
        if base_family == "Helvetica":
            return s.encode("latin-1", "replace").decode("latin-1")
        return s

    # Titre & métadonnées
    pdf.set_x(pdf.l_margin)
    pdf.set_font(base_family, "B", 20)
    pdf.set_text_color(45, 43, 38)
    pdf.multi_cell(pdf.epw, 10, safe_text(note.title))

    meta_text = f"{note.subject}  ·  {note.kind}"
    if note.tags:
        meta_text += f"  ·  {', '.join(note.tags)}"
    pdf.set_x(pdf.l_margin)
    pdf.set_font(base_family, "", 10)
    pdf.set_text_color(120, 119, 116)
    pdf.multi_cell(pdf.epw, 6, safe_text(meta_text))
    pdf.ln(4)

    pdf.set_text_color(55, 53, 47)

    for b in _parse_blocks(note.content):
        t = b["type"]
        pdf.set_x(pdf.l_margin)
        if t == "heading":
            size = {1: 16, 2: 14, 3: 12, 4: 11}.get(b["level"], 12)
            pdf.ln(3)
            pdf.set_x(pdf.l_margin)
            pdf.set_font(base_family, "B", size)
            pdf.multi_cell(pdf.epw, 8, safe_text(_strip_inline_md(b["text"])))
            pdf.set_font(base_family, "", 11)
        elif t == "paragraph":
            pdf.set_font(base_family, "", 11)
            pdf.multi_cell(pdf.epw, 6.2, safe_text(_strip_inline_md(b["text"])))
            pdf.ln(2)
        elif t == "quote":
            pdf.set_font(base_family, "", 10.5)
            pdf.set_text_color(95, 94, 90)
            pdf.set_x(pdf.l_margin + 6)
            pdf.multi_cell(pdf.epw - 6, 6, safe_text("│ " + _strip_inline_md(b["text"]).replace("\n", "\n│ ")))
            pdf.set_text_color(55, 53, 47)
            pdf.ln(2)
        elif t == "code":
            pdf.set_fill_color(247, 246, 243)
            pdf.set_font(mono_family, "", 9)
            pdf.multi_cell(pdf.epw, 5, safe_text(b["text"]), fill=True)
            pdf.set_font(base_family, "", 11)
            pdf.ln(2)
        elif t == "list":
            pdf.set_font(base_family, "", 11)
            for idx, item in enumerate(b["items"], start=1):
                prefix = f"{idx}. " if b["ordered"] else "• "
                pdf.set_x(pdf.l_margin + 5)
                pdf.multi_cell(pdf.epw - 5, 6, safe_text(prefix + _strip_inline_md(item)))
            pdf.ln(2)
        elif t == "table":
            pdf.set_font(base_family, "B", 10)
            pdf.multi_cell(pdf.epw, 6, safe_text(" | ".join(_strip_inline_md(c) for c in b["header"])))
            pdf.set_font(base_family, "", 10)
            for row in b["rows"]:
                pdf.set_x(pdf.l_margin)
                pdf.multi_cell(pdf.epw, 5.5, safe_text(" | ".join(_strip_inline_md(c) for c in row)))
            pdf.ln(2)
        elif t == "image":
            asset = storage.get_asset_path(b["filename"])
            if asset:
                pdf.ln(2)
                img_w = min(160, pdf.epw)
                pdf.image(str(asset), x=pdf.l_margin, w=img_w)
                pdf.ln(2)
                pdf.set_x(pdf.l_margin)
                pdf.set_font(base_family, "", 9)
                pdf.set_text_color(120, 119, 116)
                pdf.multi_cell(pdf.epw, 5, safe_text(b["alt"]), align="C")
                pdf.set_text_color(55, 53, 47)
                pdf.ln(2)

    return bytes(pdf.output())


def _render_note_into_pdf(pdf: FPDF, note: NoteDetail, storage: Storage, base_family: str, mono_family: str) -> None:
    def safe_text(s: str) -> str:
        if base_family == "Helvetica":
            return s.encode("latin-1", "replace").decode("latin-1")
        return s

    pdf.set_x(pdf.l_margin)
    pdf.set_font(base_family, "B", 18)
    pdf.set_text_color(29, 29, 31)
    pdf.multi_cell(pdf.epw, 9, safe_text(note.title))

    meta_text = f"{note.subject}  ·  {note.kind}"
    if note.tags:
        meta_text += f"  ·  {', '.join(note.tags)}"
    pdf.set_x(pdf.l_margin)
    pdf.set_font(base_family, "", 9.5)
    pdf.set_text_color(110, 110, 115)
    pdf.multi_cell(pdf.epw, 5.5, safe_text(meta_text))
    pdf.ln(3)
    pdf.set_text_color(29, 29, 31)

    for b in _parse_blocks(note.content):
        t = b["type"]
        pdf.set_x(pdf.l_margin)
        if t == "heading":
            size = {1: 15, 2: 13.5, 3: 12, 4: 11}.get(b["level"], 12)
            pdf.ln(2.5)
            pdf.set_x(pdf.l_margin)
            pdf.set_font(base_family, "B", size)
            pdf.multi_cell(pdf.epw, 7.5, safe_text(_strip_inline_md(b["text"])))
            pdf.set_font(base_family, "", 10.5)
        elif t == "paragraph":
            pdf.set_font(base_family, "", 10.5)
            pdf.multi_cell(pdf.epw, 5.8, safe_text(_strip_inline_md(b["text"])))
            pdf.ln(2)
        elif t == "quote":
            pdf.set_font(base_family, "", 10)
            pdf.set_text_color(95, 94, 90)
            pdf.set_x(pdf.l_margin + 6)
            pdf.multi_cell(pdf.epw - 6, 5.5, safe_text("│ " + _strip_inline_md(b["text"]).replace("\n", "\n│ ")))
            pdf.set_text_color(29, 29, 31)
            pdf.ln(2)
        elif t == "code":
            pdf.set_fill_color(245, 245, 247)
            pdf.set_font(mono_family, "", 9)
            pdf.multi_cell(pdf.epw, 4.8, safe_text(b["text"]), fill=True)
            pdf.set_font(base_family, "", 10.5)
            pdf.ln(2)
        elif t == "list":
            pdf.set_font(base_family, "", 10.5)
            for idx, item in enumerate(b["items"], start=1):
                prefix = f"{idx}. " if b["ordered"] else "• "
                pdf.set_x(pdf.l_margin + 5)
                pdf.multi_cell(pdf.epw - 5, 5.6, safe_text(prefix + _strip_inline_md(item)))
            pdf.ln(2)
        elif t == "table":
            pdf.set_font(base_family, "B", 9.5)
            pdf.multi_cell(pdf.epw, 5.5, safe_text(" | ".join(_strip_inline_md(c) for c in b["header"])))
            pdf.set_font(base_family, "", 9.5)
            for row in b["rows"]:
                pdf.set_x(pdf.l_margin)
                pdf.multi_cell(pdf.epw, 5.2, safe_text(" | ".join(_strip_inline_md(c) for c in row)))
            pdf.ln(2)
        elif t == "image":
            asset = storage.get_asset_path(b["filename"])
            if asset and asset.suffix.lower() in {".png", ".jpg", ".jpeg", ".webp"}:
                pdf.ln(2)
                img_w = min(155, pdf.epw)
                try:
                    pdf.image(str(asset), x=pdf.l_margin, w=img_w)
                except Exception:
                    pass
                pdf.ln(2)
                pdf.set_x(pdf.l_margin)
                pdf.set_font(base_family, "", 9)
                pdf.set_text_color(110, 110, 115)
                pdf.multi_cell(pdf.epw, 5, safe_text(b["alt"]), align="C")
                pdf.set_text_color(29, 29, 31)
                pdf.ln(2)


def export_subject_polycopie_pdf(subject: str, notes: list[NoteDetail], storage: Storage) -> bytes:
    """Fusionne tous les cours d'une matière en un polycopié PDF avec page de garde et table des matières."""
    pdf = FPDF()
    pdf.set_auto_page_break(auto=True, margin=16)

    reg_font = _find_font([
        "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ])
    bold_font = _find_font([
        "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    ])
    mono_font = _find_font([
        "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ])

    if reg_font:
        pdf.add_font("Sans", "", reg_font)
        pdf.add_font("Sans", "B", bold_font or reg_font)
        base_family = "Sans"
    else:
        base_family = "Helvetica"
    if mono_font:
        pdf.add_font("Mono", "", mono_font)
        mono_family = "Mono"
    else:
        mono_family = "Courier"

    def safe_text(s: str) -> str:
        return s.encode("latin-1", "replace").decode("latin-1") if base_family == "Helvetica" else s

    # Page de garde & Sommaire
    pdf.add_page()
    pdf.ln(28)
    pdf.set_font(base_family, "B", 26)
    pdf.set_text_color(0, 122, 255)
    pdf.multi_cell(pdf.epw, 12, safe_text(f"Polycopié — {subject}"), align="C")
    pdf.ln(4)
    pdf.set_font(base_family, "", 12)
    pdf.set_text_color(110, 110, 115)
    pdf.multi_cell(pdf.epw, 7, safe_text(f"{len(notes)} chapitre(s) · Généré par Cahier"), align="C")
    pdf.ln(14)

    pdf.set_font(base_family, "B", 13)
    pdf.set_text_color(29, 29, 31)
    pdf.multi_cell(pdf.epw, 8, safe_text("Table des matières"))
    pdf.ln(2)
    pdf.set_font(base_family, "", 11)
    for idx, n in enumerate(notes, start=1):
        pdf.set_x(pdf.l_margin + 4)
        pdf.multi_cell(pdf.epw - 4, 6.5, safe_text(f"{idx}. {n.title}  ({n.kind})"))

    for n in notes:
        pdf.add_page()
        _render_note_into_pdf(pdf, n, storage, base_family, mono_family)

    return bytes(pdf.output())


def export_subject_polycopie_docx(subject: str, notes: list[NoteDetail], storage: Storage) -> bytes:
    """Fusionne tous les cours d'une matière en un polycopié Word (.docx)."""
    doc = Document()
    doc.add_heading(f"Polycopié — {subject}", level=0)
    sub_p = doc.add_paragraph(f"{len(notes)} chapitre(s) · Généré par Cahier")
    if sub_p.runs:
        sub_p.runs[0].font.color.rgb = RGBColor(110, 110, 115)

    doc.add_heading("Table des matières", level=1)
    for idx, n in enumerate(notes, start=1):
        doc.add_paragraph(f"{idx}. {n.title} ({n.kind})")

    for n in notes:
        doc.add_page_break()
        doc.add_heading(n.title, level=1)
        meta_p = doc.add_paragraph(f"Matière : {n.subject} | Type : {n.kind}")
        if meta_p.runs:
            meta_p.runs[0].font.color.rgb = RGBColor(120, 119, 116)
            meta_p.runs[0].font.size = Pt(9.5)
        for b in _parse_blocks(n.content):
            t = b["type"]
            if t == "heading":
                doc.add_heading(_strip_inline_md(b["text"]), level=min(4, max(2, b["level"] + 1)))
            elif t == "paragraph":
                p = doc.add_paragraph()
                _add_inline_runs_docx(p, b["text"])
            elif t == "quote":
                p = doc.add_paragraph(style="Quote")
                _add_inline_runs_docx(p, b["text"])
            elif t == "code":
                p = doc.add_paragraph()
                run = p.add_run(b["text"])
                run.font.name = "Courier New"
                run.font.size = Pt(9.5)
            elif t == "list":
                style = "List Number" if b["ordered"] else "List Bullet"
                for item in b["items"]:
                    p = doc.add_paragraph(style=style)
                    _add_inline_runs_docx(p, item)
            elif t == "table":
                cols = max(1, len(b["header"]))
                table = doc.add_table(rows=1 + len(b["rows"]), cols=cols)
                table.style = "Table Grid"
                for c_idx, cell_text in enumerate(b["header"][:cols]):
                    cell = table.rows[0].cells[c_idx]
                    cell.text = _strip_inline_md(cell_text)
                    if cell.paragraphs and cell.paragraphs[0].runs:
                        cell.paragraphs[0].runs[0].bold = True
                for r_idx, row in enumerate(b["rows"], start=1):
                    for c_idx, cell_text in enumerate(row[:cols]):
                        table.rows[r_idx].cells[c_idx].text = _strip_inline_md(cell_text)
            elif t == "image":
                asset = storage.get_asset_path(b["filename"])
                if asset and asset.suffix.lower() in {".png", ".jpg", ".jpeg", ".webp"}:
                    try:
                        doc.add_picture(str(asset), width=Inches(5.6))
                    except Exception:
                        pass

    buf = BytesIO()
    doc.save(buf)
    return buf.getvalue()


def _card_front_back(deck: RevisionDeck, item: dict) -> tuple[str, str]:
    if deck.deck_type == "flashcards":
        return str(item.get("front", "")).strip(), str(item.get("back", "")).strip()
    q = str(item.get("question", "")).strip()
    choices = item.get("choices") or []
    ans_idx = int(item.get("answer_index", 0) or 0)
    expl = str(item.get("explanation", "")).strip()
    front = q
    if isinstance(choices, list) and choices:
        front += "<br><br>" + "".join(
            f"{chr(65 + min(i, 25))}) {c}<br>" for i, c in enumerate(choices)
        )
    correct_txt = choices[ans_idx] if isinstance(choices, list) and 0 <= ans_idx < len(choices) else ""
    back = f"{correct_txt}\n\n{expl}" if expl else str(correct_txt)
    return front, back


def export_deck_anki_csv(deck: RevisionDeck) -> bytes:
    """Exporte un deck au format TSV importable dans Anki (`Recto\\tVerso\\tTags`)."""
    tag = deck.subject.strip().replace(" ", "_").replace(";", "").replace(",", "")
    lines: list[str] = []
    for item in deck.items:
        front, back = _card_front_back(deck, item)
        if not front and not back:
            continue
        f_clean = front.replace("\t", " ").replace("\r", " ").replace("\n", "<br>")
        b_clean = back.replace("\t", " ").replace("\r", " ").replace("\n", "<br>")
        lines.append(f"{f_clean}\t{b_clean}\t{tag}")
    return ("\n".join(lines) + ("\n" if lines else "")).encode("utf-8")


def export_deck_anki_apkg(deck: RevisionDeck) -> bytes:
    """Exporte un deck au format natif Anki `.apkg` (collection.anki2 + media)."""
    now_secs = int(time.time())
    now_ms = int(time.time() * 1000)
    model_id = 1_700_000_000_001
    deck_id = 1_700_000_000_101

    models_json = json.dumps({
        str(model_id): {
            "id": model_id,
            "name": "Cahier Basic",
            "type": 0,
            "mod": now_secs,
            "usn": -1,
            "sortf": 0,
            "did": deck_id,
            "tmpls": [{
                "name": "Carte 1",
                "ord": 0,
                "qfmt": "{{Recto}}",
                "afmt": "{{FrontSide}}<hr id=answer>{{Verso}}",
                "bqfmt": "",
                "bafmt": "",
                "did": None,
            }],
            "flds": [
                {"name": "Recto", "ord": 0, "sticky": False, "rtl": False, "font": "Arial", "size": 20},
                {"name": "Verso", "ord": 1, "sticky": False, "rtl": False, "font": "Arial", "size": 20},
            ],
            "css": ".card { font-family: -apple-system, sans-serif; font-size: 18px; text-align: center; }",
            "latexPre": "",
            "latexPost": "",
        }
    })
    decks_json = json.dumps({
        "1": {
            "id": 1, "name": "Default", "mod": now_secs, "usn": -1,
            "lrnToday": [0, 0], "revToday": [0, 0], "newToday": [0, 0], "timeToday": [0, 0],
            "collapsed": False, "desc": "",
        },
        str(deck_id): {
            "id": deck_id, "name": f"Cahier::{deck.subject}::{deck.title}", "mod": now_secs, "usn": -1,
            "lrnToday": [0, 0], "revToday": [0, 0], "newToday": [0, 0], "timeToday": [0, 0],
            "collapsed": False, "desc": "Exporté depuis Cahier",
        },
    })
    conf_json = json.dumps({
        "activeDecks": [1], "curDeck": deck_id, "newSpread": 0, "collapseTime": 1200,
        "timeLim": 0, "estTimes": True, "dueCounts": True, "curModel": str(model_id),
        "nextPos": 1, "sortType": "noteFld", "sortBackwards": False,
    })
    dconf_json = json.dumps({
        "1": {
            "id": 1, "name": "Default", "replayq": True,
            "lapse": {"leechFails": 8, "delays": [10], "minInt": 1, "leechAction": 0, "mult": 0},
            "rev": {"perDay": 200, "fuzz": 0.05, "ivlFct": 1, "maxIvl": 36500, "ease4": 1.3, "bury": True, "minSpace": 1},
            "timer": 0, "maxTaken": 60, "usn": 0,
            "new": {"perDay": 20, "delays": [1, 10], "separate": True, "ints": [1, 4, 7], "initialFactor": 2500, "bury": True, "order": 1},
            "mod": 0, "autoplay": True,
        }
    })

    with tempfile.NamedTemporaryFile(suffix=".anki2") as tmp:
        conn = sqlite3.connect(tmp.name)
        conn.executescript(
            """
            CREATE TABLE col (id integer PRIMARY KEY, crt integer NOT NULL, mod integer NOT NULL, scm integer NOT NULL, ver integer NOT NULL, dty integer NOT NULL, usn integer NOT NULL, ls integer NOT NULL, conf text NOT NULL, models text NOT NULL, decks text NOT NULL, dconf text NOT NULL, tags text NOT NULL);
            CREATE TABLE notes (id integer PRIMARY KEY, guid text NOT NULL, mid integer NOT NULL, mod integer NOT NULL, usn integer NOT NULL, tags text NOT NULL, flds text NOT NULL, sfld integer NOT NULL, csum integer NOT NULL, flags integer NOT NULL, data text NOT NULL);
            CREATE TABLE cards (id integer PRIMARY KEY, nid integer NOT NULL, did integer NOT NULL, ord integer NOT NULL, mod integer NOT NULL, usn integer NOT NULL, type integer NOT NULL, queue integer NOT NULL, due integer NOT NULL, ivl integer NOT NULL, factor integer NOT NULL, reps integer NOT NULL, lapses integer NOT NULL, left integer NOT NULL, odue integer NOT NULL, odid integer NOT NULL, flags integer NOT NULL, data text NOT NULL);
            CREATE TABLE revlog (id integer PRIMARY KEY, cid integer NOT NULL, usn integer NOT NULL, ease integer NOT NULL, ivl integer NOT NULL, lastIvl integer NOT NULL, factor integer NOT NULL, time integer NOT NULL, type integer NOT NULL);
            CREATE TABLE graves (usn integer NOT NULL, oid integer NOT NULL, type integer NOT NULL);
            """
        )
        conn.execute(
            "INSERT INTO col (id, crt, mod, scm, ver, dty, usn, ls, conf, models, decks, dconf, tags) VALUES (1, ?, ?, ?, 11, 0, 0, 0, ?, ?, ?, ?, '{}')",
            (now_secs, now_ms, now_ms, conf_json, models_json, decks_json, dconf_json),
        )
        tag_str = f" {deck.subject.replace(' ', '_')} "
        for idx, item in enumerate(deck.items):
            front, back = _card_front_back(deck, item)
            if not front and not back:
                continue
            nid = now_ms + idx * 10 + 1
            cid = now_ms + idx * 10 + 2
            guid = uuid.uuid4().hex[:10]
            flds = f"{front.replace(chr(10), '<br>')}\x1f{back.replace(chr(10), '<br>')}"
            csum = int(hashlib.sha1(front.encode("utf-8")).hexdigest()[:8], 16)
            conn.execute(
                "INSERT INTO notes (id, guid, mid, mod, usn, tags, flds, sfld, csum, flags, data) VALUES (?, ?, ?, ?, -1, ?, ?, ?, ?, 0, '')",
                (nid, guid, model_id, now_secs, tag_str, flds, front[:64], csum),
            )
            conn.execute(
                "INSERT INTO cards (id, nid, did, ord, mod, usn, type, queue, due, ivl, factor, reps, lapses, left, odue, odid, flags, data) VALUES (?, ?, ?, 0, ?, -1, 0, 0, ?, 0, 2500, 0, 0, 0, 0, 0, 0, '')",
                (cid, nid, deck_id, now_secs, idx + 1),
            )
        conn.commit()
        conn.close()
        anki2_bytes = Path(tmp.name).read_bytes()

    out = BytesIO()
    with zipfile.ZipFile(out, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("collection.anki2", anki2_bytes)
        zf.writestr("media", "{}")
    return out.getvalue()


def export_full_backup_zip(storage: Storage) -> bytes:
    """Exporte tout le dossier `data/` (notes, assets, trash, settings.json, index.db + decks.json) en .zip."""
    out = BytesIO()
    with zipfile.ZipFile(out, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        for folder_name in ("notes", "assets", "trash"):
            root = storage.data_dir / folder_name
            if not root.exists():
                continue
            for p in sorted(root.rglob("*")):
                if p.is_file() and ".git" not in p.parts:
                    rel = f"{folder_name}/{p.relative_to(root).as_posix()}"
                    zf.write(p, arcname=rel)
        for single in ("settings.json", "index.db"):
            p = storage.data_dir / single
            if p.is_file():
                zf.write(p, arcname=single)
        decks = [d.model_dump() for d in storage.list_decks()]
        zf.writestr("decks.json", json.dumps(decks, ensure_ascii=False, indent=2))
    return out.getvalue()


def import_backup_zip(zip_bytes: bytes, storage: Storage) -> int:
    """Restaure en sécurité notes, assets, réglages et decks depuis une archive .zip Cahier."""
    count = 0
    with zipfile.ZipFile(BytesIO(zip_bytes), "r") as zf:
        for info in zf.infolist():
            if info.is_dir():
                continue
            parts = [p for p in Path(info.filename).parts if p not in ("", ".")]
            if not parts or any(p == ".." for p in parts):
                continue
            top = parts[0]
            raw = zf.read(info.filename)
            if top == "notes" and len(parts) >= 3 and parts[-1].endswith(".md"):
                subj = sanitize_segment(parts[1], fallback="Général")
                stem = sanitize_segment(Path(parts[-1]).stem, fallback="note")
                dest_dir = storage.notes_dir / subj
                dest_dir.mkdir(parents=True, exist_ok=True)
                (dest_dir / f"{stem}.md").write_bytes(raw)
                count += 1
            elif top == "assets" and len(parts) == 2:
                fname = parts[1]
                if re.fullmatch(r"[a-zA-Z0-9._-]+\.(png|jpg|jpeg|webp|svg|wav|ogg|mp3|m4a|webm)", fname):
                    (storage.assets_dir / fname).write_bytes(raw)
                    count += 1
            elif info.filename == "settings.json":
                try:
                    loaded = json.loads(raw.decode("utf-8"))
                    if isinstance(loaded, dict):
                        storage.save_settings(loaded)
                except Exception:
                    pass
            elif info.filename == "decks.json":
                try:
                    loaded_decks = json.loads(raw.decode("utf-8"))
                    if isinstance(loaded_decks, list):
                        existing_ids = {d.id for d in storage.list_decks()}
                        for d in loaded_decks:
                            if isinstance(d, dict) and d.get("id") not in existing_ids:
                                storage.save_deck(
                                    title=str(d.get("title") or "Révision"),
                                    subject=str(d.get("subject") or "Général"),
                                    deck_type=d.get("deck_type") if d.get("deck_type") in {"flashcards", "qcm"} else "flashcards",
                                    source_note_ids=list(d.get("source_note_ids") or []),
                                    items=list(d.get("items") or []),
                                )
                except Exception:
                    pass
    storage.reindex_all()
    return count


def import_docx_bytes_to_markdown(raw: bytes) -> str:
    """Convertit localement un fichier DOCX en Markdown propre via python-docx."""
    doc = Document(BytesIO(raw))
    out: list[str] = []
    for p in doc.paragraphs:
        txt = p.text.strip()
        if not txt:
            continue
        style_name = (p.style.name or "").lower() if p.style else ""
        if "heading 1" in style_name or "titre 1" in style_name:
            out.append(f"# {txt}")
        elif "heading 2" in style_name or "titre 2" in style_name:
            out.append(f"## {txt}")
        elif "heading 3" in style_name or "titre 3" in style_name:
            out.append(f"### {txt}")
        elif "list bullet" in style_name or "puce" in style_name:
            out.append(f"- {txt}")
        else:
            out.append(txt)
    for tbl in doc.tables:
        rows = [[c.text.strip().replace("\n", " ") for c in r.cells] for r in tbl.rows]
        if not rows:
            continue
        cols = max(len(r) for r in rows)
        hdr = rows[0] + [""] * (cols - len(rows[0]))
        out.append("| " + " | ".join(hdr) + " |")
        out.append("| " + " | ".join(["---"] * cols) + " |")
        for r in rows[1:]:
            padded = r + [""] * (cols - len(r))
            out.append("| " + " | ".join(padded) + " |")
    return "\n\n".join(out) + "\n" if out else "*Document DOCX vide*\n"


def import_pdf_bytes_to_markdown(raw: bytes) -> str:
    """Extrait localement le texte lisible d'un PDF (flux FlateDecode + opérateurs Tj/TJ)."""
    chunks: list[str] = []
    for m in re.finditer(rb"stream\r?\n(.*?)\r?\nendstream", raw, flags=re.DOTALL):
        stream_data = m.group(1)
        try:
            decoded = zlib.decompress(stream_data)
        except Exception:
            decoded = stream_data
        text = decoded.decode("latin-1", errors="ignore")
        for tj in re.finditer(r"\(([^()\\]*(?:\\.[^()\\]*)*)\)\s*T[jJ]", text):
            val = tj.group(1).replace(r"\(", "(").replace(r"\)", ")").replace(r"\\", "\\")
            if val.strip():
                chunks.append(val.strip())
    if not chunks:
        # Fallback chaines imprimables
        plain = re.findall(r"[A-Za-zÀ-ÖØ-öø-ÿ0-9 ,.;:!?()'\"\-]{8,}", raw.decode("latin-1", errors="ignore"))
        chunks = [c for c in plain if not c.startswith(("PDF-", "obj", "endobj", "Filter", "FlateDecode"))]
    joined = "\n".join(chunks)
    if not joined.strip():
        return "*Aucun texte extractible détecté (PDF scanné ? Utilisez l'onglet Convertir PDF via Gemini).*\n"
    return joined + "\n"
