from __future__ import annotations

import base64
from contextlib import asynccontextmanager
from fastapi import FastAPI, HTTPException, Query
from fastapi.responses import FileResponse, Response
from fastapi.staticfiles import StaticFiles

from backend.config import FRONTEND_DIR, get_data_dir
from backend.exporter import export_docx, export_html, export_markdown, export_pdf, export_txt
from backend.grammar import check_grammar
from backend.importer import extract_revision_decks
from backend.models import (
    AppSettings,
    DrawingUploadRequest,
    GrammarCheckRequest,
    ImportResponseRequest,
    NoteCreate,
    NoteDetail,
    NoteMeta,
    NoteUpdate,
    PromptRequest,
    PromptResponse,
    RevisionDeck,
    SearchResult,
    SubjectCreate,
    SubjectSummary,
)
from backend.prompt_builder import build_document_conversion_prompt, build_prompt
from backend.storage import Storage


def create_app(storage: Storage | None = None) -> FastAPI:
    @asynccontextmanager
    async def lifespan(app: FastAPI):
        if getattr(app.state, "storage", None) is None:
            app.state.storage = Storage(get_data_dir())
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
        if (
            request.url.path == "/"
            or request.url.path.startswith("/static/")
            or request.url.path.startswith("/api/assets/")
        ):
            response.headers["Cache-Control"] = "no-store, no-cache, must-revalidate"
        return response
    if storage is not None:
        app.state.storage = storage

    def get_storage() -> Storage:
        if getattr(app.state, "storage", None) is None:
            app.state.storage = Storage(get_data_dir())
        return app.state.storage

    # --- Subjects ---

    @app.get("/api/subjects", response_model=list[SubjectSummary])
    def list_subjects():
        return get_storage().list_subjects()

    @app.post("/api/subjects", response_model=SubjectSummary, status_code=201)
    def create_subject(payload: SubjectCreate):
        return get_storage().create_subject(payload.name)

    # --- Notes ---

    @app.get("/api/notes", response_model=list[NoteMeta])
    def list_notes(subject: str | None = Query(default=None)):
        return get_storage().list_notes(subject=subject)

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
        return build_prompt(payload, notes)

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

    @app.delete("/api/revisions/{deck_id}")
    def delete_revision(deck_id: str):
        deleted = get_storage().delete_deck(deck_id)
        if not deleted:
            raise HTTPException(status_code=404, detail="Deck introuvable.")
        return {"deleted": True, "id": deck_id}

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

    @app.post("/api/assets/drawings", status_code=201)
    def upload_drawing(payload: DrawingUploadRequest):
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

    # --- Frontend Static Serving ---

    if FRONTEND_DIR.exists():
        app.mount("/static", StaticFiles(directory=FRONTEND_DIR), name="static")

        @app.get("/", include_in_schema=False)
        def serve_index():
            return FileResponse(FRONTEND_DIR / "index.html")

    return app


app = create_app()
