from pathlib import Path
from fastapi.testclient import TestClient

from backend.main import create_app
from backend.storage import Storage


def make_client(tmp_path: Path) -> TestClient:
    storage = Storage(tmp_path)
    app = create_app(storage=storage)
    return TestClient(app)


def test_subjects_and_notes_crud(tmp_path: Path):
    client = make_client(tmp_path)

    # Create subject
    r = client.post("/api/subjects", json={"name": "Algorithmique"})
    assert r.status_code == 201
    assert r.json()["name"] == "Algorithmique"

    # Create note
    r = client.post(
        "/api/notes",
        json={
            "title": "Tri Fusion et Complexité",
            "subject": "Algorithmique",
            "content": "# Tri Fusion\n\nComplexité en $O(n \\log n)$.\n",
            "tags": ["algo", "tri"],
            "kind": "cours",
        },
    )
    assert r.status_code == 201
    note = r.json()
    note_id = note["id"]
    assert note_id.startswith("Algorithmique/")
    assert (tmp_path / "notes" / "Algorithmique" / "tri-fusion-et-complexite.md").exists()

    # Read note
    r = client.get(f"/api/notes/{note_id}")
    assert r.status_code == 200
    assert "Complexité" in r.json()["content"]

    # Update note
    r = client.put(
        f"/api/notes/{note_id}",
        json={"content": "# Tri Fusion\n\nAlgorithme diviser pour régner.\n", "tags": ["algo", "examen"]},
    )
    assert r.status_code == 200
    assert "diviser pour régner" in r.json()["content"]
    assert "examen" in r.json()["tags"]

    # Delete note
    r = client.delete(f"/api/notes/{note_id}")
    assert r.status_code == 200
    assert client.get(f"/api/notes/{note_id}").status_code == 404


def test_fts5_search_french_diacritics(tmp_path: Path):
    client = make_client(tmp_path)
    client.post(
        "/api/notes",
        json={
            "title": "Algèbre Linéaire",
            "subject": "Maths",
            "content": "Une matrice inversible possède un déterminant non nul.",
            "tags": ["matrice"],
        },
    )

    # Search without accents should match accented French text
    r = client.get("/api/search", params={"q": "algebre determinant"})
    assert r.status_code == 200
    results = r.json()
    assert len(results) == 1
    assert results[0]["title"] == "Algèbre Linéaire"


def test_prompt_generation_multi_course_and_selection(tmp_path: Path):
    client = make_client(tmp_path)
    n1 = client.post(
        "/api/notes",
        json={"title": "Chapitre 1 SQL", "subject": "BDD", "content": "SELECT * FROM etudiants;"},
    ).json()
    n2 = client.post(
        "/api/notes",
        json={"title": "Chapitre 2 Jointures", "subject": "BDD", "content": "INNER JOIN et LEFT JOIN."},
    ).json()

    r = client.post(
        "/api/prompts/generate",
        json={
            "note_ids": [n1["id"], n2["id"]],
            "selected_text": "LEFT JOIN garde toutes les lignes de gauche",
            "selected_source_title": "Chapitre 2 Jointures",
            "actions": ["summary", "flashcards", "qcm", "question"],
            "custom_question": "Quelle est la différence entre INNER JOIN et LEFT JOIN ?",
            "detail_level": "concis",
            "study_level": "BUT Informatique",
            "strict_course_only": True,
        },
    )
    assert r.status_code == 200
    data = r.json()
    prompt = data["prompt"]
    assert "BUT Informatique" in prompt
    assert "CONTRAINTE STRICTE" in prompt
    assert "<extrait_selectionne" in prompt
    assert "Chapitre 1 SQL" in prompt
    assert "Chapitre 2 Jointures" in prompt
    assert '"type": "flashcards"' in prompt
    assert '"type": "qcm"' in prompt
    assert "INNER JOIN et LEFT JOIN" in prompt
    assert data["char_count"] == len(prompt)
    assert data["estimated_tokens"] > 0
    assert len(data["sources"]) == 3


