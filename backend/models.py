from typing import Literal
from pydantic import BaseModel, Field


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
    flashcards_count: int = Field(default=8, ge=3, le=30)
    qcm_count: int = Field(default=6, ge=3, le=20)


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
    theme: Literal["light", "dark"] = "light"
    view_mode: Literal["edit", "split", "preview"] = "edit"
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
