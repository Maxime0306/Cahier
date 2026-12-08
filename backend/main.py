from __future__ import annotations

import base64
from contextlib import asynccontextmanager
from pathlib import Path
import subprocess
from fastapi import FastAPI, HTTPException, Query
from fastapi.responses import FileResponse, Response
from fastapi.staticfiles import StaticFiles

from backend.config import FRONTEND_DIR, get_data_dir
from backend.exporter import (
    export_deck_anki_apkg,
    export_deck_anki_csv,
    export_docx,
    export_full_backup_zip,
    export_html,
    export_markdown,
    export_pdf,
    export_subject_polycopie_docx,
    export_subject_polycopie_pdf,
    export_txt,
    import_backup_zip,
    import_docx_bytes_to_markdown,
    import_pdf_bytes_to_markdown,
)
from backend.grammar import check_grammar
from backend.importer import extract_revision_decks
from backend.models import (
    AppSettings,
    AssetUploadRequest,
    DocumentImportRequest,
    DrawingUploadRequest,
    GrammarCheckRequest,
    ImportResponseRequest,
    NoteCreate,
    NoteDetail,
    NoteLinksResponse,
    NoteMeta,
    NoteUpdate,
    PromptRequest,
    PromptResponse,
    RevisionDeck,
    SchemasPdfRequest,
    SearchResult,
    SrsCardState,
    SrsReviewRequest,
    StudySessionRequest,
    SubjectCreate,
    SubjectProgress,
    SubjectRenameRequest,
    SubjectSummary,
    TrashItem,
    WikilinkItem,
    ZipImportRequest,
)
from backend.prompt_builder import (
    DEFAULT_GEMINI_BASE_PROMPT,
    PROMPT_PRESETS,
    build_document_conversion_prompt,
    build_prompt,
)
from backend.storage import Storage, extract_wikilinks, sm2_review


NOTE_TEMPLATES = [
    {
        "id": "blank",
        "label": "Page vide",
        "default_kind": "cours",
        "content": "",
    },
    {
        "id": "cours",
        "label": "Fiche de cours",
        "default_kind": "cours",
        "content": "## Objectifs du chapitre\n\n- Comprendre les notions clés\n- Maîtriser les définitions et théorèmes\n\n## Définitions & Propriétés\n\n> [!NOTE] Définition\n> Résumez ici la notion fondamentale du cours.\n\n## Développement\n\n### 1. Concept principal\n\nExplications détaillées et exemple concret.\n\n## À retenir pour l'examen\n\n- [ ] Relire les définitions\n- [ ] Refaire les exemples du cours\n",
    },
    {
        "id": "tp",
        "label": "Compte-rendu de TP",
        "default_kind": "exercices",
        "content": "## Objectif du TP\n\nDécrivez le but de la séance pratique.\n\n## Environnement & Commandes\n\n```bash\n# Commandes utilisées\n```\n\n## Étapes réalisées\n\n- [ ] Exercice 1\n- [ ] Exercice 2\n- [ ] Tests de validation\n\n## Observations & Résultats\n\n| Test | Résultat attendu | Résultat obtenu |\n| --- | --- | --- |\n| Cas 1 | OK | |\n\n## Difficultés rencontrées\n\n> [!IMPORTANT] Bilan\n> Notez ici les points de blocage et leur solution.\n",
    },
    {
        "id": "revision",
        "label": "Fiche de révision",
        "default_kind": "fiche",
        "content": "## Essentiel en 3 points\n\n1. Point clé 1\n2. Point clé 2\n3. Point clé 3\n\n## Formules & Règles\n\n$$\nf(x) = a x + b\n$$\n\n> [!THEOREME] Théorème clé\n> Énoncé synthétique à connaître par cœur.\n\n> [!ATTENTION] Piège classique\n> Attention aux conditions d'application !\n\n## Checklist de révision\n\n- [ ] Fiche lue\n- [ ] Flashcards testées\n- [ ] QCM validé à > 80%\n",
    },
    {
        "id": "annale",
        "label": "Annale d'examen",
        "default_kind": "exercices",
        "content": "## Informations sujet\n\n- Session / Année :\n- Durée :\n- Documents autorisés :\n\n## Exercice 1 — Question de cours\n\n### Énoncé\n\n### Corrigé détaillé\n\n## Exercice 2 — Mise en pratique\n\n### Énoncé\n\n### Corrigé & Barème\n\n> [!ATTENTION] Erreurs fréquentes\n> Points de vigilance relevés sur le barème.\n",
    },
]


