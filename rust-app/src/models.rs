use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Type pédagogique d'une note.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NoteKind {
    #[default]
    Cours,
    Fiche,
    Exercices,
    Autre,
}

impl NoteKind {
    /// Retourne la représentation canonique en minuscules compatible avec le backend Python.
    pub fn as_str(&self) -> &'static str {
        match self {
            NoteKind::Cours => "cours",
            NoteKind::Fiche => "fiche",
            NoteKind::Exercices => "exercices",
            NoteKind::Autre => "autre",
        }
    }

    /// Parse une chaîne en `NoteKind` avec repli sur `NoteKind::Cours` si invalide.
    pub fn from_str_lossy(value: &str) -> Self {
        match value.trim().to_lowercase().as_str() {
            "cours" => NoteKind::Cours,
            "fiche" => NoteKind::Fiche,
            "exercices" => NoteKind::Exercices,
            "autre" => NoteKind::Autre,
            _ => NoteKind::Cours,
        }
    }
}

impl fmt::Display for NoteKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for NoteKind {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_lowercase().as_str() {
            "cours" => Ok(NoteKind::Cours),
            "fiche" => Ok(NoteKind::Fiche),
            "exercices" => Ok(NoteKind::Exercices),
            "autre" => Ok(NoteKind::Autre),
            other => Err(format!("Type de note inconnu : '{other}'")),
        }
    }
}

/// Actions possibles dans l'Atelier Prompt Gemini.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptAction {
    Structure,
    Summary,
    Explain,
    Flashcards,
    Qcm,
    Question,
    ConvertDoc,
}

impl PromptAction {
    pub fn as_str(&self) -> &'static str {
        match self {
            PromptAction::Structure => "structure",
            PromptAction::Summary => "summary",
            PromptAction::Explain => "explain",
            PromptAction::Flashcards => "flashcards",
            PromptAction::Qcm => "qcm",
            PromptAction::Question => "question",
            PromptAction::ConvertDoc => "convert_doc",
        }
    }
}

impl fmt::Display for PromptAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Niveau de détail attendu dans la réponse générée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DetailLevel {
    Concis,
    #[default]
    Standard,
    Approfondi,
}

impl DetailLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            DetailLevel::Concis => "concis",
            DetailLevel::Standard => "standard",
            DetailLevel::Approfondi => "approfondi",
        }
    }
}

impl fmt::Display for DetailLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Type d'un deck de révision importé depuis Gemini.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeckType {
    Flashcards,
    Qcm,
}

impl DeckType {
    pub fn as_str(&self) -> &'static str {
        match self {
            DeckType::Flashcards => "flashcards",
            DeckType::Qcm => "qcm",
        }
    }
}

impl fmt::Display for DeckType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for DeckType {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_lowercase().as_str() {
            "flashcards" => Ok(DeckType::Flashcards),
            "qcm" => Ok(DeckType::Qcm),
            other => Err(format!("Type de deck inconnu : '{other}'")),
        }
    }
}

/// Métadonnées d'une note (liste / navigation).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteMeta {
    pub id: String,
    pub title: String,
    pub subject: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub kind: NoteKind,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub excerpt: String,
}

/// Note complète incluant le contenu Markdown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteDetail {
    pub id: String,
    pub title: String,
    pub subject: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub kind: NoteKind,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub excerpt: String,
    #[serde(default)]
    pub content: String,
}

impl NoteDetail {
    /// Extrait les métadonnées sans le corps Markdown complet.
    pub fn to_meta(&self) -> NoteMeta {
        NoteMeta {
            id: self.id.clone(),
            title: self.title.clone(),
            subject: self.subject.clone(),
            tags: self.tags.clone(),
            kind: self.kind,
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
            excerpt: self.excerpt.clone(),
        }
    }
}

impl From<&NoteDetail> for NoteMeta {
    fn from(note: &NoteDetail) -> Self {
        note.to_meta()
    }
}

/// Charge utile de création d'une note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoteCreate {
    pub title: String,
    pub subject: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub kind: NoteKind,
}

/// Charge utile de mise à jour partielle d'une note.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoteUpdate {
    pub title: Option<String>,
    pub subject: Option<String>,
    pub content: Option<String>,
    pub tags: Option<Vec<String>>,
    pub kind: Option<NoteKind>,
}

/// Résumé d'une matière (dossier dans `data/notes/`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubjectSummary {
    pub name: String,
    pub note_count: usize,
}

/// Résultat d'une recherche plein texte SQLite FTS5.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub id: String,
    pub title: String,
    pub subject: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub kind: NoteKind,
    pub updated_at: String,
    #[serde(default)]
    pub snippet: String,
}

/// Paramètres de génération d'un prompt structuré pour Gemini 4 Hydrogen (Low).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PromptRequest {
    pub note_ids: Vec<String>,
    pub selected_text: String,
    pub selected_source_title: String,
    pub actions: Vec<PromptAction>,
    pub custom_question: String,
    pub detail_level: DetailLevel,
    pub study_level: String,
    pub strict_course_only: bool,
    pub flashcards_count: usize,
    pub qcm_count: usize,
    pub base_prompt: String,
}

