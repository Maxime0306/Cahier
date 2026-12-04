from __future__ import annotations

import re
import httpx

LANGUAGETOOL_URL = "https://api.languagetool.org/v2/check"

LANG_MAP = {
    "fr": "fr",
    "en": "en-US",
}


def mask_markdown_non_prose(text: str) -> str:
    """
    Remplace les blocs de code, le code inline et les formules LaTeX par des espaces
    de même longueur afin de préserver les offsets exacts tout en évitant les faux positifs.
    """
    chars = list(text)

    def mask_pattern(pattern: str, flags: int = 0) -> None:
        for match in re.finditer(pattern, text, flags=flags):
            for idx in range(match.start(), match.end()):
                if chars[idx] != "\n":
                    chars[idx] = " "

    # Blocs de code ```...```
    mask_pattern(r"```[\s\S]*?```")
    # Blocs LaTeX $$...$$
    mask_pattern(r"\$\$[\s\S]*?\$\$")
    # Code inline `...`
    mask_pattern(r"`[^`\n]+`")
    # LaTeX inline $...$
    mask_pattern(r"(?<!\$)\$(?!\$)[^\n$]+?\$(?!\$)")
    # URLs markdown (http...)
    mask_pattern(r"https?://\S+")

    return "".join(chars)


def check_grammar(text: str, language: str = "fr") -> dict:
    """
    Interroge l'API LanguageTool (gratuite, sans clé) pour détecter les fautes
    d'orthographe et de grammaire en français ou en anglais.
    """
    lt_lang = LANG_MAP.get(language, "fr")
    masked = mask_markdown_non_prose(text)

    if not masked.strip():
        return {"language": language, "matches": [], "offline": False}

    try:
        with httpx.Client(timeout=12.0) as client:
            resp = client.post(
                LANGUAGETOOL_URL,
                data={"text": masked, "language": lt_lang},
                headers={"Accept": "application/json"},
            )
            resp.raise_for_status()
            payload = resp.json()
    except Exception as exc:
        return {
            "language": language,
            "matches": [],
            "offline": True,
            "error": f"Service de correction indisponible ({type(exc).__name__}).",
        }

    matches = []
    for m in payload.get("matches", []):
        offset = int(m.get("offset", 0))
        length = int(m.get("length", 0))
        replacements = [r.get("value", "") for r in m.get("replacements", [])[:5] if r.get("value")]
        rule = m.get("rule", {}) or {}
        category = (rule.get("category", {}) or {}).get("name", "")
        matches.append(
            {
                "offset": offset,
                "length": length,
                "original": text[offset : offset + length],
                "message": m.get("message", ""),
                "short_message": m.get("shortMessage", ""),
                "category": category,
                "replacements": replacements,
            }
        )

    return {"language": language, "matches": matches, "offline": False}
