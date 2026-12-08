from __future__ import annotations

from datetime import date, datetime, timedelta, timezone
import json
from pathlib import Path
import re
import shutil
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
    SrsCardState,
    SubjectProgress,
    SubjectSummary,
    TrashItem,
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


def extract_wikilinks(content: str) -> list[str]:
    seen: list[str] = []
    for m in re.finditer(r"\[\[([^\[\]]+?)\]\]", content):
        raw = m.group(1).split("|", 1)[0].strip()
        if raw and raw not in seen:
            seen.append(raw)
    return seen


def sm2_review(
    prev: SrsCardState | None,
    deck_id: str,
    card_index: int,
    quality: int,
    today: date | None = None,
) -> SrsCardState:
    today = today or datetime.now(timezone.utc).date()
    q = max(0, min(5, int(quality)))
    repetitions = prev.repetitions if prev else 0
    interval_days = prev.interval_days if prev else 0
    ease_factor = prev.ease_factor if prev else 2.5
    total_reviews = (prev.total_reviews if prev else 0) + 1
    total_correct = (prev.total_correct if prev else 0) + (1 if q >= 3 else 0)

    if q < 3:
        repetitions = 0
        interval_days = 1
    else:
        repetitions += 1
        if repetitions == 1:
            interval_days = 4 if q == 5 else 1
        elif repetitions == 2:
            interval_days = 6
        else:
            interval_days = max(1, round(interval_days * ease_factor))

    ease_factor = ease_factor + (0.1 - (5.0 - q) * (0.08 + (5.0 - q) * 0.02))
    if ease_factor < 1.3:
        ease_factor = 1.3

    due_date = (today + timedelta(days=interval_days)).isoformat()
    return SrsCardState(
        deck_id=deck_id,
        card_index=card_index,
        repetitions=repetitions,
        interval_days=interval_days,
        ease_factor=ease_factor,
        due_date=due_date,
        last_reviewed=today.isoformat(),
        total_reviews=total_reviews,
        total_correct=total_correct,
    )


def _file_fingerprint(path: Path) -> tuple[int, int]:
    try:
        st = path.stat()
        return (int(st.st_mtime_ns), int(st.st_size))
    except OSError:
        return (0, 0)