impl Default for PromptRequest {
    fn default() -> Self {
        Self {
            note_ids: Vec::new(),
            selected_text: String::new(),
            selected_source_title: String::new(),
            actions: Vec::new(),
            custom_question: String::new(),
            detail_level: DetailLevel::Standard,
            study_level: "BUT / Licence".to_string(),
            strict_course_only: false,
            flashcards_count: 8,
            qcm_count: 6,
            base_prompt: String::new(),
        }
    }
}

/// Informations sur une source injectée dans le prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptSourceInfo {
    pub id: String,
    pub title: String,
    pub subject: String,
    pub chars: usize,
}

/// Résultat d'un prompt généré prêt à être copié.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptResponse {
    pub prompt: String,
    pub char_count: usize,
    pub estimated_tokens: usize,
    pub sources: Vec<PromptSourceInfo>,
}

/// Carte mémoire (recto / verso).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlashcardItem {
    pub front: String,
    pub back: String,
}

/// Question à choix multiples (QCM).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuizItem {
    pub question: String,
    pub choices: Vec<String>,
    #[serde(default)]
    pub answer_index: usize,
    #[serde(default)]
    pub explanation: String,
}

/// Deck de révision sauvegardé dans SQLite (`revision_decks`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionDeck {
    pub id: String,
    pub title: String,
    pub subject: String,
    pub deck_type: DeckType,
    #[serde(default)]
    pub source_note_ids: Vec<String>,
    #[serde(default)]
    pub items: Vec<serde_json::Value>,
    pub created_at: String,
}

/// Préférences persistantes de l'application (`data/settings.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: String,
    pub view_mode: String,
    pub sidebar_collapsed: bool,
    pub collapsed_subjects: Vec<String>,
    pub last_note_id: Option<String>,
    pub grammar_lang: String,
    pub symbol_mode: String,
    pub symbol_cat: String,
    pub ai_detail: DetailLevel,
    pub ai_level: String,
    pub ai_strict_only: bool,
    pub convert_fidelity: String,
    pub draw_color: String,
    pub draw_width: u32,
    pub draw_grid: bool,
    pub show_outline: bool,
    pub focus_mode: bool,
    pub pomodoro_sessions: u32,
    pub pinned_note_ids: Vec<String>,
    pub open_tab_ids: Vec<String>,
    pub export_dir: Option<String>,
    pub sync_dir: Option<String>,
    pub editor_font_size: u32,
    pub reading_width: u32,
    pub high_contrast: bool,
    pub dyslexia_mode: bool,
    pub gemini_prompt_preset: String,
    pub gemini_base_prompt: String,
    pub pomodoro_work_mins: u32,
    pub pomodoro_break_mins: u32,
    pub default_flashcards_count: u32,
    pub default_qcm_count: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "light".to_string(),
            view_mode: "split".to_string(),
            sidebar_collapsed: false,
            collapsed_subjects: Vec::new(),
            last_note_id: None,
            grammar_lang: "fr".to_string(),
            symbol_mode: "unicode".to_string(),
            symbol_cat: "logique".to_string(),
            ai_detail: DetailLevel::Standard,
            ai_level: "BUT / Licence".to_string(),
            ai_strict_only: false,
            convert_fidelity: "exact".to_string(),
            draw_color: "#2f2f2f".to_string(),
            draw_width: 4,
            draw_grid: true,
            show_outline: false,
            focus_mode: false,
            pomodoro_sessions: 0,
            pinned_note_ids: Vec::new(),
            open_tab_ids: Vec::new(),
            export_dir: None,
            sync_dir: None,
            editor_font_size: 14,
            reading_width: 820,
            high_contrast: false,
            dyslexia_mode: false,
            gemini_prompt_preset: "examen".to_string(),
            gemini_base_prompt: String::new(),
            pomodoro_work_mins: 25,
            pomodoro_break_mins: 5,
            default_flashcards_count: 8,
            default_qcm_count: 6,
        }
    }
}

/// Élément déplacé dans la corbeille locale (`data/trash/`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrashItem {
    pub id: String,
    pub item_type: String, // "note" | "subject"
    pub original_id: String,
    pub title: String,
    pub subject: String,
    pub trash_path: String,
    pub deleted_at: String,
}

/// État SM-2 d'une carte de révision (flashcard ou question QCM).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SrsCardState {
    pub deck_id: String,
    pub card_index: usize,
    pub repetitions: u32,
    pub interval_days: u32,
    pub ease_factor: f64,
    pub due_date: String,
    pub last_reviewed: String,
    pub total_reviews: u32,
    pub total_correct: u32,
}

/// Statistiques de progression et préparation par matière.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubjectProgress {
    pub subject: String,
    pub note_count: usize,
    pub focus_minutes: u32,
    pub total_cards: usize,
    pub due_cards: usize,
    pub mastery_pct: u32,
    pub readiness_pct: u32,
}

/// Anomalie orthographique ou grammaticale détectée par LanguageTool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrammarMatch {
    pub offset: usize,
    pub length: usize,
    pub original: String,
    pub message: String,
    #[serde(default)]
    pub short_message: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub replacements: Vec<String>,
}

/// Résultat d'une vérification orthographique / grammaticale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GrammarCheckResult {
    pub language: String,
    pub matches: Vec<GrammarMatch>,
    pub offline: bool,
    pub error: Option<String>,
}
