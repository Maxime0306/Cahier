from __future__ import annotations

from datetime import datetime, timezone
import json
from pathlib import Path
import re
import sqlite3
import unicodedata
import uuid
import yaml

from backend.models import (
    DeckType,
    NoteCreate,
    NoteDetail,
    NoteKind,
    NoteMeta,
    NoteUpdate,
    RevisionDeck,
    SearchResult,
    SubjectSummary,
)

VALID_KINDS: set[str] = {"cours", "fiche", "exercices", "autre"}


def now_iso() -> str:
    return datetime.now(timezone.utc).replace(microsecond=0).isoformat()


def sanitize_segment(name: str, fallback: str = "sans-titre") -> str:
    cleaned = name.strip()
    cleaned = re.sub(r'[<>:"/\\|?*\x00-\x1f]', "-", cleaned)
    cleaned = re.sub(r"\s+", " ", cleaned).strip(" .")
    if not cleaned or cleaned in {".", ".."}:
        return fallback
    return cleaned[:80]


def slugify_filename(title: str) -> str:
    normalized = unicodedata.normalize("NFKD", title)
    ascii_text = normalized.encode("ascii", "ignore").decode("ascii")
    slug = re.sub(r"[^a-zA-Z0-9_-]+", "-", ascii_text).strip("-").lower()
    return slug[:80] or "note"


def parse_markdown_file(raw: str) -> tuple[dict, str]:
    if raw.startswith("---\n") or raw.startswith("---\r\n"):
        parts = re.split(r"^---\s*$", raw, maxsplit=2, flags=re.MULTILINE)
        if len(parts) == 3:
            meta_raw = parts[1]
            body = parts[2].lstrip("\r\n")
            try:
                loaded = yaml.safe_load(meta_raw)
                meta = loaded if isinstance(loaded, dict) else {}
            except yaml.YAMLError:
                meta = {}
            return meta, body
    return {}, raw


def dump_markdown_file(meta: dict, content: str) -> str:
    yaml_str = yaml.safe_dump(meta, allow_unicode=True, sort_keys=False).strip()
    body = content.rstrip() + "\n" if content else ""
    return f"---\n{yaml_str}\n---\n\n{body}"


def make_excerpt(content: str, max_len: int = 140) -> str:
    text = re.sub(r"```[\s\S]*?```", " ", content)
    text = re.sub(r"[#*_>`~\-\[\]()]", " ", text)
    text = re.sub(r"\s+", " ", text).strip()
    if len(text) <= max_len:
        return text
    return text[: max_len - 1].rstrip() + "…"


