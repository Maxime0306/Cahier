from __future__ import annotations

import base64
import html
from io import BytesIO
from pathlib import Path
import re

from docx import Document
from docx.shared import Inches, Pt, RGBColor
from fpdf import FPDF

from backend.models import NoteDetail
from backend.storage import Storage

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