class Storage:
    def __init__(self, data_dir: Path) -> None:
        self.data_dir = data_dir
        self.notes_dir = data_dir / "notes"
        self.assets_dir = data_dir / "assets"
        self.trash_dir = data_dir / "trash"
        self.settings_path = data_dir / "settings.json"
        self.db_path = data_dir / "index.db"
        self.notes_dir.mkdir(parents=True, exist_ok=True)
        self.assets_dir.mkdir(parents=True, exist_ok=True)
        self._init_db()
        self.sync_index_incremental()

    def _connect(self) -> sqlite3.Connection:
        conn = sqlite3.connect(self.db_path, timeout=5.0)
        conn.row_factory = sqlite3.Row
        conn.execute("PRAGMA busy_timeout = 5000")
        return conn

    def _init_db(self) -> None:
        with self._connect() as conn:
            conn.executescript(
                """
                PRAGMA journal_mode = WAL;
                PRAGMA synchronous = NORMAL;
                PRAGMA temp_store = MEMORY;
                CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(
                    note_id UNINDEXED,
                    title,
                    subject,
                    tags,
                    content,
                    kind UNINDEXED,
                    updated_at UNINDEXED,
                    tokenize='unicode61 remove_diacritics 2'
                );
                CREATE TABLE IF NOT EXISTS notes_sync_state (
                    note_id TEXT PRIMARY KEY,
                    mtime_ns INTEGER NOT NULL,
                    file_size INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS revision_decks (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    subject TEXT NOT NULL,
                    deck_type TEXT NOT NULL,
                    source_note_ids TEXT NOT NULL,
                    items_json TEXT NOT NULL,
                    created_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS trash_items (
                    id TEXT PRIMARY KEY,
                    item_type TEXT NOT NULL,
                    original_id TEXT NOT NULL,
                    title TEXT NOT NULL,
                    subject TEXT NOT NULL,
                    trash_path TEXT NOT NULL,
                    deleted_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS srs_cards (
                    deck_id TEXT NOT NULL,
                    card_index INTEGER NOT NULL,
                    repetitions INTEGER NOT NULL,
                    interval_days INTEGER NOT NULL,
                    ease_factor REAL NOT NULL,
                    due_date TEXT NOT NULL,
                    last_reviewed TEXT NOT NULL,
                    total_reviews INTEGER NOT NULL,
                    total_correct INTEGER NOT NULL,
                    PRIMARY KEY (deck_id, card_index)
                );
                CREATE TABLE IF NOT EXISTS study_sessions (
                    id TEXT PRIMARY KEY,
                    subject TEXT NOT NULL,
                    duration_secs INTEGER NOT NULL,
                    completed_at TEXT NOT NULL
                );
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
        try:
            path = self._note_path_from_id(note.id)
            mtime_ns, file_size = _file_fingerprint(path)
        except ValueError:
            mtime_ns, file_size = (0, 0)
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
            conn.execute(
                """
                INSERT INTO notes_sync_state (note_id, mtime_ns, file_size)
                VALUES (?, ?, ?)
                ON CONFLICT(note_id) DO UPDATE SET
                    mtime_ns = excluded.mtime_ns,
                    file_size = excluded.file_size
                """,
                (note.id, mtime_ns, file_size),
            )

    def _remove_from_index(self, note_id: str) -> None:
        with self._connect() as conn:
            conn.execute("DELETE FROM notes_fts WHERE note_id = ?", (note_id,))
            conn.execute("DELETE FROM notes_sync_state WHERE note_id = ?", (note_id,))

    def sync_index_incremental(self) -> int:
        disk_entries: list[tuple[str, Path, int, int]] = []
        disk_ids: set[str] = set()
        for md_file in sorted(self.notes_dir.rglob("*.md")):
            if md_file.parent == self.notes_dir:
                continue
            rel = md_file.relative_to(self.notes_dir)
            if any(p.startswith(".") for p in rel.parts):
                continue
            subj = rel.parent.name if rel.parent != Path(".") else "Général"
            nid = f"{subj}/{md_file.stem}"
            mtime_ns, file_size = _file_fingerprint(md_file)
            disk_ids.add(nid)
            disk_entries.append((nid, md_file, mtime_ns, file_size))

        with self._connect() as conn:
            synced_rows = conn.execute(
                "SELECT note_id, mtime_ns, file_size FROM notes_sync_state"
            ).fetchall()
            synced_map = {r["note_id"]: (r["mtime_ns"], r["file_size"]) for r in synced_rows}

            fts_ids = {
                r["note_id"] for r in conn.execute("SELECT note_id FROM notes_fts").fetchall()
            }
            stale_ids = (fts_ids | set(synced_map.keys())) - disk_ids
            to_reindex = [
                e for e in disk_entries if synced_map.get(e[0]) != (e[2], e[3])
            ]

            for nid in stale_ids:
                conn.execute("DELETE FROM notes_fts WHERE note_id = ?", (nid,))
                conn.execute("DELETE FROM notes_sync_state WHERE note_id = ?", (nid,))

            for nid, md_file, mtime_ns, file_size in to_reindex:
                note = self._read_note_from_path(md_file)
                conn.execute("DELETE FROM notes_fts WHERE note_id = ?", (nid,))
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
                conn.execute(
                    """
                    INSERT INTO notes_sync_state (note_id, mtime_ns, file_size)
                    VALUES (?, ?, ?)
                    ON CONFLICT(note_id) DO UPDATE SET
                        mtime_ns = excluded.mtime_ns,
                        file_size = excluded.file_size
                    """,
                    (note.id, mtime_ns, file_size),
                )
        return len(disk_entries)

    def reindex_all(self) -> int:
        count = 0
        with self._connect() as conn:
            conn.execute("DELETE FROM notes_fts")
            conn.execute("DELETE FROM notes_sync_state")
            for md_file in sorted(self.notes_dir.rglob("*.md")):
                if md_file.parent == self.notes_dir:
                    continue
                rel = md_file.relative_to(self.notes_dir)
                if any(p.startswith(".") for p in rel.parts):
                    continue
                mtime_ns, file_size = _file_fingerprint(md_file)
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
                conn.execute(
                    "INSERT INTO notes_sync_state (note_id, mtime_ns, file_size) VALUES (?, ?, ?)",
                    (note.id, mtime_ns, file_size),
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

    # --- Drawing & Media Assets ---

    def save_asset_bytes(self, raw_bytes: bytes, ext: str = "png", prefix: str = "img") -> str:
        ts = datetime.now(timezone.utc).strftime("%Y%m%d-%H%M%S")
        clean_ext = ext.lower().lstrip(".")
        if clean_ext == "jpeg":
            clean_ext = "jpg"
        if clean_ext not in {"png", "jpg", "webp", "svg", "wav", "ogg", "mp3", "m4a", "webm"}:
            clean_ext = "png"
        safe_prefix = sanitize_segment(prefix, fallback="asset")
        filename = f"{safe_prefix}-{ts}-{uuid.uuid4().hex[:6]}.{clean_ext}"
        target = self.assets_dir / filename
        target.write_bytes(raw_bytes)
        return filename

    def save_drawing_png(self, png_bytes: bytes) -> str:
        return self.save_asset_bytes(png_bytes, ext="png", prefix="schema")

    def save_drawing_svg(self, svg_text: str) -> str:
        return self.save_asset_bytes(svg_text.encode("utf-8"), ext="svg", prefix="schema")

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
        if not re.fullmatch(
            r"[a-zA-Z0-9._-]+\.(png|jpg|jpeg|webp|svg|wav|ogg|mp3|m4a|webm)",
            filename,
            flags=re.IGNORECASE,
        ):
            return None
        candidate = (self.assets_dir / filename).resolve()
        if not str(candidate).startswith(str(self.assets_dir.resolve())):
            return None
        if not candidate.exists():
            return None
        return candidate

    # --- Wikilinks & Backlinks ---

    def resolve_wikilink(self, target: str) -> NoteMeta | None:
        key = target.strip().lower()
        if not key:
            return None
        for n in self.list_notes():
            slug = n.id.split("/", 1)[1].lower() if "/" in n.id else ""
            if n.id.lower() == key or n.title.strip().lower() == key or slug == key:
                return n
        return None

    def find_backlinks(self, note: NoteDetail) -> list[NoteMeta]:
        target_title = note.title.strip().lower()
        target_id = note.id.strip().lower()
        target_slug = note.id.split("/", 1)[1].strip().lower() if "/" in note.id else ""
        refs: list[NoteMeta] = []
        with self._connect() as conn:
            rows = conn.execute(
                """
                SELECT note_id, title, subject, tags, kind, updated_at, content
                FROM notes_fts
                WHERE content LIKE '%[[%' AND note_id != ?
                """,
                (note.id,),
            ).fetchall()
        for row in rows:
            links = extract_wikilinks(row["content"] or "")
            if any(
                lnk.lower() == target_title
                or lnk.lower() == target_id
                or (target_slug and lnk.lower() == target_slug)
                for lnk in links
            ):
                tags_list = [t for t in (row["tags"] or "").split() if t]
                kind_val = row["kind"] if row["kind"] in VALID_KINDS else "cours"
                refs.append(
                    NoteMeta(
                        id=row["note_id"],
                        title=row["title"],
                        subject=row["subject"],
                        tags=tags_list,
                        kind=kind_val,
                        created_at=row["updated_at"],
                        updated_at=row["updated_at"],
                        excerpt=make_excerpt(row["content"] or "", 160),
                    )
                )
        return refs

    # --- Subject Rename ---

    def rename_subject(self, old_name: str, new_name: str) -> list[tuple[str, str]]:
        safe_old = sanitize_segment(old_name, fallback="")
        safe_new = sanitize_segment(new_name, fallback="")
        if not safe_old or not safe_new or safe_old == safe_new:
            return []
        old_dir = self.notes_dir / safe_old
        if not old_dir.is_dir():
            raise ValueError("Matière introuvable.")
        new_dir = self.notes_dir / safe_new
        if new_dir.exists():
            raise ValueError(f"La matière « {safe_new} » existe déjà.")
        old_dir.rename(new_dir)
        moved: list[tuple[str, str]] = []
        for md_file in sorted(new_dir.glob("*.md")):
            old_id = f"{safe_old}/{md_file.stem}"
            new_id = f"{safe_new}/{md_file.stem}"
            detail = self._read_note_from_path(md_file)
            meta = {
                "title": detail.title,
                "subject": safe_new,
                "tags": detail.tags,
                "kind": detail.kind,
                "created_at": detail.created_at,
                "updated_at": now_iso(),
            }
            md_file.write_text(dump_markdown_file(meta, detail.content), encoding="utf-8")
            moved.append((old_id, new_id))
        self.reindex_all()
        return moved

    # --- Trash (30 days retention) ---

    def move_note_to_trash(self, note_id: str) -> TrashItem | None:
        try:
            path = self._note_path_from_id(note_id)
        except ValueError:
            return None
        if not path.exists():
            return None
        detail = self._read_note_from_path(path)
        self.trash_dir.mkdir(parents=True, exist_ok=True)
        tid = uuid.uuid4().hex[:12]
        trash_rel = f"{tid}_{path.stem}.md"
        dest = self.trash_dir / trash_rel
        shutil.move(str(path), str(dest))
        self._remove_from_index(note_id)
        deleted_at = now_iso()
        with self._connect() as conn:
            conn.execute(
                """
                INSERT INTO trash_items (id, item_type, original_id, title, subject, trash_path, deleted_at)
                VALUES (?, 'note', ?, ?, ?, ?, ?)
                """,
                (tid, note_id, detail.title, detail.subject, trash_rel, deleted_at),
            )
        return TrashItem(
            id=tid,
            item_type="note",
            original_id=note_id,
            title=detail.title,
            subject=detail.subject,
            trash_path=trash_rel,
            deleted_at=deleted_at,
        )

    def move_subject_to_trash(self, subject: str) -> TrashItem | None:
        safe_sub = sanitize_segment(subject, fallback="")
        if not safe_sub:
            return None
        sub_dir = self.notes_dir / safe_sub
        if not sub_dir.is_dir():
            return None
        self.trash_dir.mkdir(parents=True, exist_ok=True)
        tid = uuid.uuid4().hex[:12]
        trash_rel = f"{tid}_{safe_sub}"
        dest = self.trash_dir / trash_rel
        shutil.move(str(sub_dir), str(dest))
        self.reindex_all()
        deleted_at = now_iso()
        with self._connect() as conn:
            conn.execute(
                """
                INSERT INTO trash_items (id, item_type, original_id, title, subject, trash_path, deleted_at)
                VALUES (?, 'subject', ?, ?, ?, ?, ?)
                """,
                (tid, safe_sub, safe_sub, safe_sub, trash_rel, deleted_at),
            )
        return TrashItem(
            id=tid,
            item_type="subject",
            original_id=safe_sub,
            title=safe_sub,
            subject=safe_sub,
            trash_path=trash_rel,
            deleted_at=deleted_at,
        )

    def list_trash(self) -> list[TrashItem]:
        with self._connect() as conn:
            rows = conn.execute(
                "SELECT id, item_type, original_id, title, subject, trash_path, deleted_at FROM trash_items ORDER BY deleted_at DESC"
            ).fetchall()
        return [
            TrashItem(
                id=r["id"],
                item_type=r["item_type"],
                original_id=r["original_id"],
                title=r["title"],
                subject=r["subject"],
                trash_path=r["trash_path"],
                deleted_at=r["deleted_at"],
            )
            for r in rows
        ]

    def restore_trash_item(self, trash_id: str) -> str | None:
        with self._connect() as conn:
            row = conn.execute(
                "SELECT id, item_type, original_id, title, subject, trash_path, deleted_at FROM trash_items WHERE id = ?",
                (trash_id,),
            ).fetchone()
        if not row:
            return None
        src = self.trash_dir / row["trash_path"]
        if not src.exists():
            with self._connect() as conn:
                conn.execute("DELETE FROM trash_items WHERE id = ?", (trash_id,))
            return None

        if row["item_type"] == "subject":
            safe_sub = sanitize_segment(row["subject"], fallback="Restaure")
            target_sub = safe_sub
            c = 2
            while (self.notes_dir / target_sub).exists():
                target_sub = f"{safe_sub}-{c}"
                c += 1
            shutil.move(str(src), str(self.notes_dir / target_sub))
            self.reindex_all()
            restored_id = target_sub
        else:
            safe_sub = sanitize_segment(row["subject"], fallback="Général")
            sub_dir = self.notes_dir / safe_sub
            sub_dir.mkdir(parents=True, exist_ok=True)
            orig_id = row["original_id"]
            orig_slug = (
                sanitize_segment(orig_id.split("/", 1)[1], fallback="note")
                if "/" in orig_id
                else slugify_filename(row["title"])
            )
            slug = orig_slug
            c = 2
            while (sub_dir / f"{slug}.md").exists():
                slug = f"{orig_slug}-{c}"
                c += 1
            dest = sub_dir / f"{slug}.md"
            shutil.move(str(src), str(dest))
            note = self._read_note_from_path(dest)
            self._index_note(note)
            restored_id = note.id

        with self._connect() as conn:
            conn.execute("DELETE FROM trash_items WHERE id = ?", (trash_id,))
        return restored_id

    def purge_trash_item(self, trash_id: str) -> bool:
        with self._connect() as conn:
            row = conn.execute(
                "SELECT trash_path FROM trash_items WHERE id = ?", (trash_id,)
            ).fetchone()
            if not row:
                return False
            p = self.trash_dir / row["trash_path"]
            if p.is_dir():
                shutil.rmtree(p, ignore_errors=True)
            elif p.is_file():
                p.unlink(missing_ok=True)
            conn.execute("DELETE FROM trash_items WHERE id = ?", (trash_id,))
        return True

    def empty_trash(self) -> int:
        items = self.list_trash()
        count = 0
        for item in items:
            if self.purge_trash_item(item.id):
                count += 1
        return count

    def purge_expired_trash(self, max_days: int = 30) -> int:
        cutoff = datetime.now(timezone.utc) - timedelta(days=max_days)
        purged = 0
        for item in self.list_trash():
            try:
                dt = datetime.fromisoformat(item.deleted_at)
                if dt.tzinfo is None:
                    dt = dt.replace(tzinfo=timezone.utc)
                if dt < cutoff and self.purge_trash_item(item.id):
                    purged += 1
            except ValueError:
                continue
        return purged

    # --- SRS SM-2 & Study Sessions ---

    def get_srs_card(self, deck_id: str, card_index: int) -> SrsCardState | None:
        with self._connect() as conn:
            row = conn.execute(
                """
                SELECT deck_id, card_index, repetitions, interval_days, ease_factor, due_date, last_reviewed, total_reviews, total_correct
                FROM srs_cards WHERE deck_id = ? AND card_index = ?
                """,
                (deck_id, card_index),
            ).fetchone()
        if not row:
            return None
        return SrsCardState(**dict(row))

    def upsert_srs_card(self, st: SrsCardState) -> None:
        with self._connect() as conn:
            conn.execute(
                """
                INSERT INTO srs_cards (deck_id, card_index, repetitions, interval_days, ease_factor, due_date, last_reviewed, total_reviews, total_correct)
                VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(deck_id, card_index) DO UPDATE SET
                    repetitions = excluded.repetitions,
                    interval_days = excluded.interval_days,
                    ease_factor = excluded.ease_factor,
                    due_date = excluded.due_date,
                    last_reviewed = excluded.last_reviewed,
                    total_reviews = excluded.total_reviews,
                    total_correct = excluded.total_correct
                """,
                (
                    st.deck_id,
                    st.card_index,
                    st.repetitions,
                    st.interval_days,
                    st.ease_factor,
                    st.due_date,
                    st.last_reviewed,
                    st.total_reviews,
                    st.total_correct,
                ),
            )

    def load_all_srs_cards(self) -> dict[tuple[str, int], SrsCardState]:
        with self._connect() as conn:
            rows = conn.execute(
                "SELECT deck_id, card_index, repetitions, interval_days, ease_factor, due_date, last_reviewed, total_reviews, total_correct FROM srs_cards"
            ).fetchall()
        return {(r["deck_id"], int(r["card_index"])): SrsCardState(**dict(r)) for r in rows}

    def count_due_cards_by_deck(self, decks: list[RevisionDeck] | None = None) -> tuple[int, dict[str, int]]:
        if decks is None:
            decks = self.list_decks()
        today_str = datetime.now(timezone.utc).date().isoformat()
        srs_map = self.load_all_srs_cards()
        total = 0
        per_deck: dict[str, int] = {}
        for deck in decks:
            due = 0
            for idx in range(len(deck.items)):
                st = srs_map.get((deck.id, idx))
                if st is None or st.due_date <= today_str:
                    due += 1
            total += due
            per_deck[deck.id] = due
        return total, per_deck

    def record_study_session(self, subject: str, duration_secs: int) -> None:
        safe_sub = sanitize_segment(subject, fallback="Général")
        with self._connect() as conn:
            conn.execute(
                "INSERT INTO study_sessions (id, subject, duration_secs, completed_at) VALUES (?, ?, ?, ?)",
                (uuid.uuid4().hex, safe_sub, int(duration_secs), now_iso()),
            )

    def compute_subject_progress(self) -> list[SubjectProgress]:
        subjects = self.list_subjects()
        decks = self.list_decks()
        srs_map = self.load_all_srs_cards()
        today_str = datetime.now(timezone.utc).date().isoformat()

        with self._connect() as conn:
            rows = conn.execute(
                "SELECT lower(subject) AS s_low, COALESCE(SUM(duration_secs), 0) AS total_secs FROM study_sessions GROUP BY lower(subject)"
            ).fetchall()
        focus_by_sub = {r["s_low"]: max(0, int(r["total_secs"])) for r in rows}

        out: list[SubjectProgress] = []
        for sub in subjects:
            focus_secs = focus_by_sub.get(sub.name.lower(), 0)
            focus_minutes = focus_secs // 60
            total_cards = 0
            due_cards = 0
            reviews_sum = 0
            correct_sum = 0

            for d in decks:
                if d.subject.lower() != sub.name.lower():
                    continue
                total_cards += len(d.items)
                for idx in range(len(d.items)):
                    srs = srs_map.get((d.id, idx))
                    if srs is not None:
                        reviews_sum += srs.total_reviews
                        correct_sum += srs.total_correct
                        if srs.due_date <= today_str:
                            due_cards += 1
                    else:
                        due_cards += 1

            mastery_pct = min(100, (correct_sum * 100) // reviews_sum) if reviews_sum > 0 else 0
            if total_cards > 0:
                cards_up_to_date = ((total_cards - due_cards) * 100) // total_cards
            elif sub.note_count > 0:
                cards_up_to_date = 40
            else:
                cards_up_to_date = 0
            focus_score = min(100, focus_minutes * 2)
            readiness_pct = min(100, (mastery_pct * 5 + cards_up_to_date * 3 + focus_score * 2) // 10)
            out.append(
                SubjectProgress(
                    subject=sub.name,
                    note_count=sub.note_count,
                    focus_minutes=focus_minutes,
                    total_cards=total_cards,
                    due_cards=due_cards,
                    mastery_pct=mastery_pct,
                    readiness_pct=readiness_pct,
                )
            )
        return out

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