def test_import_gemini_revisions_and_note(tmp_path: Path):
    client = make_client(tmp_path)

    gemini_reply = """
Voici tes révisions basées sur le cours !

```json
{
  "type": "flashcards",
  "title": "Bases SQL",
  "items": [
    {"front": "Que fait LEFT JOIN ?", "back": "Retourne toutes les lignes de la table de gauche et les correspondances à droite."},
    {"front": "Que fait GROUP BY ?", "back": "Regroupe les lignes ayant des valeurs identiques pour appliquer des fonctions d'agrégation."}
  ]
}
```

```json
{
  "type": "qcm",
  "title": "Quiz SQL",
  "items": [
    {
      "question": "Quelle clause filtre après un GROUP BY ?",
      "choices": ["WHERE", "HAVING", "ORDER BY", "LIMIT"],
      "answer_index": 1,
      "explanation": "HAVING filtre les groupes créés par GROUP BY."
    }
  ]
}
```
"""

    r = client.post(
        "/api/revisions/import",
        json={"raw_text": gemini_reply, "subject": "BDD", "mode": "auto_revision"},
    )
    assert r.status_code == 200
    body = r.json()
    assert body["imported_type"] == "revisions"
    assert len(body["decks"]) == 2
    assert {d["deck_type"] for d in body["decks"]} == {"flashcards", "qcm"}

    # Verify persisted in SQLite
    decks = client.get("/api/revisions").json()
    assert len(decks) == 2

    # Delete one deck
    del_res = client.delete(f"/api/revisions/{decks[0]['id']}")
    assert del_res.status_code == 200
    assert len(client.get("/api/revisions").json()) == 1

    # Import as new note
    r_note = client.post(
        "/api/revisions/import",
        json={
            "raw_text": "## Fiche SQL\n- `SELECT`\n- `JOIN`",
            "title": "Fiche SQL Gemini",
            "subject": "BDD",
            "mode": "new_note",
        },
    )
    assert r_note.status_code == 200
    assert r_note.json()["imported_type"] == "note"
    assert (tmp_path / "notes" / "BDD" / "fiche-sql-gemini.md").exists()


def test_convert_document_prompt(tmp_path: Path):
    client = make_client(tmp_path)

    r_exact = client.get(
        "/api/prompts/convert-document",
        params={"study_level": "BUT Informatique", "keep_exact": "true", "extra": "Garde les exercices"},
    )
    assert r_exact.status_code == 200
    data = r_exact.json()
    assert "PDF, DOCX" in data["prompt"]
    assert "LaTeX" in data["prompt"]
    assert "Fidélité maximale" in data["prompt"]
    assert "Garde les exercices" in data["prompt"]

    r_clean = client.get("/api/prompts/convert-document", params={"keep_exact": "false"})
    assert r_clean.status_code == 200
    assert "Nettoyage léger" in r_clean.json()["prompt"]


def test_grammar_masking_preserves_length():
    from backend.grammar import mask_markdown_non_prose

    raw = "Voici une formule $x^2 + y^2$ et du code:\n```python\nx = 1\n```\nFin du texte."
    masked = mask_markdown_non_prose(raw)
    assert len(masked) == len(raw)
    assert "x^2" not in masked
    assert "python" not in masked
    assert "Voici une formule" in masked
    assert "Fin du texte." in masked


def test_drawing_upload_and_serve(tmp_path: Path):
    client = make_client(tmp_path)
    # 1x1 transparent PNG in base64
    tiny_png_b64 = (
        "data:image/png;base64,"
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII="
    )

    r = client.post(
        "/api/assets/drawings",
        json={"data_url": tiny_png_b64, "label": "Arbre binaire"},
    )
    assert r.status_code == 201
    data = r.json()
    assert data["filename"].startswith("schema-") and data["filename"].endswith(".png")
    assert data["markdown"] == f"![Arbre binaire]({data['url']})"
    assert (tmp_path / "assets" / data["filename"]).exists()

    # Serve uploaded image back
    r_img = client.get(data["url"])
    assert r_img.status_code == 200
    assert r_img.content.startswith(b"\x89PNG")

    # Update drawing in place
    r_upd = client.put(
        f"/api/assets/drawings/{data['filename']}",
        json={"data_url": tiny_png_b64, "label": "Arbre binaire v2"},
    )
    assert r_upd.status_code == 200
    assert r_upd.json()["markdown"] == f"![Arbre binaire v2]({data['url']})"

    # Delete drawing from disk
    r_del = client.delete(data["url"])
    assert r_del.status_code == 200
    assert not (tmp_path / "assets" / data["filename"]).exists()
    assert client.get(data["url"]).status_code == 404


