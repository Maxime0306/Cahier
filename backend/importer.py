from __future__ import annotations

import json
import re
from typing import Any

from backend.models import DeckType


def _normalize_flashcard(raw: Any) -> dict | None:
    if not isinstance(raw, dict):
        return None
    front = str(raw.get("front") or raw.get("question") or raw.get("q") or "").strip()
    back = str(raw.get("back") or raw.get("answer") or raw.get("reponse") or raw.get("r") or "").strip()
    if not front or not back:
        return None
    return {"front": front, "back": back}


def _normalize_qcm(raw: Any) -> dict | None:
    if not isinstance(raw, dict):
        return None
    question = str(raw.get("question") or "").strip()
    choices = raw.get("choices") or raw.get("options") or []
    if not question or not isinstance(choices, list) or len(choices) < 2:
        return None
    clean_choices = [str(c).strip() for c in choices if str(c).strip()]
    if len(clean_choices) < 2:
        return None
    try:
        answer_index = int(raw.get("answer_index", 0))
    except (TypeError, ValueError):
        answer_index = 0
    if answer_index < 0 or answer_index >= len(clean_choices):
        answer_index = 0
    explanation = str(raw.get("explanation") or raw.get("explication") or "").strip()
    return {
        "question": question,
        "choices": clean_choices,
        "answer_index": answer_index,
        "explanation": explanation,
    }


def extract_revision_decks(raw_text: str) -> list[tuple[DeckType, str, list[dict]]]:
    """
    Extrait un ou plusieurs decks (flashcards / qcm) depuis une réponse collée de Gemini.
    Supporte les blocs ```json ... ```, le JSON brut, et un fallback Markdown Q:/R:.
    """
    found: list[tuple[DeckType, str, list[dict]]] = []

    # 1. Blocs JSON fenced
    json_blocks = re.findall(r"```(?:json)?\s*([\s\S]*?)```", raw_text, flags=re.IGNORECASE)
    candidates = list(json_blocks)

    # Si aucun bloc fenced, tenter de parser le texte entier comme JSON
    stripped = raw_text.strip()
    if not candidates and (stripped.startswith("{") or stripped.startswith("[")):
        candidates.append(stripped)

    for block in candidates:
        try:
            data = json.loads(block.strip())
        except json.JSONDecodeError:
            continue

        objects = data if isinstance(data, list) else [data]
        for obj in objects:
            if not isinstance(obj, dict):
                continue
            raw_type = str(obj.get("type") or "").lower().strip()
            raw_items = obj.get("items")
            if not isinstance(raw_items, list) or not raw_items:
                continue
            title = str(obj.get("title") or "").strip()

            if raw_type == "flashcards" or (
                not raw_type and isinstance(raw_items[0], dict) and ("front" in raw_items[0] or "back" in raw_items[0])
            ):
                items = [c for item in raw_items if (c := _normalize_flashcard(item))]
                if items:
                    found.append(("flashcards", title, items))
            elif raw_type == "qcm" or (
                not raw_type and isinstance(raw_items[0], dict) and "choices" in raw_items[0]
            ):
                items = [q for item in raw_items if (q := _normalize_qcm(item))]
                if items:
                    found.append(("qcm", title, items))

    if found:
        return found

    # 2. Fallback Markdown simple : paires Q: ... / R: ...
    qr_matches = re.findall(
        r"(?:^|\n)\s*(?:\*\*)?Q(?:uestion)?\s*\d*\s*[:\-]\s*(?:\*\*)?\s*(.+?)\n\s*(?:\*\*)?R(?:éponse|eponse)?\s*\d*\s*[:\-]\s*(?:\*\*)?\s*(.+?)(?=\n\s*(?:\*\*)?Q(?:uestion)?\s*\d*\s*[:\-]|\Z)",
        raw_text,
        flags=re.IGNORECASE | re.DOTALL,
    )
    if qr_matches:
        items = [
            {"front": q.strip(), "back": r.strip()}
            for q, r in qr_matches
            if q.strip() and r.strip()
        ]
        if items:
            found.append(("flashcards", "Flashcards importées", items))

    return found
