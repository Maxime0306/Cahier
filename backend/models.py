from typing import Literal
from pydantic import BaseModel, ConfigDict, Field


NoteKind = Literal["cours", "fiche", "exercices", "autre"]
PromptAction = Literal["structure", "summary", "explain", "flashcards", "qcm", "question", "convert_doc"]
DetailLevel = Literal["concis", "standard", "approfondi"]
DeckType = Literal["flashcards", "qcm"]


class NoteMeta(BaseModel):
    id: str
    title: str
    subject: str
    tags: list[str] = Field(default_factory=list)
    kind: NoteKind = "cours"
    created_at: str
    updated_at: str
    excerpt: str = ""


class NoteDetail(NoteMeta):
    content: str = ""


class NoteCreate(BaseModel):
    title: str = Field(..., min_length=1, max_length=160)
    subject: str = Field(..., min_length=1, max_length=80)
    content: str = ""
    tags: list[str] = Field(default_factory=list)
    kind: NoteKind = "cours"


class NoteUpdate(BaseModel):
    title: str | None = Field(default=None, min_length=1, max_length=160)
    subject: str | None = Field(default=None, min_length=1, max_length=80)
    content: str | None = None
    tags: list[str] | None = None
    kind: NoteKind | None = None


class SubjectCreate(BaseModel):
    name: str = Field(..., min_length=1, max_length=80)


class SubjectSummary(BaseModel):
    name: str
    note_count: int


class SearchResult(BaseModel):
    id: str
    title: str
    subject: str
    tags: list[str]
    kind: NoteKind
    updated_at: str
    snippet: str


class PromptRequest(BaseModel):
    note_ids: list[str] = Field(default_factory=list)
    selected_text: str = ""
    selected_source_title: str = ""
    actions: list[PromptAction] = Field(default_factory=list)
    custom_question: str = ""
    detail_level: DetailLevel = "standard"
    study_level: str = "BUT / Licence"
    strict_course_only: bool = False
    flashcards_count: int = Field(default=8, ge=1, le=50)
    qcm_count: int = Field(default=6, ge=1, le=50)
    base_prompt: str = ""


class PromptSourceInfo(BaseModel):
    id: str
    title: str
    subject: str
    chars: int


class PromptResponse(BaseModel):
    prompt: str
    char_count: int
    estimated_tokens: int
    sources: list[PromptSourceInfo]


class FlashcardItem(BaseModel):
    front: str
    back: str


class QuizItem(BaseModel):
    question: str
    choices: list[str]
    answer_index: int
    explanation: str = ""


class RevisionDeck(BaseModel):
    id: str
    title: str
    subject: str
    deck_type: DeckType
    source_note_ids: list[str] = Field(default_factory=list)
    items: list[dict]
    created_at: str


class ImportResponseRequest(BaseModel):
    raw_text: str = Field(..., min_length=1)
    title: str = Field(default="", max_length=160)
    subject: str = Field(default="Général", max_length=80)
    source_note_ids: list[str] = Field(default_factory=list)
    mode: Literal["auto_revision", "new_note"] = "auto_revision"
    kind: NoteKind = "fiche"


class GrammarCheckRequest(BaseModel):
    text: str = Field(..., min_length=1)
    language: Literal["fr", "en"] = "fr"


class DrawingUploadRequest(BaseModel):
    data_url: str = Field(..., min_length=20)
    label: str = Field(default="Schéma", max_length=80)


class AppSettings(BaseModel):
    model_config = ConfigDict(extra="ignore")

    theme: Literal["light", "dark", "color"] = "light"
    view_mode: Literal["edit", "split", "preview"] = "split"
    sidebar_collapsed: bool = False
    collapsed_subjects: list[str] = Field(default_factory=list)
    last_note_id: str | None = None
    grammar_lang: Literal["fr", "en"] = "fr"
    symbol_mode: Literal["unicode", "latex"] = "unicode"
    symbol_cat: str = "logique"
    ai_detail: DetailLevel = "standard"
    ai_level: str = "BUT / Licence"
    ai_strict_only: bool = False
    convert_fidelity: Literal["exact", "clean"] = "exact"
    draw_color: str = "#2f2f2f"
    draw_width: int = Field(default=4, ge=1, le=24)
    draw_grid: bool = True
    show_outline: bool = False
    focus_mode: bool = False
    pomodoro_sessions: int = 0
    pinned_note_ids: list[str] = Field(default_factory=list)
    open_tab_ids: list[str] = Field(default_factory=list)
    export_dir: str | None = None
    sync_dir: str | None = None
    editor_font_size: int = Field(default=14, ge=10, le=28)
    reading_width: int = Field(default=820, ge=480, le=1400)
    high_contrast: bool = False
    dyslexia_mode: bool = False
    gemini_prompt_preset: str = "examen"
    gemini_base_prompt: str = ""
    pomodoro_work_mins: int = Field(default=25, ge=1, le=120)
    pomodoro_break_mins: int = Field(default=5, ge=1, le=60)
    default_flashcards_count: int = Field(default=8, ge=1, le=50)
    default_qcm_count: int = Field(default=6, ge=1, le=50)


class SubjectRenameRequest(BaseModel):
    new_name: str = Field(..., min_length=1, max_length=80)


class TrashItem(BaseModel):
    id: str
    item_type: Literal["note", "subject"]
    original_id: str
    title: str
    subject: str
    trash_path: str
    deleted_at: str


class SrsCardState(BaseModel):
    deck_id: str
    card_index: int
    repetitions: int
    interval_days: int
    ease_factor: float
    due_date: str
    last_reviewed: str
    total_reviews: int
    total_correct: int


class SrsReviewRequest(BaseModel):
    deck_id: str
    card_index: int = Field(..., ge=0)
    quality: int = Field(..., ge=0, le=5)


class StudySessionRequest(BaseModel):
    subject: str = "Général"
    duration_secs: int = Field(..., ge=1)


class SubjectProgress(BaseModel):
    subject: str
    note_count: int
    focus_minutes: int
    total_cards: int
    due_cards: int
    mastery_pct: int
    readiness_pct: int


class WikilinkItem(BaseModel):
    id: str
    title: str
    subject: str
    exists: bool


class NoteLinksResponse(BaseModel):
    outgoing: list[WikilinkItem] = Field(default_factory=list)
    backlinks: list[NoteMeta] = Field(default_factory=list)


class AssetUploadRequest(BaseModel):
    filename: str = "asset.png"
    data_b64: str = Field(..., min_length=1)
    prefix: str = "img"


class DocumentImportRequest(BaseModel):
    filename: str
    data_b64: str = Field(..., min_length=1)
    subject: str = "Général"
    title: str = ""


class ZipImportRequest(BaseModel):
    data_b64: str = Field(..., min_length=1)


class SchemasPdfRequest(BaseModel):
    note_ids: list[str] = Field(default_factory=list)
    title: str = "Cours avec schémas"