def test_settings_persistence_across_restart(tmp_path: Path):
    client1 = make_client(tmp_path)
    r_def = client1.get("/api/settings")
    assert r_def.status_code == 200
    assert r_def.json()["theme"] == "light"

    updated_payload = {
        "theme": "dark",
        "view_mode": "split",
        "sidebar_collapsed": True,
        "collapsed_subjects": ["Maths"],
        "last_note_id": "Maths/algebre",
        "grammar_lang": "en",
        "symbol_mode": "latex",
        "symbol_cat": "info",
        "ai_detail": "approfondi",
        "ai_level": "BUT 2",
        "ai_strict_only": True,
        "convert_fidelity": "clean",
        "draw_color": "#2383e2",
        "draw_width": 9,
        "draw_grid": False,
    }
    r_put = client1.put("/api/settings", json=updated_payload)
    assert r_put.status_code == 200
    assert (tmp_path / "settings.json").exists()

    # Simulate app restart with a fresh Storage + FastAPI instance
    client2 = make_client(tmp_path)
    r_after = client2.get("/api/settings")
    assert r_after.status_code == 200
    after_json = r_after.json()
    for k, v in updated_payload.items():
        assert after_json[k] == v

    # Vérifier la compatibilité avec les réglages écrits par Cahier Rust (theme='color', champs typo)
    rust_payload = {
        **updated_payload,
        "theme": "color",
        "dyslexia_mode": True,
        "high_contrast": True,
        "editor_font_size": 16,
        "reading_width": 900,
    }
    r_put_rust = client2.put("/api/settings", json=rust_payload)
    assert r_put_rust.status_code == 200
    assert r_put_rust.json()["theme"] == "color"
    assert r_put_rust.json()["dyslexia_mode"] is True


def test_export_pdf_docx_html_md_txt(tmp_path: Path):
    client = make_client(tmp_path)
    tiny_png_b64 = (
        "data:image/png;base64,"
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII="
    )
    img = client.post("/api/assets/drawings", json={"data_url": tiny_png_b64, "label": "Graphe"}).json()

    note = client.post(
        "/api/notes",
        json={
            "title": "Cours Graphes & Complexité",
            "subject": "Algo",
            "content": f"## Introduction\n\nUn graphe **orienté**.\n\n- Sommets\n- Arêtes\n\n```python\nprint('ok')\n```\n\n{img['markdown']}\n",
            "tags": ["algo", "graphes"],
            "kind": "cours",
        },
    ).json()

    r_pdf = client.get(f"/api/export/{note['id']}", params={"fmt": "pdf"})
    assert r_pdf.status_code == 200
    assert r_pdf.content.startswith(b"%PDF-")

    r_docx = client.get(f"/api/export/{note['id']}", params={"fmt": "docx"})
    assert r_docx.status_code == 200
    assert r_docx.content.startswith(b"PK")

    r_html = client.get(f"/api/export/{note['id']}", params={"fmt": "html"})
    assert r_html.status_code == 200
    assert "data:image/png;base64," in r_html.text

    r_md = client.get(f"/api/export/{note['id']}", params={"fmt": "md"})
    assert r_md.status_code == 200
    assert "# Cours Graphes & Complexité" in r_md.text

    r_txt = client.get(f"/api/export/{note['id']}", params={"fmt": "txt"})
    assert r_txt.status_code == 200
    assert "COURS GRAPHES" in r_txt.text