class Storage:
    def __init__(self, data_dir: Path) -> None:
        self.data_dir = data_dir
        self.notes_dir = data_dir / "notes"
        self.assets_dir = data_dir / "assets"
        self.settings_path = data_dir / "settings.json"
        self.db_path = data_dir / "index.db"
        self.notes_dir.mkdir(parents=True, exist_ok=True)
        self.assets_dir.mkdir(parents=True, exist_ok=True)
        self._init_db()
        self.reindex_all()

    def _connect(self) -> sqlite3.Connection:
        conn = sqlite3.connect(self.db_path)
        conn.row_factory = sqlite3.Row
        return conn

    def _init_db(self) -> None:
        with self._connect() as conn:
            conn.execute(
                """
                CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(
                    note_id UNINDEXED,
                    title,
                    subject,
                    tags,
                    content,
                    kind UNINDEXED,
                    updated_at UNINDEXED,
                    tokenize='unicode61 remove_diacritics 2'
                )
                """
            )
            conn.execute(
                """
                CREATE TABLE IF NOT EXISTS revision_decks (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    subject TEXT NOT NULL,
                    deck_type TEXT NOT NULL,
                    source_note_ids TEXT NOT NULL,
                    items_json TEXT NOT NULL,
                    created_at TEXT NOT NULL
                )
                """
            )

    def _note_path_from_id(self, note_id: str) -> Path:
        parts = [p for p in note_id.split("/") if p]
        if len(parts) != 2 or any(p in {".", ".."} for p in parts):
            raise ValueError("Identifiant de note invalide.")
        candidate = (self.notes_dir / parts[0] / f"{parts[1]}.md").resolve()
        if not str(candidate).startswith(str(self.notes_dir.resolve())):
            raise ValueError("Chemin de note hors du dossier autorisé.")
        return candidate

    def _read_note_from_path(self, path: Path) -> NoteDetail:
        rel = path.relative_to(self.notes_dir)
        subject_folder = rel.parent.name if rel.parent != Path(".") else "Général"
        note_id = f"{subject_folder}/{path.stem}"
        raw = path.read_text(encoding="utf-8")
        meta, content = parse_markdown_file(raw)

        stat_iso = datetime.fromtimestamp(path.stat().st_mtime, tz=timezone.utc).replace(microsecond=0).isoformat()
        title = str(meta.get("title") or path.stem.replace("-", " ").capitalize())
        subject = str(meta.get("subject") or subject_folder)
        raw_tags = meta.get("tags") or []
        if isinstance(raw_tags, str):
            tags = [t.strip() for t in raw_tags.split(",") if t.strip()]
        elif isinstance(raw_tags, list):
            tags = [str(t).strip() for t in raw_tags if str(t).strip()]
        else:
            tags = []
        kind_val = str(meta.get("kind") or "cours")
        kind: NoteKind = kind_val if kind_val in VALID_KINDS else "cours"  # type: ignore[assignment]
        created_at = str(meta.get("created_at") or stat_iso)
        updated_at = str(meta.get("updated_at") or stat_iso)

        return NoteDetail(
            id=note_id,
            title=title,
            subject=subject,
            tags=tags,
            kind=kind,
            created_at=created_at,
            updated_at=updated_at,
            excerpt=make_excerpt(content),
            content=content,
        )

    def _index_note(self, note: NoteDetail) -> None:
        with self._connect() as conn:
            conn.execute("DELETE FROM notes_fts WHERE note_id = ?", (note.id,))
            conn.execute(
                """
                INSERT INTO notes_fts (note_id, title, subject, tags, content, kind, updated_at)
                VALUES (?, ?, ?, ?, ?, ?, ?)
                """,
                (
                    note.id,
                    note.title,
                    note.subject,
                    " ".join(note.tags),
                    note.content,
                    note.kind,
                    note.updated_at,
                ),
            )

    def _remove_from_index(self, note_id: str) -> None:
        with self._connect() as conn:
            conn.execute("DELETE FROM notes_fts WHERE note_id = ?", (note_id,))

    def reindex_all(self) -> int:
        count = 0
        with self._connect() as conn:
            conn.execute("DELETE FROM notes_fts")
            for md_file in sorted(self.notes_dir.rglob("*.md")):
                if md_file.parent == self.notes_dir:
                    continue
                note = self._read_note_from_path(md_file)
                conn.execute(
                    """
                    INSERT INTO notes_fts (note_id, title, subject, tags, content, kind, updated_at)
                    VALUES (?, ?, ?, ?, ?, ?, ?)
                    """,
                    (
                        note.id,
                        note.title,
                        note.subject,
                        " ".join(note.tags),
                        note.content,
                        note.kind,
                        note.updated_at,
                    ),
                )
                count += 1
        return count

    # --- Subjects ---

    def list_subjects(self) -> list[SubjectSummary]:
        summaries: list[SubjectSummary] = []
        for entry in sorted(self.notes_dir.iterdir(), key=lambda p: p.name.lower()):
            if entry.is_dir() and not entry.name.startswith("."):
                note_count = len(list(entry.glob("*.md")))
                summaries.append(SubjectSummary(name=entry.name, note_count=note_count))
        return summaries

    def create_subject(self, name: str) -> SubjectSummary:
        safe_name = sanitize_segment(name, fallback="Nouvelle-matiere")
        folder = self.notes_dir / safe_name
        folder.mkdir(parents=True, exist_ok=True)
        return SubjectSummary(name=safe_name, note_count=len(list(folder.glob("*.md"))))

    # --- Notes ---

    def list_notes(self, subject: str | None = None) -> list[NoteMeta]:
        notes: list[NoteMeta] = []
        if subject:
            safe_subject = sanitize_segment(subject)
            target_dir = self.notes_dir / safe_subject
            if not target_dir.exists():
                return []
            files = sorted(target_dir.glob("*.md"))
        else:
            files = sorted(p for p in self.notes_dir.rglob("*.md") if p.parent != self.notes_dir)

        for md_file in files:
            detail = self._read_note_from_path(md_file)
            notes.append(NoteMeta(**detail.model_dump(exclude={"content"})))
        notes.sort(key=lambda n: n.updated_at, reverse=True)
        return notes

    def get_note(self, note_id: str) -> NoteDetail | None:
        try:
            path = self._note_path_from_id(note_id)
        except ValueError:
            return None
        if not path.exists():
            return None
        return self._read_note_from_path(path)

    def create_note(self, payload: NoteCreate) -> NoteDetail:
        safe_subject = sanitize_segment(payload.subject, fallback="Général")
        subject_dir = self.notes_dir / safe_subject
        subject_dir.mkdir(parents=True, exist_ok=True)

        base_slug = slugify_filename(payload.title)
        slug = base_slug
        counter = 2
        while (subject_dir / f"{slug}.md").exists():
            slug = f"{base_slug}-{counter}"
            counter += 1

        ts = now_iso()
        meta = {
            "title": payload.title.strip(),
            "subject": safe_subject,
            "tags": [t.strip() for t in payload.tags if t.strip()],
            "kind": payload.kind,
            "created_at": ts,
            "updated_at": ts,
        }
        path = subject_dir / f"{slug}.md"
        path.write_text(dump_markdown_file(meta, payload.content), encoding="utf-8")
        note = self._read_note_from_path(path)
        self._index_note(note)
        return note

    def update_note(self, note_id: str, payload: NoteUpdate) -> NoteDetail | None:
        old_path = self._note_path_from_id(note_id)
        if not old_path.exists():
            return None
        existing = self._read_note_from_path(old_path)

        new_title = payload.title.strip() if payload.title is not None else existing.title
        new_subject = sanitize_segment(payload.subject, fallback=existing.subject) if payload.subject is not None else existing.subject
        new_content = payload.content if payload.content is not None else existing.content
        new_tags = [t.strip() for t in payload.tags if t.strip()] if payload.tags is not None else existing.tags
        new_kind = payload.kind if payload.kind is not None else existing.kind

        ts = now_iso()
        meta = {
            "title": new_title,
            "subject": new_subject,
            "tags": new_tags,
            "kind": new_kind,
            "created_at": existing.created_at,
            "updated_at": ts,
        }

        target_dir = self.notes_dir / new_subject
        target_dir.mkdir(parents=True, exist_ok=True)

        if new_subject != existing.subject:
            slug = old_path.stem
            counter = 2
            while (target_dir / f"{slug}.md").exists():
                slug = f"{old_path.stem}-{counter}"
                counter += 1
            new_path = target_dir / f"{slug}.md"
            new_path.write_text(dump_markdown_file(meta, new_content), encoding="utf-8")
            old_path.unlink()
            self._remove_from_index(note_id)
        else:
            new_path = old_path
            new_path.write_text(dump_markdown_file(meta, new_content), encoding="utf-8")

        updated = self._read_note_from_path(new_path)
        self._index_note(updated)
        return updated

    def delete_note(self, note_id: str) -> bool:
        try:
            path = self._note_path_from_id(note_id)
        except ValueError:
            return False
        if not path.exists():
            return False
        path.unlink()
        self._remove_from_index(note_id)
        return True

    def search_notes(self, query: str, limit: int = 30) -> list[SearchResult]:
        tokens = re.findall(r"\w+", query, flags=re.UNICODE)
        if not tokens:
            return []
        fts_query = " ".join(f"{tok}*" for tok in tokens)
        with self._connect() as conn:
            rows = conn.execute(
                """
                SELECT
                    note_id,
                    title,
                    subject,
                    tags,
                    kind,
                    updated_at,
                    snippet(notes_fts, 4, '<mark>', '</mark>', '…', 18) AS snippet
                FROM notes_fts
                WHERE notes_fts MATCH ?
                ORDER BY bm25(notes_fts)
                LIMIT ?
                """,
                (fts_query, limit),
            ).fetchall()

        results: list[SearchResult] = []
        for row in rows:
            tags_list = [t for t in (row["tags"] or "").split() if t]
            kind_val = row["kind"] if row["kind"] in VALID_KINDS else "cours"
            results.append(
                SearchResult(
                    id=row["note_id"],
                    title=row["title"],
                    subject=row["subject"],
                    tags=tags_list,
                    kind=kind_val,
                    updated_at=row["updated_at"],
                    snippet=row["snippet"] or "",
                )
            )
        return results

    # --- Revision Decks (Flashcards & QCM) ---

    def save_deck(
        self,
        title: str,
        subject: str,
        deck_type: DeckType,
        source_note_ids: list[str],
        items: list[dict],
    ) -> RevisionDeck:
        deck_id = uuid.uuid4().hex[:12]
        created_at = now_iso()
        safe_subject = sanitize_segment(subject, fallback="Général")
        with self._connect() as conn:
            conn.execute(
                """
                INSERT INTO revision_decks (id, title, subject, deck_type, source_note_ids, items_json, created_at)
                VALUES (?, ?, ?, ?, ?, ?, ?)
                """,
                (
                    deck_id,
                    title.strip() or f"Révision {safe_subject}",
                    safe_subject,
                    deck_type,
                    json.dumps(source_note_ids, ensure_ascii=False),
                    json.dumps(items, ensure_ascii=False),
                    created_at,
                ),
            )
        return RevisionDeck(
            id=deck_id,
            title=title.strip() or f"Révision {safe_subject}",
            subject=safe_subject,
            deck_type=deck_type,
            source_note_ids=source_note_ids,
            items=items,
            created_at=created_at,
        )

    def list_decks(self) -> list[RevisionDeck]:
        with self._connect() as conn:
            rows = conn.execute(
                "SELECT * FROM revision_decks ORDER BY created_at DESC"
            ).fetchall()
        decks: list[RevisionDeck] = []
        for row in rows:
            decks.append(
                RevisionDeck(
                    id=row["id"],
                    title=row["title"],
                    subject=row["subject"],
                    deck_type=row["deck_type"],
                    source_note_ids=json.loads(row["source_note_ids"]),
                    items=json.loads(row["items_json"]),
                    created_at=row["created_at"],
                )
            )
        return decks

    def delete_deck(self, deck_id: str) -> bool:
        with self._connect() as conn:
            cur = conn.execute("DELETE FROM revision_decks WHERE id = ?", (deck_id,))
            return cur.rowcount > 0

    # --- Drawing Assets (PNG) ---

    def save_drawing_png(self, png_bytes: bytes) -> str:
        ts = datetime.now(timezone.utc).strftime("%Y%m%d-%H%M%S")
        filename = f"schema-{ts}-{uuid.uuid4().hex[:6]}.png"
        target = self.assets_dir / filename
        target.write_bytes(png_bytes)
        return filename

    def update_drawing_png(self, filename: str, png_bytes: bytes) -> bool:
        path = self.get_asset_path(filename)
        if not path:
            return False
        path.write_bytes(png_bytes)
        return True

    def delete_asset(self, filename: str) -> bool:
        path = self.get_asset_path(filename)
        if not path:
            return False
        path.unlink()
        return True

    def get_asset_path(self, filename: str) -> Path | None:
        if not re.fullmatch(r"[a-zA-Z0-9._-]+\.(png|jpg|jpeg|webp|svg)", filename):
            return None
        candidate = (self.assets_dir / filename).resolve()
        if not str(candidate).startswith(str(self.assets_dir.resolve())):
            return None
        if not candidate.exists():
            return None
        return candidate

    # --- Persistent App Settings ---

    def get_settings(self) -> dict:
        if not self.settings_path.exists():
            return {}
        try:
            loaded = json.loads(self.settings_path.read_text(encoding="utf-8"))
            return loaded if isinstance(loaded, dict) else {}
        except Exception:
            return {}

    def save_settings(self, data: dict) -> dict:
        self.settings_path.write_text(
            json.dumps(data, ensure_ascii=False, indent=2),
            encoding="utf-8",
        )
        return data