def create_app(storage: Storage | None = None) -> FastAPI:
    @asynccontextmanager
    async def lifespan(app: FastAPI):
        if getattr(app.state, "storage", None) is None:
            st = Storage(get_data_dir())
            st.purge_expired_trash(30)
            app.state.storage = st
        yield

    app = FastAPI(
        title="Cahier",
        description="Application locale de prise de notes de cours avec Atelier Prompt Gemini 4 Hydrogen (Low)",
        version="1.0.0",
        lifespan=lifespan,
    )

    @app.middleware("http")
    async def no_cache_static(request, call_next):
        response = await call_next(request)
        p = request.url.path
        if (
            p == "/"
            or p.endswith((".html", ".css", ".js", ".svg"))
            or p.startswith("/static/")
            or p.startswith("/api/assets/")
        ):
            response.headers["Cache-Control"] = "no-store, no-cache, must-revalidate"
        return response
    if storage is not None:
        app.state.storage = storage

    def get_storage() -> Storage:
        if getattr(app.state, "storage", None) is None:
            app.state.storage = Storage(get_data_dir())
        return app.state.storage

    @app.get("/api/health")
    def health():
        st = get_storage()
        return {"status": "ok", "mode": "local", "data_dir": str(st.data_dir)}

    @app.get("/api/templates")
    def list_templates():
        return NOTE_TEMPLATES

    # --- Subjects ---

    @app.get("/api/subjects", response_model=list[SubjectSummary])
    def list_subjects():
        return get_storage().list_subjects()

    @app.post("/api/subjects", response_model=SubjectSummary, status_code=201)
    def create_subject(payload: SubjectCreate):
        return get_storage().create_subject(payload.name)

    @app.put("/api/subjects/{name}/rename")
    def rename_subject(name: str, payload: SubjectRenameRequest):
        try:
            moved = get_storage().rename_subject(name, payload.new_name)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        return {"renamed": True, "moved": [{"old": o, "new": n} for o, n in moved]}

    @app.delete("/api/subjects/{name}")
    def trash_subject(name: str):
        item = get_storage().move_subject_to_trash(name)
        if not item:
            raise HTTPException(status_code=404, detail="Matière introuvable.")
        return item.model_dump()

    # --- Notes ---

    @app.get("/api/notes", response_model=list[NoteMeta])
    def list_notes(subject: str | None = Query(default=None)):
        return get_storage().list_notes(subject=subject)

    @app.post("/api/notes/{note_id:path}/trash", response_model=TrashItem)
    def trash_note(note_id: str):
        item = get_storage().move_note_to_trash(note_id)
        if not item:
            raise HTTPException(status_code=404, detail="Note introuvable.")
        return item

    @app.get("/api/notes/{note_id:path}/links", response_model=NoteLinksResponse)
    def get_note_links(note_id: str):
        st = get_storage()
        note = st.get_note(note_id)
        if not note:
            raise HTTPException(status_code=404, detail="Note introuvable.")
        outgoing: list[WikilinkItem] = []
        for target in extract_wikilinks(note.content):
            resolved = st.resolve_wikilink(target)
            if resolved:
                outgoing.append(
                    WikilinkItem(
                        id=resolved.id,
                        title=resolved.title,
                        subject=resolved.subject,
                        exists=True,
                    )
                )
            else:
                outgoing.append(
                    WikilinkItem(
                        id=f"new:{target}",
                        title=target,
                        subject="",
                        exists=False,
                    )
                )
        backlinks = st.find_backlinks(note)
        return NoteLinksResponse(outgoing=outgoing, backlinks=backlinks)

    @app.get("/api/notes/{note_id:path}", response_model=NoteDetail)
    def get_note(note_id: str):
        note = get_storage().get_note(note_id)
        if not note:
            raise HTTPException(status_code=404, detail="Note introuvable.")
        return note

    @app.post("/api/notes", response_model=NoteDetail, status_code=201)
    def create_note(payload: NoteCreate):
        return get_storage().create_note(payload)

    @app.put("/api/notes/{note_id:path}", response_model=NoteDetail)
    def update_note(note_id: str, payload: NoteUpdate):
        try:
            updated = get_storage().update_note(note_id, payload)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from exc
        if not updated:
            raise HTTPException(status_code=404, detail="Note introuvable.")
        return updated

    @app.delete("/api/notes/{note_id:path}")
    def delete_note(note_id: str):
        deleted = get_storage().delete_note(note_id)
        if not deleted:
            raise HTTPException(status_code=404, detail="Note introuvable.")
        return {"deleted": True, "id": note_id}

    # --- Search & Reindex ---

    @app.get("/api/search", response_model=list[SearchResult])
    def search_notes(q: str = Query(..., min_length=1)):
        return get_storage().search_notes(q)

    @app.post("/api/reindex")
    def reindex_notes():
        count = get_storage().reindex_all()
        return {"indexed": count}

    # --- Prompt Generator (Gemini 4 Hydrogen Low) ---

    @app.post("/api/prompts/generate", response_model=PromptResponse)
    def generate_prompt(payload: PromptRequest):
        st = get_storage()
        notes: list[NoteDetail] = []
        for nid in payload.note_ids:
            note = st.get_note(nid)
            if note:
                notes.append(note)
        effective_payload = payload
        if not (payload.base_prompt or "").strip():
            s = st.get_settings() or {}
            saved_base = (s.get("gemini_base_prompt", "") or "").strip()
            if not saved_base:
                preset_id = s.get("gemini_prompt_preset", "examen") or "examen"
                saved_base = PROMPT_PRESETS.get(preset_id, DEFAULT_GEMINI_BASE_PROMPT)
            effective_payload = payload.model_copy(update={"base_prompt": saved_base})
        return build_prompt(effective_payload, notes)

    @app.get("/api/prompts/convert-document", response_model=PromptResponse)
    def get_convert_document_prompt(
        study_level: str = Query(default="BUT / Licence"),
        keep_exact: bool = Query(default=True),
        extra: str = Query(default=""),
    ):
        return build_document_conversion_prompt(
            study_level=study_level,
            keep_exact=keep_exact,
            extra_instructions=extra,
        )

    # --- Revisions & Import ---

    @app.get("/api/revisions", response_model=list[RevisionDeck])
    def list_revisions():
        return get_storage().list_decks()

    @app.post("/api/revisions/import")
    def import_gemini_response(payload: ImportResponseRequest):
        st = get_storage()
        if payload.mode == "new_note":
            title = payload.title.strip() or "Fiche générée par Gemini"
            note = st.create_note(
                NoteCreate(
                    title=title,
                    subject=payload.subject or "Général",
                    content=payload.raw_text.strip(),
                    tags=["gemini", "revision"],
                    kind=payload.kind,
                )
            )
            return {"imported_type": "note", "note": note.model_dump()}

        extracted = extract_revision_decks(payload.raw_text)
        if not extracted:
            raise HTTPException(
                status_code=422,
                detail=(
                    "Aucun bloc JSON de Flashcards ou QCM détecté dans la réponse. "
                    "Vérifiez que la réponse contient le bloc ```json ... ``` ou utilisez 'Enregistrer comme fiche/note'."
                ),
            )

        created_decks: list[dict] = []
        for deck_type, detected_title, items in extracted:
            final_title = payload.title.strip() or detected_title or (
                "Flashcards Gemini" if deck_type == "flashcards" else "QCM Gemini"
            )
            deck = st.save_deck(
                title=final_title,
                subject=payload.subject or "Général",
                deck_type=deck_type,
                source_note_ids=payload.source_note_ids,
                items=items,
            )
            created_decks.append(deck.model_dump())

        return {"imported_type": "revisions", "decks": created_decks}

    @app.get("/api/revisions/{deck_id}/export")
    def export_revision_deck(deck_id: str, fmt: str = Query(default="csv", pattern="^(csv|apkg)$")):
        st = get_storage()
        deck = next((d for d in st.list_decks() if d.id == deck_id), None)
        if not deck:
            raise HTTPException(status_code=404, detail="Deck introuvable.")
        safe_name = deck.title.replace(" ", "_").replace("/", "-") or "deck"
        if fmt == "apkg":
            data = export_deck_anki_apkg(deck)
            return Response(
                content=data,
                media_type="application/octet-stream",
                headers={"Content-Disposition": f'attachment; filename="{safe_name}.apkg"'},
            )
        data = export_deck_anki_csv(deck)
        return Response(
            content=data,
            media_type="text/csv; charset=utf-8",
            headers={"Content-Disposition": f'attachment; filename="{safe_name}_anki.csv"'},
        )

    @app.delete("/api/revisions/{deck_id}")
    def delete_revision(deck_id: str):
        deleted = get_storage().delete_deck(deck_id)
        if not deleted:
            raise HTTPException(status_code=404, detail="Deck introuvable.")
        return {"deleted": True, "id": deck_id}

    # --- Trash (Corbeille 30 jours) ---

    @app.get("/api/trash", response_model=list[TrashItem])
    def list_trash():
        return get_storage().list_trash()

    @app.post("/api/trash/{trash_id}/restore")
    def restore_trash(trash_id: str):
        restored = get_storage().restore_trash_item(trash_id)
        if not restored:
            raise HTTPException(status_code=404, detail="Élément introuvable.")
        return {"restored": True, "id": restored}

    @app.delete("/api/trash/{trash_id}")
    def purge_trash(trash_id: str):
        ok = get_storage().purge_trash_item(trash_id)
        if not ok:
            raise HTTPException(status_code=404, detail="Élément introuvable.")
        return {"deleted": True}

    @app.delete("/api/trash")
    def empty_trash():
        count = get_storage().empty_trash()
        return {"purged": count}

    # --- SRS SM-2 & Study Stats ---

    @app.get("/api/srs/summary")
    def srs_summary():
        st = get_storage()
        decks = st.list_decks()
        total_due, per_deck = st.count_due_cards_by_deck(decks)
        cards = [c.model_dump() for c in st.load_all_srs_cards().values()]
        return {"total_due": total_due, "due_by_deck": per_deck, "cards": cards}

    @app.post("/api/srs/review", response_model=SrsCardState)
    def srs_review(payload: SrsReviewRequest):
        st = get_storage()
        prev = st.get_srs_card(payload.deck_id, payload.card_index)
        nxt = sm2_review(prev, payload.deck_id, payload.card_index, payload.quality)
        st.upsert_srs_card(nxt)
        return nxt

    @app.get("/api/stats/subjects", response_model=list[SubjectProgress])
    def stats_subjects():
        return get_storage().compute_subject_progress()

    @app.post("/api/stats/focus")
    def record_focus(payload: StudySessionRequest):
        get_storage().record_study_session(payload.subject, payload.duration_secs)
        return {"recorded": True}

    # --- Grammar Check (FR / EN) ---

    @app.post("/api/grammar/check")
    def grammar_check(payload: GrammarCheckRequest):
        return check_grammar(payload.text, payload.language)

    # --- Drawings / Assets ---

    def _decode_png_data_url(data_url: str) -> bytes:
        prefix = "data:image/png;base64,"
        if not data_url.startswith(prefix):
            raise HTTPException(status_code=400, detail="Format PNG base64 requis.")
        try:
            raw_bytes = base64.b64decode(data_url[len(prefix) :], validate=True)
        except Exception as exc:
            raise HTTPException(status_code=400, detail="Données image invalides.") from exc
        if len(raw_bytes) > 8 * 1024 * 1024:
            raise HTTPException(status_code=413, detail="Image trop volumineuse (max 8 Mo).")
        return raw_bytes

    @app.post("/api/assets/upload", status_code=201)
    def upload_generic_asset(payload: AssetUploadRequest):
        raw_b64 = payload.data_b64.split(",", 1)[-1]
        try:
            raw_bytes = base64.b64decode(raw_b64, validate=True)
        except Exception as exc:
            raise HTTPException(status_code=400, detail="Données fichier invalides.") from exc
        if len(raw_bytes) > 16 * 1024 * 1024:
            raise HTTPException(status_code=413, detail="Fichier trop volumineux (max 16 Mo).")
        ext = Path(payload.filename).suffix.lstrip(".").lower() or "png"
        saved = get_storage().save_asset_bytes(raw_bytes, ext=ext, prefix=payload.prefix)
        url = f"/api/assets/{saved}"
        return {"filename": saved, "url": url}

    @app.post("/api/import/document", status_code=201)
    def import_local_document(payload: DocumentImportRequest):
        raw_b64 = payload.data_b64.split(",", 1)[-1]
        try:
            raw_bytes = base64.b64decode(raw_b64, validate=True)
        except Exception as exc:
            raise HTTPException(status_code=400, detail="Données document invalides.") from exc
        ext = Path(payload.filename).suffix.lower()
        if ext == ".docx":
            md = import_docx_bytes_to_markdown(raw_bytes)
        elif ext == ".pdf":
            md = import_pdf_bytes_to_markdown(raw_bytes)
        elif ext in {".md", ".markdown", ".txt"}:
            md = raw_bytes.decode("utf-8", errors="replace")
        else:
            raise HTTPException(status_code=400, detail="Format supporté : PDF, DOCX, MD ou TXT.")
        title = payload.title.strip() or Path(payload.filename).stem.replace("-", " ").replace("_", " ").strip() or "Document importé"
        note = get_storage().create_note(
            NoteCreate(
                title=title,
                subject=payload.subject or "Général",
                content=md,
                tags=["import"],
                kind="cours",
            )
        )
        return note.model_dump()

    @app.post("/api/assets/drawings", status_code=201)
    def upload_drawing(payload: DrawingUploadRequest):
        if payload.data_url.startswith("data:image/svg+xml"):
            raw_b64 = payload.data_url.split(",", 1)[-1]
            svg_bytes = base64.b64decode(raw_b64)
            filename = get_storage().save_drawing_svg(svg_bytes.decode("utf-8", errors="replace"))
        else:
            raw_bytes = _decode_png_data_url(payload.data_url)
            filename = get_storage().save_drawing_png(raw_bytes)
        url = f"/api/assets/{filename}"
        alt = payload.label.strip() or "Schéma"
        return {"filename": filename, "url": url, "markdown": f"![{alt}]({url})"}

    @app.put("/api/assets/drawings/{filename}")
    def update_drawing(filename: str, payload: DrawingUploadRequest):
        raw_bytes = _decode_png_data_url(payload.data_url)
        updated = get_storage().update_drawing_png(filename, raw_bytes)
        if not updated:
            raise HTTPException(status_code=404, detail="Schéma introuvable.")
        url = f"/api/assets/{filename}"
        alt = payload.label.strip() or "Schéma"
        return {"filename": filename, "url": url, "markdown": f"![{alt}]({url})"}

    @app.delete("/api/assets/{filename}")
    def delete_asset(filename: str):
        deleted = get_storage().delete_asset(filename)
        if not deleted:
            raise HTTPException(status_code=404, detail="Schéma introuvable.")
        return {"deleted": True, "filename": filename}

    @app.get("/api/assets/{filename}")
    def serve_asset(filename: str):
        path = get_storage().get_asset_path(filename)
        if not path:
            raise HTTPException(status_code=404, detail="Fichier introuvable.")
        return FileResponse(path)

    # --- Persistent Settings ---

    @app.get("/api/settings", response_model=AppSettings)
    def get_settings():
        raw = get_storage().get_settings()
        return AppSettings(**raw)

    @app.put("/api/settings", response_model=AppSettings)
    def update_settings(payload: AppSettings):
        saved = get_storage().save_settings(payload.model_dump())
        return AppSettings(**saved)

    # --- Export (PDF, DOCX, HTML, Markdown, TXT) ---

    @app.get("/api/export/{note_id:path}")
    def export_note(
        note_id: str,
        fmt: str = Query(default="pdf", pattern="^(pdf|docx|html|md|txt)$"),
    ):
        st = get_storage()
        note = st.get_note(note_id)
        if not note:
            raise HTTPException(status_code=404, detail="Note introuvable.")

        stem = note_id.split("/")[-1] or "cours"
        if fmt == "pdf":
            data = export_pdf(note, st)
            media = "application/pdf"
            ext = "pdf"
        elif fmt == "docx":
            data = export_docx(note, st)
            media = "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            ext = "docx"
        elif fmt == "html":
            data = export_html(note, st)
            media = "text/html; charset=utf-8"
            ext = "html"
        elif fmt == "txt":
            data = export_txt(note)
            media = "text/plain; charset=utf-8"
            ext = "txt"
        else:
            data = export_markdown(note)
            media = "text/markdown; charset=utf-8"
            ext = "md"

        return Response(
            content=data,
            media_type=media,
            headers={"Content-Disposition": f'attachment; filename="{stem}.{ext}"'},
        )

    @app.get("/api/export-subject/{subject}")
    def export_subject_polycopie(subject: str, fmt: str = Query(default="pdf", pattern="^(pdf|docx)$")):
        st = get_storage()
        metas = st.list_notes(subject=subject)
        if not metas:
            raise HTTPException(status_code=404, detail="Aucun cours dans cette matière.")
        notes = [n for m in reversed(metas) if (n := st.get_note(m.id)) is not None]
        safe_sub = subject.replace(" ", "_").replace("/", "-")
        if fmt == "docx":
            data = export_subject_polycopie_docx(subject, notes, st)
            return Response(
                content=data,
                media_type="application/vnd.openxmlformats-officedocument.wordprocessingml.document",
                headers={"Content-Disposition": f'attachment; filename="Polycopie_{safe_sub}.docx"'},
            )
        data = export_subject_polycopie_pdf(subject, notes, st)
        return Response(
            content=data,
            media_type="application/pdf",
            headers={"Content-Disposition": f'attachment; filename="Polycopie_{safe_sub}.pdf"'},
        )

    @app.post("/api/prompts/schemas-pdf")
    def export_prompt_schemas_pdf(payload: SchemasPdfRequest):
        st = get_storage()
        notes = [n for nid in payload.note_ids if (n := st.get_note(nid)) is not None]
        if not notes:
            raise HTTPException(status_code=400, detail="Aucun cours sélectionné.")
        data = export_subject_polycopie_pdf(payload.title or "Cours pour Gemini", notes, st)
        return Response(
            content=data,
            media_type="application/pdf",
            headers={"Content-Disposition": 'attachment; filename="gemini-cours-avec-schemas.pdf"'},
        )

    @app.get("/api/backup/zip")
    def download_backup_zip():
        data = export_full_backup_zip(get_storage())
        return Response(
            content=data,
            media_type="application/zip",
            headers={"Content-Disposition": 'attachment; filename="cahier-backup.zip"'},
        )

    @app.post("/api/backup/import-zip")
    def restore_backup_zip(payload: ZipImportRequest):
        raw_b64 = payload.data_b64.split(",", 1)[-1]
        try:
            raw_bytes = base64.b64decode(raw_b64, validate=True)
        except Exception as exc:
            raise HTTPException(status_code=400, detail="Archive ZIP invalide.") from exc
        count = import_backup_zip(raw_bytes, get_storage())
        return {"imported": count}

    @app.post("/api/backup/git-snapshot")
    def git_snapshot():
        data_dir = get_storage().data_dir
        try:
            if not (data_dir / ".git").exists():
                subprocess.run(["git", "init"], cwd=data_dir, check=True, capture_output=True, text=True)
            gi = data_dir / ".gitignore"
            if not gi.exists():
                gi.write_text("index.db-wal\nindex.db-shm\nexports/\n", encoding="utf-8")
            subprocess.run(["git", "add", "-A"], cwd=data_dir, check=True, capture_output=True, text=True)
            res = subprocess.run(
                ["git", "commit", "-m", "Cahier snapshot"],
                cwd=data_dir,
                capture_output=True,
                text=True,
            )
            if res.returncode != 0:
                out_txt = (res.stdout or "") + (res.stderr or "")
                if "nothing to commit" in out_txt:
                    return {"message": "Déjà à jour (aucun changement)."}
                raise HTTPException(status_code=500, detail=out_txt.strip() or "Erreur git commit.")
            remotes = subprocess.run(["git", "remote"], cwd=data_dir, capture_output=True, text=True)
            if remotes.returncode == 0 and remotes.stdout.strip():
                push = subprocess.run(["git", "push"], cwd=data_dir, capture_output=True, text=True)
                if push.returncode == 0:
                    return {"message": "Snapshot Git créé et poussé sur le dépôt distant."}
            return {"message": "Snapshot Git local enregistré."}
        except HTTPException:
            raise
        except Exception as exc:
            raise HTTPException(status_code=500, detail=str(exc)) from exc

    # --- Frontend Static Serving ---

    if FRONTEND_DIR.exists():
        app.mount("/static", StaticFiles(directory=FRONTEND_DIR), name="static")
        app.mount("/", StaticFiles(directory=FRONTEND_DIR, html=True), name="frontend")

    return app


app = create_app()