def test_parity_features_trash_wikilinks_srs_anki_polycopie_and_backup(tmp_path: Path):
    import base64
    client = make_client(tmp_path)

    # 1. Health, templates & static root serving
    assert client.get("/api/health").json()["status"] == "ok"
    assert len(client.get("/api/templates").json()) >= 5
    assert client.get("/styles.css").status_code == 200
    assert client.get("/storage-adapter.js").status_code == 200

    # 2. Wikilinks & backlinks
    n1 = client.post(
        "/api/notes",
        json={"title": "Vecteurs", "subject": "Maths", "content": "Produit scalaire.", "tags": ["algebre"], "kind": "cours"},
    ).json()
    n2 = client.post(
        "/api/notes",
        json={"title": "Perceptron", "subject": "IA", "content": "Voir [[Vecteurs]].", "tags": ["ia"], "kind": "cours"},
    ).json()
    links_n1 = client.get(f"/api/notes/{n1['id']}/links").json()
    assert len(links_n1["backlinks"]) == 1
    assert links_n1["backlinks"][0]["title"] == "Perceptron"
    links_n2 = client.get(f"/api/notes/{n2['id']}/links").json()
    assert links_n2["outgoing"][0]["exists"] is True

    # 3. Trash & restore + Subject rename
    tr = client.post(f"/api/notes/{n2['id']}/trash").json()
    assert len(client.get("/api/trash").json()) == 1
    assert client.get(f"/api/notes/{n2['id']}").status_code == 404
    assert client.post(f"/api/trash/{tr['id']}/restore").status_code == 200
    assert client.get(f"/api/notes/{n2['id']}").status_code == 200

    ren = client.put("/api/subjects/IA/rename", json={"new_name": "Intelligence"}).json()
    assert ren["renamed"] is True
    assert client.get("/api/notes/Intelligence/perceptron").status_code == 200

    # 4. SRS SM-2 + Pomodoro + Stats + Anki CSV/APKG
    imp = client.post(
        "/api/revisions/import",
        json={
            "raw_text": '```json\n{"type":"flashcards","title":"Deck Maths","items":[{"front":"Q1","back":"R1"}]}\n```',
            "subject": "Maths",
            "mode": "auto_revision",
        },
    ).json()
    deck_id = imp["decks"][0]["id"]
    rev = client.post("/api/srs/review", json={"deck_id": deck_id, "card_index": 0, "quality": 4}).json()
    assert rev["repetitions"] == 1
    assert client.get("/api/srs/summary").json()["total_due"] == 0
    assert client.post("/api/stats/focus", json={"subject": "Maths", "duration_secs": 1500}).status_code == 200
    stats = client.get("/api/stats/subjects").json()
    assert any(s["subject"] == "Maths" and s["focus_minutes"] == 25 for s in stats)

    assert "Q1\tR1" in client.get(f"/api/revisions/{deck_id}/export?fmt=csv").text
    assert client.get(f"/api/revisions/{deck_id}/export?fmt=apkg").content.startswith(b"PK")

    # 5. Polycopié PDF / DOCX + Asset upload + Backup ZIP roundtrip + Import DOCX
    assert client.get("/api/export-subject/Maths?fmt=pdf").content.startswith(b"%PDF-")
    docx_poly = client.get("/api/export-subject/Maths?fmt=docx").content
    assert docx_poly.startswith(b"PK")

    up = client.post(
        "/api/assets/upload",
        json={"filename": "memo.webm", "data_b64": base64.b64encode(b"WEBM").decode(), "prefix": "memo"},
    ).json()
    assert client.get(up["url"]).status_code == 200

    doc_imp = client.post(
        "/api/import/document",
        json={"filename": "poly.docx", "data_b64": base64.b64encode(docx_poly).decode(), "subject": "Maths"},
    )
    assert doc_imp.status_code == 201

    zip_bytes = client.get("/api/backup/zip").content
    assert zip_bytes.startswith(b"PK")
    tmp2 = tmp_path / "restore_target"
    client_restore = make_client(tmp2)
    r_imp = client_restore.post(
        "/api/backup/import-zip",
        json={"data_b64": base64.b64encode(zip_bytes).decode()},
    )
    assert r_imp.status_code == 200
    assert r_imp.json()["imported"] >= 2


def test_custom_gemini_base_prompt_settings_and_audio_delete(tmp_path: Path):
    import base64

    client = make_client(tmp_path)

    # Sauvegarde des paramètres Gemini + Pomodoro
    cur = client.get("/api/settings").json()
    cur["gemini_base_prompt"] = "Professeur {niveau} orienté examens."
    cur["pomodoro_work_mins"] = 35
    cur["pomodoro_break_mins"] = 8
    cur["default_flashcards_count"] = 10
    cur["default_qcm_count"] = 7
    r_put = client.put("/api/settings", json=cur)
    assert r_put.status_code == 200
    saved = r_put.json()
    assert saved["gemini_base_prompt"] == "Professeur {niveau} orienté examens."
    assert saved["pomodoro_work_mins"] == 35
    assert saved["pomodoro_break_mins"] == 8

    # Génération de prompt utilisant automatiquement le prompt de base sauvegardé
    r_prompt = client.post(
        "/api/prompts/generate",
        json={
            "note_ids": [],
            "actions": ["summary"],
            "study_level": "L3 Info",
            "detail_level": "concis",
        },
    )
    assert r_prompt.status_code == 200
    assert r_prompt.json()["prompt"].startswith("Professeur L3 Info orienté examens.")

    # Upload + suppression d'un mémo vocal (.wav)
    up = client.post(
        "/api/assets/upload",
        json={"filename": "memo.wav", "data_b64": base64.b64encode(b"RIFFWAVE").decode(), "prefix": "memo"},
    )
    assert up.status_code in (200, 201)
    fname = up.json()["filename"]
    assert client.get(f"/api/assets/{fname}").status_code == 200
    d = client.delete(f"/api/assets/{fname}")
    assert d.status_code == 200
    assert client.get(f"/api/assets/{fname}").status_code == 404



