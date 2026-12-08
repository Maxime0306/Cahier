use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, UNIX_EPOCH};

use chrono::{DateTime, Duration as ChronoDuration, NaiveDate, SecondsFormat, Utc};
use regex::Regex;
use rusqlite::{params, Connection};
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

use crate::models::{
    AppSettings, DeckType, NoteCreate, NoteDetail, NoteKind, NoteMeta, NoteUpdate, RevisionDeck,
    SearchResult, SrsCardState, SubjectProgress, SubjectSummary, TrashItem,
};

fn sanitize_invalid_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"[<>:"/\\|?*\x00-\x1f]"#).expect("valid sanitize regex"))
}

fn whitespace_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").expect("valid whitespace regex"))
}

fn slug_sep_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[^a-zA-Z0-9_-]+").expect("valid slug regex"))
}

fn excerpt_code_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)```.*?```").expect("valid excerpt code regex"))
}

fn excerpt_md_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"[#*_>`~\-\[\]()]").expect("valid excerpt md regex"))
}

fn word_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\w+").expect("valid word regex"))
}

fn asset_filename_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^[a-zA-Z0-9._-]+\.(?i:png|jpg|jpeg|webp|svg|wav|ogg|mp3|m4a|webm)$")
            .expect("valid asset regex")
    })
}

fn wikilink_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[\[([^\[\]]+?)\]\]").expect("valid wikilink regex"))
}

/// Extrait la liste dédupliquée des liens internes `[[Nom du cours]]` présents dans un texte Markdown.
pub fn extract_wikilinks(content: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for cap in wikilink_re().captures_iter(content) {
        let raw = cap.get(1).map_or("", |m| m.as_str()).trim();
        let target = raw.split('|').next().unwrap_or("").trim();
        if !target.is_empty() && seen.insert(target.to_lowercase()) {
            links.push(target.to_string());
        }
    }
    links
}

/// Retourne l'horodatage UTC courant au format ISO-8601 sans microsecondes (`+00:00`).
pub fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, false)
}

/// Nettoie un segment de chemin (nom de matière, etc.) contre le path traversal et les caractères interdits.
pub fn sanitize_segment(name: &str, fallback: &str) -> String {
    let trimmed = name.trim();
    let replaced = sanitize_invalid_re().replace_all(trimmed, "-");
    let collapsed = whitespace_re().replace_all(&replaced, " ");
    let cleaned = collapsed.trim_matches(|c| c == ' ' || c == '.');
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return fallback.to_string();
    }
    cleaned.chars().take(80).collect()
}

/// Normalise les caractères accentués/diacritiques vers l'ASCII pour la génération de noms de fichiers.
fn strip_diacritics_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        // Ignorer les diacritiques combinants Unicode (U+0300..U+036F)
        if ('\u{0300}'..='\u{036F}').contains(&ch) {
            continue;
        }
        let mapped = match ch {
            'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => Some('A'),
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => Some('a'),
            'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' => Some('C'),
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => Some('c'),
            'Ď' | 'Đ' => Some('D'),
            'ď' | 'đ' => Some('d'),
            'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => Some('E'),
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => Some('e'),
            'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' => Some('G'),
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => Some('g'),
            'Ĥ' | 'Ħ' => Some('H'),
            'ĥ' | 'ħ' => Some('h'),
            'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' => Some('I'),
            'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => Some('i'),
            'Ĵ' => Some('J'),
            'ĵ' => Some('j'),
            'Ķ' => Some('K'),
            'ķ' => Some('k'),
            'Ĺ' | 'Ļ' | 'Ľ' | 'Ŀ' | 'Ł' => Some('L'),
            'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => Some('l'),
            'Ñ' | 'Ń' | 'Ņ' | 'Ň' => Some('N'),
            'ñ' | 'ń' | 'ņ' | 'ň' => Some('n'),
            'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ō' | 'Ŏ' | 'Ő' => Some('O'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ō' | 'ŏ' | 'ő' => Some('o'),
            'Ŕ' | 'Ŗ' | 'Ř' => Some('R'),
            'ŕ' | 'ŗ' | 'ř' => Some('r'),
            'Ś' | 'Ŝ' | 'Ş' | 'Š' => Some('S'),
            'ś' | 'ŝ' | 'ş' | 'š' => Some('s'),
            'Ţ' | 'Ť' | 'Ŧ' => Some('T'),
            'ţ' | 'ť' | 'ŧ' => Some('t'),
            'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' => Some('U'),
            'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => Some('u'),
            'Ŵ' => Some('W'),
            'ŵ' => Some('w'),
            'Ý' | 'Ŷ' | 'Ÿ' => Some('Y'),
            'ý' | 'ÿ' | 'ŷ' => Some('y'),
            'Ź' | 'Ż' | 'Ž' => Some('Z'),
            'ź' | 'ż' | 'ž' => Some('z'),
            _ if ch.is_ascii() => Some(ch),
            _ => None,
        };
        if let Some(c) = mapped {
            out.push(c);
        }
    }
    out
}

/// Transforme un titre de note en nom de fichier sûr sans accents (`slug`).
pub fn slugify_filename(title: &str) -> String {
    let ascii = strip_diacritics_ascii(title);
    let slug = slug_sep_re()
        .replace_all(&ascii, "-")
        .trim_matches('-')
        .to_lowercase();
    let truncated: String = slug.chars().take(80).collect();
    if truncated.is_empty() {
        "note".to_string()
    } else {
        truncated
    }
}

/// Génère un court extrait textuel nettoyé du Markdown.
pub fn make_excerpt(content: &str, max_len: usize) -> String {
    let without_code = excerpt_code_re().replace_all(content, " ");
    let without_md = excerpt_md_re().replace_all(&without_code, " ");
    let collapsed = whitespace_re().replace_all(&without_md, " ");
    let trimmed = collapsed.trim();
    if max_len == 0 {
        return String::new();
    }
    if trimmed.chars().count() <= max_len {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(max_len.saturating_sub(1)).collect();
    format!("{}…", prefix.trim_end())
}

fn deserialize_opt_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<serde_yaml::Value>::deserialize(deserializer)?;
    Ok(match val {
        None | Some(serde_yaml::Value::Null) => None,
        Some(serde_yaml::Value::String(s)) => Some(s),
        Some(serde_yaml::Value::Number(n)) => Some(n.to_string()),
        Some(serde_yaml::Value::Bool(b)) => Some(b.to_string()),
        Some(_) => None,
    })
}

fn deserialize_tags<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let val = Option::<serde_yaml::Value>::deserialize(deserializer)?;
    let tags = match val {
        Some(serde_yaml::Value::String(s)) => s
            .split(',')
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect(),
        Some(serde_yaml::Value::Sequence(seq)) => seq
            .into_iter()
            .filter_map(|item| match item {
                serde_yaml::Value::String(s) => Some(s),
                serde_yaml::Value::Number(n) => Some(n.to_string()),
                serde_yaml::Value::Bool(b) => Some(b.to_string()),
                _ => None,
            })
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect(),
        _ => Vec::new(),
    };
    Ok(tags)
}

/// Représentation désérialisée du frontmatter YAML d'un fichier `.md`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NoteFrontmatter {
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub title: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub subject: Option<String>,
    #[serde(deserialize_with = "deserialize_tags")]
    pub tags: Vec<String>,
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub kind: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub created_at: Option<String>,
    #[serde(deserialize_with = "deserialize_opt_string")]
    pub updated_at: Option<String>,
}

#[derive(Debug, Serialize)]
struct NoteFrontmatterDump<'a> {
    title: &'a str,
    subject: &'a str,
    tags: &'a [String],
    kind: &'a str,
    created_at: &'a str,
    updated_at: &'a str,
}

/// Extrait le frontmatter YAML (`--- ... ---`) et le corps Markdown d'une note.
pub fn parse_markdown_file(raw: &str) -> (NoteFrontmatter, String) {
    let after_opening = raw
        .strip_prefix("---\r\n")
        .or_else(|| raw.strip_prefix("---\n"));

    if let Some(rest) = after_opening {
        let mut offset = 0usize;
        for line in rest.split_inclusive('\n') {
            let trimmed_line = line.trim_end_matches(['\r', '\n']);
            if trimmed_line.starts_with("---") && trimmed_line[3..].trim().is_empty() {
                let meta_raw = &rest[..offset];
                let body = rest[offset + line.len()..].trim_start_matches(['\r', '\n']);
                let meta = serde_yaml::from_str::<NoteFrontmatter>(meta_raw).unwrap_or_default();
                return (meta, body.to_string());
            }
            offset += line.len();
        }
    }

    (NoteFrontmatter::default(), raw.to_string())
}

/// Sérialise les métadonnées YAML et le corps Markdown au format compatible avec Python.
pub fn dump_markdown_file(
    title: &str,
    subject: &str,
    tags: &[String],
    kind: NoteKind,
    created_at: &str,
    updated_at: &str,
    content: &str,
) -> Result<String, String> {
    let meta = NoteFrontmatterDump {
        title,
        subject,
        tags,
        kind: kind.as_str(),
        created_at,
        updated_at,
    };
    let yaml_raw = serde_yaml::to_string(&meta)
        .map_err(|e| format!("Erreur sérialisation YAML : {e}"))?;
    let yaml_clean = yaml_raw
        .trim()
        .strip_prefix("---")
        .map(str::trim)
        .unwrap_or(yaml_raw.trim());
    let body = if content.is_empty() {
        String::new()
    } else {
        format!("{}\n", content.trim_end())
    };
    Ok(format!("---\n{yaml_clean}\n---\n\n{body}"))
}

fn capitalize_stem(stem: &str) -> String {
    let spaced = stem.replace('-', " ");
    let mut chars = spaced.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => {
            let up: String = first.to_uppercase().collect();
            let rest: String = chars.as_str().to_lowercase();
            format!("{up}{rest}")
        }
    }
}

fn file_mtime_iso(path: &Path) -> String {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .map(|st| {
            DateTime::<Utc>::from(st).to_rfc3339_opts(SecondsFormat::Secs, false)
        })
        .unwrap_or_else(|_| now_iso())
}

fn file_fingerprint(path: &Path) -> (i64, i64) {
    let Ok(meta) = fs::metadata(path) else {
        return (0, 0);
    };
    let size = meta.len() as i64;
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
        .unwrap_or(0);
    (mtime_ns, size)
}

fn note_id_from_path(notes_dir: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(notes_dir).ok()?;
    let subject_folder = rel
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Général");
    let stem = path.file_stem().and_then(|s| s.to_str())?;
    Some(format!("{subject_folder}/{stem}"))
}

fn is_single_normal_component(segment: &str) -> bool {
    if segment.is_empty()
        || segment == "."
        || segment == ".."
        || segment.contains('/')
        || segment.contains('\\')
        || segment.contains('\0')
        || segment.contains("..")
    {
        return false;
    }
    let mut comps = Path::new(segment).components();
    matches!(comps.next(), Some(Component::Normal(_))) && comps.next().is_none()
}

fn collect_nested_md_files(dir: &Path, notes_root: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Impossible de lire le dossier {:?} : {e}", dir))?;
    let mut sub_entries: Vec<PathBuf> = entries
        .filter_map(|res| res.ok().map(|e| e.path()))
        .collect();
    sub_entries.sort();

    for path in sub_entries {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect_nested_md_files(&path, notes_root, out)?;
        } else if path.is_file()
            && path.extension().and_then(|e| e.to_str()) == Some("md")
            && path.parent() != Some(notes_root)
        {
            out.push(path);
        }
    }
    Ok(())
}

/// Gestionnaire de persistance locale (Markdown + SQLite FTS5 + Assets PNG + settings.json).
#[derive(Clone)]
pub struct Storage {
    pub data_dir: PathBuf,
    pub notes_dir: PathBuf,
    pub assets_dir: PathBuf,
    pub settings_path: PathBuf,
    pub db_path: PathBuf,
    conn: Arc<Mutex<Connection>>,
}

impl fmt::Debug for Storage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Storage")
            .field("data_dir", &self.data_dir)
            .field("db_path", &self.db_path)
            .finish()
    }
}

impl Storage {
    /// Initialise le stockage sur `data_dir`, crée les sous-dossiers, initialise SQLite et synchronise l'index.
    pub fn new(data_dir: PathBuf) -> Result<Self, String> {
        let notes_dir = data_dir.join("notes");
        let assets_dir = data_dir.join("assets");
        let settings_path = data_dir.join("settings.json");
        let db_path = data_dir.join("index.db");

        fs::create_dir_all(&notes_dir)
            .map_err(|e| format!("Impossible de créer notes_dir : {e}"))?;
        fs::create_dir_all(&assets_dir)
            .map_err(|e| format!("Impossible de créer assets_dir : {e}"))?;

        let conn = Connection::open(&db_path)
            .map_err(|e| format!("Erreur ouverture SQLite {:?} : {e}", db_path))?;
        conn.busy_timeout(Duration::from_secs(5))
            .map_err(|e| format!("Erreur configuration busy_timeout SQLite : {e}"))?;

        let storage = Self {
            data_dir,
            notes_dir,
            assets_dir,
            settings_path,
            db_path,
            conn: Arc::new(Mutex::new(conn)),
        };
        storage.init_db()?;
        storage.sync_index_incremental()?;
        Ok(storage)
    }

    fn lock_conn(&self) -> Result<MutexGuard<'_, Connection>, String> {
        self.conn
            .lock()
            .map_err(|e| format!("Erreur verrou SQLite : {e}"))
    }

    fn init_db(&self) -> Result<(), String> {
        let conn = self.lock_conn()?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA temp_store = MEMORY;
            PRAGMA cache_size = -8000;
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
            ",
        )
        .map_err(|e| format!("Erreur initialisation schéma SQLite : {e}"))?;
        Ok(())
    }

    fn note_path_from_id(&self, note_id: &str) -> Result<PathBuf, String> {
        if note_id.starts_with('/') || note_id.ends_with('/') || note_id.contains('\\') || note_id.contains('\0') {
            return Err("Identifiant de note invalide.".to_string());
        }
        let parts: Vec<&str> = note_id.split('/').collect();
        if parts.len() != 2
            || !is_single_normal_component(parts[0])
            || !is_single_normal_component(parts[1])
        {
            return Err("Identifiant de note invalide.".to_string());
        }

        let base = fs::canonicalize(&self.notes_dir)
            .map_err(|e| format!("Impossible de résoudre notes_dir : {e}"))?;

        let subject_dir = base.join(parts[0]);
        if subject_dir.exists() {
            let resolved_subject = fs::canonicalize(&subject_dir)
                .map_err(|_| "Chemin de note hors du dossier autorisé.".to_string())?;
            if !resolved_subject.starts_with(&base) {
                return Err("Chemin de note hors du dossier autorisé.".to_string());
            }
        }

        let candidate = subject_dir.join(format!("{}.md", parts[1]));
        if candidate.exists() {
            let resolved_candidate = fs::canonicalize(&candidate)
                .map_err(|_| "Chemin de note hors du dossier autorisé.".to_string())?;
            if !resolved_candidate.starts_with(&base) {
                return Err("Chemin de note hors du dossier autorisé.".to_string());
            }
        }

        Ok(self.notes_dir.join(parts[0]).join(format!("{}.md", parts[1])))
    }

    fn read_note_from_path(&self, path: &Path) -> Result<NoteDetail, String> {
        let rel = path
            .strip_prefix(&self.notes_dir)
            .map_err(|e| format!("Chemin de note invalide {:?} : {e}", path))?;
        let subject_folder = rel
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Général")
            .to_string();
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("Nom de fichier invalide {:?}", path))?;
        let note_id = format!("{subject_folder}/{stem}");

        let raw = fs::read_to_string(path)
            .map_err(|e| format!("Impossible de lire la note {:?} : {e}", path))?;
        let (meta, content) = parse_markdown_file(&raw);
        let stat_iso = file_mtime_iso(path);

        let title = meta
            .title
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| capitalize_stem(stem));
        let subject = meta
            .subject
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or(subject_folder);
        let kind = meta
            .kind
            .as_deref()
            .map(NoteKind::from_str_lossy)
            .unwrap_or(NoteKind::Cours);
        let created_at = meta
            .created_at
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| stat_iso.clone());
        let updated_at = meta
            .updated_at
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or(stat_iso);

        Ok(NoteDetail {
            id: note_id,
            title,
            subject,
            tags: meta.tags,
            kind,
            created_at,
            updated_at,
            excerpt: make_excerpt(&content, 140),
            content,
        })
    }

    fn index_note(&self, note: &NoteDetail) -> Result<(), String> {
        let (mtime_ns, file_size) = self
            .note_path_from_id(&note.id)
            .ok()
            .map(|p| file_fingerprint(&p))
            .unwrap_or((0, 0));
        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("Erreur transaction SQLite : {e}"))?;
        tx.execute("DELETE FROM notes_fts WHERE note_id = ?1", params![note.id])
            .map_err(|e| format!("Erreur suppression index FTS5 : {e}"))?;
        tx.execute(
            "INSERT INTO notes_fts (note_id, title, subject, tags, content, kind, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                note.id,
                note.title,
                note.subject,
                note.tags.join(" "),
                note.content,
                note.kind.as_str(),
                note.updated_at,
            ],
        )
        .map_err(|e| format!("Erreur insertion index FTS5 : {e}"))?;
        tx.execute(
            "INSERT INTO notes_sync_state (note_id, mtime_ns, file_size)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(note_id) DO UPDATE SET
               mtime_ns = excluded.mtime_ns,
               file_size = excluded.file_size",
            params![note.id, mtime_ns, file_size],
        )
        .map_err(|e| format!("Erreur mise à jour sync_state : {e}"))?;
        tx.commit()
            .map_err(|e| format!("Erreur validation transaction FTS5 : {e}"))?;
        Ok(())
    }

    fn remove_from_index(&self, note_id: &str) -> Result<(), String> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM notes_fts WHERE note_id = ?1", params![note_id])
            .map_err(|e| format!("Erreur suppression index FTS5 : {e}"))?;
        conn.execute("DELETE FROM notes_sync_state WHERE note_id = ?1", params![note_id])
            .map_err(|e| format!("Erreur suppression sync_state : {e}"))?;
        Ok(())
    }

    /// Synchronise incrémentalement `notes_fts` au démarrage : ne relit que les `.md` nouveaux ou modifiés.
    pub fn sync_index_incremental(&self) -> Result<usize, String> {
        let mut files = Vec::new();
        collect_nested_md_files(&self.notes_dir, &self.notes_dir, &mut files)?;

        let mut disk_entries: Vec<(String, PathBuf, i64, i64)> = Vec::with_capacity(files.len());
        let mut disk_ids: HashSet<String> = HashSet::with_capacity(files.len());
        for path in files {
            if let Some(id) = note_id_from_path(&self.notes_dir, &path) {
                let (mtime_ns, file_size) = file_fingerprint(&path);
                disk_ids.insert(id.clone());
                disk_entries.push((id, path, mtime_ns, file_size));
            }
        }

        let mut conn = self.lock_conn()?;
        let mut synced_map: HashMap<String, (i64, i64)> = HashMap::new();
        {
            let mut stmt = conn
                .prepare("SELECT note_id, mtime_ns, file_size FROM notes_sync_state")
                .map_err(|e| format!("Erreur lecture notes_sync_state : {e}"))?;
            let rows = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                })
                .map_err(|e| format!("Erreur requête notes_sync_state : {e}"))?;
            for row in rows.flatten() {
                synced_map.insert(row.0, (row.1, row.2));
            }
        }

        let mut stale_ids: Vec<String> = Vec::new();
        {
            let mut stmt = conn
                .prepare("SELECT note_id FROM notes_fts")
                .map_err(|e| format!("Erreur lecture notes_fts : {e}"))?;
            let rows = stmt
                .query_map([], |r| r.get::<_, String>(0))
                .map_err(|e| format!("Erreur requête notes_fts : {e}"))?;
            for id in rows.flatten() {
                if !disk_ids.contains(&id) {
                    stale_ids.push(id);
                }
            }
        }
        for id in synced_map.keys() {
            if !disk_ids.contains(id) && !stale_ids.iter().any(|s| s == id) {
                stale_ids.push(id.clone());
            }
        }

        let to_reindex: Vec<(String, PathBuf, i64, i64)> = disk_entries
            .iter()
            .filter(|(id, _, mtime_ns, file_size)| {
                synced_map.get(id).copied() != Some((*mtime_ns, *file_size))
            })
            .cloned()
            .collect();

        if stale_ids.is_empty() && to_reindex.is_empty() {
            return Ok(disk_entries.len());
        }

        let tx = conn
            .transaction()
            .map_err(|e| format!("Erreur transaction SQLite : {e}"))?;
        {
            let mut del_fts = tx
                .prepare("DELETE FROM notes_fts WHERE note_id = ?1")
                .map_err(|e| format!("Erreur préparation suppression FTS5 : {e}"))?;
            let mut del_sync = tx
                .prepare("DELETE FROM notes_sync_state WHERE note_id = ?1")
                .map_err(|e| format!("Erreur préparation suppression sync_state : {e}"))?;

            for id in &stale_ids {
                del_fts.execute(params![id]).map_err(|e| e.to_string())?;
                del_sync.execute(params![id]).map_err(|e| e.to_string())?;
            }

            let mut ins_fts = tx
                .prepare(
                    "INSERT INTO notes_fts (note_id, title, subject, tags, content, kind, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                )
                .map_err(|e| format!("Erreur préparation insertion FTS5 : {e}"))?;
            let mut ins_sync = tx
                .prepare(
                    "INSERT INTO notes_sync_state (note_id, mtime_ns, file_size)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(note_id) DO UPDATE SET
                       mtime_ns = excluded.mtime_ns,
                       file_size = excluded.file_size",
                )
                .map_err(|e| format!("Erreur préparation insertion sync_state : {e}"))?;

            for (id, md_file, mtime_ns, file_size) in &to_reindex {
                let note = self.read_note_from_path(md_file)?;
                del_fts.execute(params![id]).map_err(|e| e.to_string())?;
                ins_fts
                    .execute(params![
                        note.id,
                        note.title,
                        note.subject,
                        note.tags.join(" "),
                        note.content,
                        note.kind.as_str(),
                        note.updated_at,
                    ])
                    .map_err(|e| format!("Erreur indexation note {} : {e}", note.id))?;
                ins_sync
                    .execute(params![note.id, mtime_ns, file_size])
                    .map_err(|e| e.to_string())?;
            }
        }
        tx.commit()
            .map_err(|e| format!("Erreur commit sync_index_incremental : {e}"))?;
        Ok(disk_entries.len())
    }

    /// Réindexe l'ensemble des fichiers `.md` présents dans `notes/` dans SQLite FTS5.
    pub fn reindex_all(&self) -> Result<usize, String> {
        let mut files = Vec::new();
        collect_nested_md_files(&self.notes_dir, &self.notes_dir, &mut files)?;

        let mut conn = self.lock_conn()?;
        let tx = conn
            .transaction()
            .map_err(|e| format!("Erreur transaction SQLite : {e}"))?;
        tx.execute("DELETE FROM notes_fts", [])
            .map_err(|e| format!("Erreur vidage notes_fts : {e}"))?;
        tx.execute("DELETE FROM notes_sync_state", [])
            .map_err(|e| format!("Erreur vidage notes_sync_state : {e}"))?;

        let mut count = 0usize;
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO notes_fts (note_id, title, subject, tags, content, kind, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                )
                .map_err(|e| format!("Erreur préparation insertion FTS5 : {e}"))?;
            let mut sync_stmt = tx
                .prepare(
                    "INSERT INTO notes_sync_state (note_id, mtime_ns, file_size)
                     VALUES (?1, ?2, ?3)",
                )
                .map_err(|e| format!("Erreur préparation insertion sync_state : {e}"))?;

            for md_file in files {
                let (mtime_ns, file_size) = file_fingerprint(&md_file);
                let note = self.read_note_from_path(&md_file)?;
                stmt.execute(params![
                    note.id,
                    note.title,
                    note.subject,
                    note.tags.join(" "),
                    note.content,
                    note.kind.as_str(),
                    note.updated_at,
                ])
                .map_err(|e| format!("Erreur indexation note {} : {e}", note.id))?;
                sync_stmt
                    .execute(params![note.id, mtime_ns, file_size])
                    .map_err(|e| format!("Erreur sync_state note {} : {e}", note.id))?;
                count += 1;
            }
        }

        tx.commit()
            .map_err(|e| format!("Erreur commit réindexation : {e}"))?;
        Ok(count)
    }

    // --- Matières ---

    /// Liste les matières (sous-dossiers de `notes/`) avec le nombre de notes `.md`.
    pub fn list_subjects(&self) -> Result<Vec<SubjectSummary>, String> {
        let entries = fs::read_dir(&self.notes_dir)
            .map_err(|e| format!("Impossible de lister les matières : {e}"))?;

        let mut summaries = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let note_count = fs::read_dir(&path)
                .map(|rd| {
                    rd.flatten()
                        .filter(|f| {
                            let fp = f.path();
                            fp.is_file() && fp.extension().and_then(|e| e.to_str()) == Some("md")
                        })
                        .count()
                })
                .unwrap_or(0);
            summaries.push(SubjectSummary {
                name: name.to_string(),
                note_count,
            });
        }

        summaries.sort_by_key(|a| a.name.to_lowercase());
        Ok(summaries)
    }

    /// Crée (ou ouvre si existant) un dossier de matière sécurisé.
    pub fn create_subject(&self, name: &str) -> Result<SubjectSummary, String> {
        let safe_name = sanitize_segment(name, "Nouvelle-matiere");
        let folder = self.notes_dir.join(&safe_name);
        fs::create_dir_all(&folder)
            .map_err(|e| format!("Impossible de créer la matière '{safe_name}' : {e}"))?;

        let note_count = fs::read_dir(&folder)
            .map(|rd| {
                rd.flatten()
                    .filter(|f| {
                        let fp = f.path();
                        fp.is_file() && fp.extension().and_then(|e| e.to_str()) == Some("md")
                    })
                    .count()
            })
            .unwrap_or(0);

        Ok(SubjectSummary {
            name: safe_name,
            note_count,
        })
    }

    // --- Notes ---

    /// Liste les métadonnées des notes (optionnellement filtrées par matière), triées par date décroissante.
    pub fn list_notes(&self, subject: Option<&str>) -> Result<Vec<NoteMeta>, String> {
        let mut files = Vec::new();
        if let Some(subj) = subject {
            let safe_subject = sanitize_segment(subj, "sans-titre");
            let target_dir = self.notes_dir.join(&safe_subject);
            if !target_dir.exists() {
                return Ok(Vec::new());
            }
            let entries = fs::read_dir(&target_dir)
                .map_err(|e| format!("Impossible de lire le dossier {:?} : {e}", target_dir))?;
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("md") {
                    files.push(p);
                }
            }
            files.sort();
        } else {
            collect_nested_md_files(&self.notes_dir, &self.notes_dir, &mut files)?;
        }

        let mut notes = Vec::with_capacity(files.len());
        for md_file in files {
            let detail = self.read_note_from_path(&md_file)?;
            notes.push(detail.to_meta());
        }
        notes.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(notes)
    }

    /// Récupère une note par son identifiant (`Matière/slug`).
    pub fn get_note(&self, note_id: &str) -> Result<Option<NoteDetail>, String> {
        let path = self.note_path_from_id(note_id)?;
        if !path.exists() {
            return Ok(None);
        }
        self.read_note_from_path(&path).map(Some)
    }

    /// Crée une nouvelle note `.md` sur disque et l'indexe dans SQLite FTS5.
    pub fn create_note(&self, payload: &NoteCreate) -> Result<NoteDetail, String> {
        let title_trimmed = payload.title.trim();
        if title_trimmed.is_empty() {
            return Err("Le titre de la note ne peut pas être vide.".to_string());
        }

        let safe_subject = sanitize_segment(&payload.subject, "Général");
        let subject_dir = self.notes_dir.join(&safe_subject);
        fs::create_dir_all(&subject_dir)
            .map_err(|e| format!("Impossible de créer le dossier matière : {e}"))?;

        let base_slug = slugify_filename(title_trimmed);
        let mut slug = base_slug.clone();
        let mut counter = 2usize;
        while subject_dir.join(format!("{slug}.md")).exists() {
            slug = format!("{base_slug}-{counter}");
            counter += 1;
        }

        let clean_tags: Vec<String> = payload
            .tags
            .iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        let ts = now_iso();
        let serialized = dump_markdown_file(
            title_trimmed,
            &safe_subject,
            &clean_tags,
            payload.kind,
            &ts,
            &ts,
            &payload.content,
        )?;

        let path = subject_dir.join(format!("{slug}.md"));
        fs::write(&path, serialized)
            .map_err(|e| format!("Impossible d'écrire la note {:?} : {e}", path))?;

        let note = self.read_note_from_path(&path)?;
        self.index_note(&note)?;
        Ok(note)
    }

    /// Met à jour une note existante (gère le déplacement éventuel vers une autre matière).
    pub fn update_note(&self, note_id: &str, payload: &NoteUpdate) -> Result<Option<NoteDetail>, String> {
        let old_path = self.note_path_from_id(note_id)?;
        if !old_path.exists() {
            return Ok(None);
        }
        let existing = self.read_note_from_path(&old_path)?;

        let new_title = match &payload.title {
            Some(t) => {
                let trimmed = t.trim();
                if trimmed.is_empty() {
                    return Err("Le titre de la note ne peut pas être vide.".to_string());
                }
                trimmed.to_string()
            }
            None => existing.title.clone(),
        };
        let new_subject = match &payload.subject {
            Some(s) => sanitize_segment(s, &existing.subject),
            None => existing.subject.clone(),
        };
        let new_content = payload
            .content
            .clone()
            .unwrap_or_else(|| existing.content.clone());
        let new_tags = match &payload.tags {
            Some(tags) => tags
                .iter()
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .collect(),
            None => existing.tags.clone(),
        };
        let new_kind = payload.kind.unwrap_or(existing.kind);

        let ts = now_iso();
        let serialized = dump_markdown_file(
            &new_title,
            &new_subject,
            &new_tags,
            new_kind,
            &existing.created_at,
            &ts,
            &new_content,
        )?;

        let target_dir = self.notes_dir.join(&new_subject);
        fs::create_dir_all(&target_dir)
            .map_err(|e| format!("Impossible de créer le dossier cible : {e}"))?;

        let new_path = if new_subject != existing.subject {
            let old_stem = old_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("note");
            let mut slug = old_stem.to_string();
            let mut counter = 2usize;
            while target_dir.join(format!("{slug}.md")).exists() {
                slug = format!("{old_stem}-{counter}");
                counter += 1;
            }
            let target = target_dir.join(format!("{slug}.md"));
            fs::write(&target, serialized)
                .map_err(|e| format!("Impossible d'écrire la note déplacée : {e}"))?;
            fs::remove_file(&old_path)
                .map_err(|e| format!("Impossible de supprimer l'ancienne note : {e}"))?;
            self.remove_from_index(note_id)?;
            target
        } else {
            fs::write(&old_path, serialized)
                .map_err(|e| format!("Impossible de mettre à jour la note : {e}"))?;
            old_path
        };

        let updated = self.read_note_from_path(&new_path)?;
        self.index_note(&updated)?;
        Ok(Some(updated))
    }

    /// Supprime une note du disque et de l'index FTS5.
    pub fn delete_note(&self, note_id: &str) -> Result<bool, String> {
        let path = self.note_path_from_id(note_id)?;
        if !path.exists() {
            return Ok(false);
        }
        fs::remove_file(&path)
            .map_err(|e| format!("Impossible de supprimer la note {:?} : {e}", path))?;
        self.remove_from_index(note_id)?;
        Ok(true)
    }

    /// Recherche plein texte insensible aux accents via SQLite FTS5 (`bm25` + `snippet`).
    pub fn search_notes(&self, query: &str, limit: usize) -> Result<Vec<SearchResult>, String> {
        let tokens: Vec<String> = word_re()
            .find_iter(query)
            .map(|m| format!("\"{}\"*", m.as_str()))
            .collect();
        if tokens.is_empty() {
            return Ok(Vec::new());
        }
        let fts_query = tokens.join(" ");
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT
                    note_id,
                    title,
                    subject,
                    tags,
                    kind,
                    updated_at,
                    snippet(notes_fts, 4, '<mark>', '</mark>', '…', 18) AS snippet
                 FROM notes_fts
                 WHERE notes_fts MATCH ?1
                 ORDER BY bm25(notes_fts)
                 LIMIT ?2",
            )
            .map_err(|e| format!("Erreur préparation recherche FTS5 : {e}"))?;

        let rows = stmt
            .query_map(params![fts_query, limit as i64], |row| {
                let tags_raw: String = row.get::<_, Option<String>>(3)?.unwrap_or_default();
                let kind_raw: String = row.get::<_, Option<String>>(4)?.unwrap_or_default();
                let snippet: String = row.get::<_, Option<String>>(6)?.unwrap_or_default();
                Ok(SearchResult {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    subject: row.get(2)?,
                    tags: tags_raw.split_whitespace().map(str::to_string).collect(),
                    kind: NoteKind::from_str_lossy(&kind_raw),
                    updated_at: row.get(5)?,
                    snippet,
                })
            })
            .map_err(|e| format!("Erreur exécution recherche FTS5 : {e}"))?;

        let mut results = Vec::new();
        for row in rows {
            results.push(row.map_err(|e| format!("Erreur lecture ligne FTS5 : {e}"))?);
        }
        Ok(results)
    }

    // --- Decks de révision (Flashcards & QCM) ---

    /// Sauvegarde un deck de révision (flashcards ou QCM) dans SQLite.
    pub fn save_deck(
        &self,
        title: &str,
        subject: &str,
        deck_type: DeckType,
        source_note_ids: &[String],
        items: &[serde_json::Value],
    ) -> Result<RevisionDeck, String> {
        let hex = Uuid::new_v4().simple().to_string();
        let deck_id = hex[..12].to_string();
        let created_at = now_iso();
        let safe_subject = sanitize_segment(subject, "Général");
        let final_title = if title.trim().is_empty() {
            format!("Révision {safe_subject}")
        } else {
            title.trim().to_string()
        };

        let source_json = serde_json::to_string(source_note_ids)
            .map_err(|e| format!("Erreur sérialisation source_note_ids : {e}"))?;
        let items_json = serde_json::to_string(items)
            .map_err(|e| format!("Erreur sérialisation items : {e}"))?;

        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO revision_decks (id, title, subject, deck_type, source_note_ids, items_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                deck_id,
                final_title,
                safe_subject,
                deck_type.as_str(),
                source_json,
                items_json,
                created_at,
            ],
        )
        .map_err(|e| format!("Erreur insertion revision_decks : {e}"))?;

        Ok(RevisionDeck {
            id: deck_id,
            title: final_title,
            subject: safe_subject,
            deck_type,
            source_note_ids: source_note_ids.to_vec(),
            items: items.to_vec(),
            created_at,
        })
    }

    /// Liste tous les decks de révision enregistrés, du plus récent au plus ancien.
    pub fn list_decks(&self) -> Result<Vec<RevisionDeck>, String> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, title, subject, deck_type, source_note_ids, items_json, created_at
                 FROM revision_decks
                 ORDER BY created_at DESC",
            )
            .map_err(|e| format!("Erreur lecture revision_decks : {e}"))?;

        let rows = stmt
            .query_map([], |row| {
                let id: String = row.get(0)?;
                let title: String = row.get(1)?;
                let subject: String = row.get(2)?;
                let deck_type_raw: String = row.get(3)?;
                let source_raw: String = row.get(4)?;
                let items_raw: String = row.get(5)?;
                let created_at: String = row.get(6)?;
                Ok((id, title, subject, deck_type_raw, source_raw, items_raw, created_at))
            })
            .map_err(|e| format!("Erreur requête revision_decks : {e}"))?;

        let mut decks = Vec::new();
        for row_res in rows {
            let (id, title, subject, deck_type_raw, source_raw, items_raw, created_at) =
                row_res.map_err(|e| format!("Erreur lecture ligne deck : {e}"))?;
            let deck_type = deck_type_raw
                .parse::<DeckType>()
                .unwrap_or(DeckType::Flashcards);
            let source_note_ids: Vec<String> =
                serde_json::from_str(&source_raw).unwrap_or_default();
            let items: Vec<serde_json::Value> =
                serde_json::from_str(&items_raw).unwrap_or_default();
            decks.push(RevisionDeck {
                id,
                title,
                subject,
                deck_type,
                source_note_ids,
                items,
                created_at,
            });
        }
        Ok(decks)
    }

    /// Supprime un deck de révision par son identifiant.
    pub fn delete_deck(&self, deck_id: &str) -> Result<bool, String> {
        let conn = self.lock_conn()?;
        let affected = conn
            .execute("DELETE FROM revision_decks WHERE id = ?1", params![deck_id])
            .map_err(|e| format!("Erreur suppression deck : {e}"))?;
        Ok(affected > 0)
    }

    // --- Schémas & Assets (PNG) ---

    /// Sauvegarde un nouveau schéma PNG dans `assets/` et retourne le nom de fichier généré.
    pub fn save_drawing_png(&self, png_bytes: &[u8]) -> Result<String, String> {
        self.save_image_bytes(png_bytes, "png", "schema")
    }

    /// Sauvegarde une image ou média dans `assets/` avec préfixe et extension sûre.
    pub fn save_image_bytes(&self, bytes: &[u8], ext: &str, prefix: &str) -> Result<String, String> {
        let ts = Utc::now().format("%Y%m%d-%H%M%S");
        let hex = Uuid::new_v4().simple().to_string();
        let safe_ext = match ext.trim().trim_start_matches('.').to_lowercase().as_str() {
            "jpg" | "jpeg" => "jpg",
            "webp" => "webp",
            "svg" => "svg",
            "wav" => "wav",
            "ogg" => "ogg",
            "mp3" => "mp3",
            "m4a" => "m4a",
            _ => "png",
        };
        let filename = format!("{prefix}-{ts}-{}.{safe_ext}", &hex[..6]);
        let target = self.assets_dir.join(&filename);
        fs::write(&target, bytes)
            .map_err(|e| format!("Impossible de sauvegarder l'asset {:?} : {e}", target))?;
        Ok(filename)
    }

    /// Sauvegarde un schéma SVG dans `assets/` et retourne le nom de fichier généré.
    pub fn save_drawing_svg(&self, svg: &str) -> Result<String, String> {
        self.save_image_bytes(svg.as_bytes(), "svg", "schema")
    }

    // --- Liens internes [[...]] & Rétroliens ---

    /// Trouve les notes qui citent `note` via `[[Titre]]` ou `[[Matière/slug]]` via SQLite FTS5 (sans relire le disque).
    pub fn find_backlinks(&self, note: &NoteDetail) -> Vec<NoteMeta> {
        let target_title = note.title.trim().to_lowercase();
        let target_id = note.id.trim().to_lowercase();
        let target_slug = note
            .id
            .split('/')
            .nth(1)
            .unwrap_or("")
            .trim()
            .to_lowercase();

        let Ok(conn) = self.lock_conn() else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT note_id, title, subject, tags, kind, updated_at, content
             FROM notes_fts
             WHERE content LIKE '%[[%' AND note_id != ?1",
        ) else {
            return Vec::new();
        };

        let mut refs = Vec::new();
        if let Ok(rows) = stmt.query_map(params![note.id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
            ))
        }) {
            for row in rows.flatten() {
                let (id, title, subject, tags_str, kind_str, updated_at, content) = row;
                let links = extract_wikilinks(&content);
                if links.iter().any(|l| {
                    let low = l.to_lowercase();
                    low == target_title
                        || low == target_id
                        || (!target_slug.is_empty() && low == target_slug)
                }) {
                    let tags: Vec<String> = tags_str
                        .split_whitespace()
                        .map(|s| s.to_string())
                        .collect();
                    refs.push(NoteMeta {
                        id,
                        title,
                        subject,
                        tags,
                        kind: NoteKind::from_str_lossy(&kind_str),
                        created_at: updated_at.clone(),
                        updated_at,
                        excerpt: make_excerpt(&content, 160),
                    });
                }
            }
        }
        refs
    }

    /// Résout un lien interne `[[...]]` vers son `NoteMeta` s'il existe.
    pub fn resolve_wikilink(&self, target: &str) -> Option<NoteMeta> {
        let key = target.trim().to_lowercase();
        if key.is_empty() {
            return None;
        }
        let all = self.list_notes(None).unwrap_or_default();
        all.into_iter().find(|n| {
            let slug = n.id.split('/').nth(1).unwrap_or("").to_lowercase();
            n.id.to_lowercase() == key || n.title.trim().to_lowercase() == key || slug == key
        })
    }

    // --- Gestion des Matières (Renommage) ---

    /// Renomme une matière, met à jour le frontmatter de ses notes et réindexe FTS5.
    /// Retourne la liste `(ancien_id, nouvel_id)`.
    pub fn rename_subject(&self, old_name: &str, new_name: &str) -> Result<Vec<(String, String)>, String> {
        let safe_old = sanitize_segment(old_name, "");
        let safe_new = sanitize_segment(new_name, "");
        if safe_old.is_empty() || safe_new.is_empty() || safe_old == safe_new {
            return Ok(Vec::new());
        }
        let old_dir = self.notes_dir.join(&safe_old);
        if !old_dir.is_dir() {
            return Err("Matière introuvable.".to_string());
        }
        let new_dir = self.notes_dir.join(&safe_new);
        if new_dir.exists() {
            return Err(format!("La matière « {safe_new} » existe déjà."));
        }

        fs::rename(&old_dir, &new_dir)
            .map_err(|e| format!("Impossible de renommer le dossier matière : {e}"))?;

        let mut moved = Vec::new();
        if let Ok(entries) = fs::read_dir(&new_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("md") {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        let old_id = format!("{safe_old}/{stem}");
                        let new_id = format!("{safe_new}/{stem}");
                        if let Ok(detail) = self.read_note_from_path(&p) {
                            let serialized = dump_markdown_file(
                                &detail.title,
                                &safe_new,
                                &detail.tags,
                                detail.kind,
                                &detail.created_at,
                                &now_iso(),
                                &detail.content,
                            )?;
                            let _ = fs::write(&p, serialized);
                        }
                        moved.push((old_id, new_id));
                    }
                }
            }
        }
        self.reindex_all()?;
        Ok(moved)
    }

    // --- Corbeille locale (data/trash/, rétention 30 jours) ---

    fn trash_dir(&self) -> PathBuf {
        self.data_dir.join("trash")
    }

    /// Déplace une note dans `data/trash/` au lieu de la supprimer définitivement.
    pub fn move_note_to_trash(&self, note_id: &str) -> Result<Option<TrashItem>, String> {
        let path = self.note_path_from_id(note_id)?;
        if !path.exists() {
            return Ok(None);
        }
        let detail = self.read_note_from_path(&path)?;
        let trash_root = self.trash_dir();
        fs::create_dir_all(&trash_root).map_err(|e| e.to_string())?;

        let id = Uuid::new_v4().simple().to_string()[..12].to_string();
        let slug = path.file_stem().and_then(|s| s.to_str()).unwrap_or("note");
        let trash_rel = format!("{id}_{slug}.md");
        let dest = trash_root.join(&trash_rel);
        fs::rename(&path, &dest)
            .or_else(|_| fs::copy(&path, &dest).and_then(|_| fs::remove_file(&path)))
            .map_err(|e| format!("Déplacement corbeille impossible : {e}"))?;
        self.remove_from_index(note_id)?;

        let deleted_at = now_iso();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO trash_items (id, item_type, original_id, title, subject, trash_path, deleted_at)
             VALUES (?1, 'note', ?2, ?3, ?4, ?5, ?6)",
            params![id, note_id, detail.title, detail.subject, trash_rel, deleted_at],
        )
        .map_err(|e| format!("Erreur insertion corbeille : {e}"))?;

        Ok(Some(TrashItem {
            id,
            item_type: "note".to_string(),
            original_id: note_id.to_string(),
            title: detail.title,
            subject: detail.subject,
            trash_path: trash_rel,
            deleted_at,
        }))
    }

    /// Déplace tout un dossier de matière vers `data/trash/`.
    pub fn move_subject_to_trash(&self, subject: &str) -> Result<Option<TrashItem>, String> {
        let safe_sub = sanitize_segment(subject, "");
        if safe_sub.is_empty() {
            return Ok(None);
        }
        let sub_dir = self.notes_dir.join(&safe_sub);
        if !sub_dir.is_dir() {
            return Ok(None);
        }
        let trash_root = self.trash_dir();
        fs::create_dir_all(&trash_root).map_err(|e| e.to_string())?;

        let id = Uuid::new_v4().simple().to_string()[..12].to_string();
        let trash_rel = format!("{id}_{safe_sub}");
        let dest = trash_root.join(&trash_rel);
        fs::rename(&sub_dir, &dest)
            .map_err(|e| format!("Déplacement matière en corbeille impossible : {e}"))?;
        self.reindex_all()?;

        let deleted_at = now_iso();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO trash_items (id, item_type, original_id, title, subject, trash_path, deleted_at)
             VALUES (?1, 'subject', ?2, ?3, ?4, ?5, ?6)",
            params![id, safe_sub, safe_sub, safe_sub, trash_rel, deleted_at],
        )
        .map_err(|e| format!("Erreur insertion corbeille : {e}"))?;

        Ok(Some(TrashItem {
            id,
            item_type: "subject".to_string(),
            original_id: safe_sub.clone(),
            title: safe_sub.clone(),
            subject: safe_sub,
            trash_path: trash_rel,
            deleted_at,
        }))
    }

    /// Liste tous les éléments actuellement dans la corbeille locale.
    pub fn list_trash(&self) -> Result<Vec<TrashItem>, String> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, item_type, original_id, title, subject, trash_path, deleted_at
                 FROM trash_items ORDER BY deleted_at DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok(TrashItem {
                    id: row.get(0)?,
                    item_type: row.get(1)?,
                    original_id: row.get(2)?,
                    title: row.get(3)?,
                    subject: row.get(4)?,
                    trash_path: row.get(5)?,
                    deleted_at: row.get(6)?,
                })
            })
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| e.to_string())?);
        }
        Ok(out)
    }

    /// Restaure une note ou matière depuis la corbeille vers `data/notes/`.
    pub fn restore_trash_item(&self, trash_id: &str) -> Result<Option<String>, String> {
        let item_opt: Option<TrashItem> = {
            let conn = self.lock_conn()?;
            conn.query_row(
                "SELECT id, item_type, original_id, title, subject, trash_path, deleted_at
                 FROM trash_items WHERE id = ?1",
                params![trash_id],
                |row| {
                    Ok(TrashItem {
                        id: row.get(0)?,
                        item_type: row.get(1)?,
                        original_id: row.get(2)?,
                        title: row.get(3)?,
                        subject: row.get(4)?,
                        trash_path: row.get(5)?,
                        deleted_at: row.get(6)?,
                    })
                },
            )
            .ok()
        };

        let Some(item) = item_opt else {
            return Ok(None);
        };
        let src = self.trash_dir().join(&item.trash_path);
        if !src.exists() {
            let conn = self.lock_conn()?;
            conn.execute("DELETE FROM trash_items WHERE id = ?1", params![trash_id])
                .map_err(|e| e.to_string())?;
            return Ok(None);
        }

        let restored_id = if item.item_type == "subject" {
            let safe_sub = sanitize_segment(&item.subject, "Restaure");
            let mut target_sub = safe_sub.clone();
            let mut c = 2usize;
            while self.notes_dir.join(&target_sub).exists() {
                target_sub = format!("{safe_sub}-{c}");
                c += 1;
            }
            fs::rename(&src, self.notes_dir.join(&target_sub))
                .map_err(|e| format!("Restauration matière impossible : {e}"))?;
            self.reindex_all()?;
            target_sub
        } else {
            let safe_sub = sanitize_segment(&item.subject, "Général");
            let sub_dir = self.notes_dir.join(&safe_sub);
            fs::create_dir_all(&sub_dir).map_err(|e| e.to_string())?;
            let orig_slug = item
                .original_id
                .split('/')
                .nth(1)
                .map(|s| sanitize_segment(s, "note"))
                .unwrap_or_else(|| slugify_filename(&item.title));
            let mut slug = orig_slug.clone();
            let mut c = 2usize;
            while sub_dir.join(format!("{slug}.md")).exists() {
                slug = format!("{orig_slug}-{c}");
                c += 1;
            }
            let dest = sub_dir.join(format!("{slug}.md"));
            fs::rename(&src, &dest)
                .or_else(|_| fs::copy(&src, &dest).and_then(|_| fs::remove_file(&src)))
                .map_err(|e| format!("Restauration note impossible : {e}"))?;
            let note = self.read_note_from_path(&dest)?;
            self.index_note(&note)?;
            note.id
        };

        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM trash_items WHERE id = ?1", params![trash_id])
            .map_err(|e| e.to_string())?;
        Ok(Some(restored_id))
    }

    /// Supprime définitivement un élément de la corbeille.
    pub fn purge_trash_item(&self, trash_id: &str) -> Result<bool, String> {
        let conn = self.lock_conn()?;
        let trash_path: Option<String> = conn
            .query_row(
                "SELECT trash_path FROM trash_items WHERE id = ?1",
                params![trash_id],
                |row| row.get(0),
            )
            .ok();
        let Some(rel) = trash_path else {
            return Ok(false);
        };
        let p = self.trash_dir().join(rel);
        if p.is_dir() {
            let _ = fs::remove_dir_all(&p);
        } else if p.is_file() {
            let _ = fs::remove_file(&p);
        }
        conn.execute("DELETE FROM trash_items WHERE id = ?1", params![trash_id])
            .map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// Vide entièrement la corbeille locale.
    pub fn empty_trash(&self) -> Result<usize, String> {
        let items = self.list_trash()?;
        let mut count = 0usize;
        for item in items {
            if self.purge_trash_item(&item.id)? {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Purge automatiquement les éléments mis à la corbeille il y a plus de `max_days` jours.
    pub fn purge_expired_trash(&self, max_days: i64) -> Result<usize, String> {
        let cutoff = Utc::now() - ChronoDuration::days(max_days);
        let items = self.list_trash()?;
        let mut purged = 0usize;
        for item in items {
            if let Ok(dt) = DateTime::parse_from_rfc3339(&item.deleted_at) {
                if dt.with_timezone(&Utc) < cutoff && self.purge_trash_item(&item.id)? {
                    purged += 1;
                }
            }
        }
        Ok(purged)
    }

    // --- Répétition espacée (SM-2) & Statistiques d'étude ---

    /// Récupère l'état SM-2 d'une carte dans SQLite.
    pub fn get_srs_card(&self, deck_id: &str, card_index: usize) -> Option<SrsCardState> {
        let conn = self.lock_conn().ok()?;
        conn.query_row(
            "SELECT deck_id, card_index, repetitions, interval_days, ease_factor, due_date, last_reviewed, total_reviews, total_correct
             FROM srs_cards WHERE deck_id = ?1 AND card_index = ?2",
            params![deck_id, card_index as i64],
            |row| {
                Ok(SrsCardState {
                    deck_id: row.get(0)?,
                    card_index: row.get::<_, i64>(1)? as usize,
                    repetitions: row.get::<_, i64>(2)? as u32,
                    interval_days: row.get::<_, i64>(3)? as u32,
                    ease_factor: row.get(4)?,
                    due_date: row.get(5)?,
                    last_reviewed: row.get(6)?,
                    total_reviews: row.get::<_, i64>(7)? as u32,
                    total_correct: row.get::<_, i64>(8)? as u32,
                })
            },
        )
        .ok()
    }

    /// Enregistre ou met à jour l'état SM-2 d'une carte.
    pub fn upsert_srs_card(&self, st: &SrsCardState) -> Result<(), String> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO srs_cards (deck_id, card_index, repetitions, interval_days, ease_factor, due_date, last_reviewed, total_reviews, total_correct)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(deck_id, card_index) DO UPDATE SET
               repetitions = excluded.repetitions,
               interval_days = excluded.interval_days,
               ease_factor = excluded.ease_factor,
               due_date = excluded.due_date,
               last_reviewed = excluded.last_reviewed,
               total_reviews = excluded.total_reviews,
               total_correct = excluded.total_correct",
            params![
                st.deck_id,
                st.card_index as i64,
                st.repetitions as i64,
                st.interval_days as i64,
                st.ease_factor,
                st.due_date,
                st.last_reviewed,
                st.total_reviews as i64,
                st.total_correct as i64,
            ],
        )
        .map_err(|e| format!("Erreur sauvegarde SRS : {e}"))?;
        Ok(())
    }

    /// Charge tous les états SM-2 en une seule requête SQLite (évite le N+1).
    pub fn load_all_srs_cards(&self) -> HashMap<(String, usize), SrsCardState> {
        let mut map = HashMap::new();
        let Ok(conn) = self.lock_conn() else {
            return map;
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT deck_id, card_index, repetitions, interval_days, ease_factor, due_date, last_reviewed, total_reviews, total_correct
             FROM srs_cards",
        ) else {
            return map;
        };
        if let Ok(rows) = stmt.query_map([], |row| {
            Ok(SrsCardState {
                deck_id: row.get(0)?,
                card_index: row.get::<_, i64>(1)? as usize,
                repetitions: row.get::<_, i64>(2)? as u32,
                interval_days: row.get::<_, i64>(3)? as u32,
                ease_factor: row.get(4)?,
                due_date: row.get(5)?,
                last_reviewed: row.get(6)?,
                total_reviews: row.get::<_, i64>(7)? as u32,
                total_correct: row.get::<_, i64>(8)? as u32,
            })
        }) {
            for st in rows.flatten() {
                map.insert((st.deck_id.clone(), st.card_index), st);
            }
        }
        map
    }

    /// Compte les cartes dues aujourd'hui pour tous les decks en une seule requête SQLite.
    pub fn count_due_cards_by_deck(&self, decks: &[RevisionDeck]) -> (usize, HashMap<String, usize>) {
        let today = Utc::now().date_naive();
        let srs_map = self.load_all_srs_cards();
        let mut total = 0usize;
        let mut per_deck = HashMap::with_capacity(decks.len());
        for deck in decks {
            let mut due = 0usize;
            for idx in 0..deck.items.len() {
                let is_due = match srs_map.get(&(deck.id.clone(), idx)) {
                    None => true,
                    Some(st) => NaiveDate::parse_from_str(&st.due_date, "%Y-%m-%d")
                        .map(|d| d <= today)
                        .unwrap_or(true),
                };
                if is_due {
                    due += 1;
                }
            }
            total += due;
            per_deck.insert(deck.id.clone(), due);
        }
        (total, per_deck)
    }

    /// Compte le nombre de cartes dues aujourd'hui (pour un deck ou tous les decks).
    pub fn count_due_cards(&self, deck_id: Option<&str>) -> usize {
        let decks = self.list_decks().unwrap_or_default();
        let (total, per_deck) = self.count_due_cards_by_deck(&decks);
        match deck_id {
            None => total,
            Some(id) => per_deck.get(id).copied().unwrap_or(0),
        }
    }

    /// Enregistre une session Pomodoro complétée pour une matière.
    pub fn record_study_session(&self, subject: &str, duration_secs: u32) -> Result<(), String> {
        let conn = self.lock_conn()?;
        let id = Uuid::new_v4().simple().to_string();
        let safe_sub = sanitize_segment(subject, "Général");
        conn.execute(
            "INSERT INTO study_sessions (id, subject, duration_secs, completed_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, safe_sub, duration_secs as i64, now_iso()],
        )
        .map_err(|e| format!("Erreur enregistrement session : {e}"))?;
        Ok(())
    }

    /// Calcule les statistiques de progression avec sujets et decks déjà chargés (2 requêtes SQLite au total).
    pub fn compute_subject_progress(
        &self,
        subjects: &[SubjectSummary],
        decks: &[RevisionDeck],
    ) -> Vec<SubjectProgress> {
        let srs_map = self.load_all_srs_cards();
        let mut focus_by_sub: HashMap<String, u32> = HashMap::new();
        if let Ok(conn) = self.lock_conn() {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT lower(subject), COALESCE(SUM(duration_secs), 0) FROM study_sessions GROUP BY lower(subject)",
            ) {
                if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
                    for (sub_low, secs) in rows.flatten() {
                        focus_by_sub.insert(sub_low, secs.max(0) as u32);
                    }
                }
            }
        }
        let today = Utc::now().date_naive();
        let mut out = Vec::with_capacity(subjects.len());

        for sub in subjects {
            let focus_secs = focus_by_sub
                .get(&sub.name.to_lowercase())
                .copied()
                .unwrap_or(0);
            let focus_minutes = focus_secs / 60;

            let mut total_cards = 0usize;
            let mut due_cards = 0usize;
            let mut reviews_sum = 0u32;
            let mut correct_sum = 0u32;

            for d in decks.iter().filter(|d| d.subject.eq_ignore_ascii_case(&sub.name)) {
                total_cards += d.items.len();
                for idx in 0..d.items.len() {
                    if let Some(srs) = srs_map.get(&(d.id.clone(), idx)) {
                        reviews_sum += srs.total_reviews;
                        correct_sum += srs.total_correct;
                        if NaiveDate::parse_from_str(&srs.due_date, "%Y-%m-%d")
                            .map(|dt| dt <= today)
                            .unwrap_or(true)
                        {
                            due_cards += 1;
                        }
                    } else {
                        due_cards += 1;
                    }
                }
            }

            let mastery_pct = if reviews_sum > 0 {
                ((correct_sum * 100) / reviews_sum).min(100)
            } else {
                0
            };

            let cards_up_to_date = if total_cards > 0 {
                (((total_cards.saturating_sub(due_cards)) * 100) / total_cards) as u32
            } else if sub.note_count > 0 {
                40
            } else {
                0
            };
            let focus_score = (focus_minutes * 2).min(100);
            let readiness_pct = ((mastery_pct * 5 + cards_up_to_date * 3 + focus_score * 2) / 10).min(100);

            out.push(SubjectProgress {
                subject: sub.name.clone(),
                note_count: sub.note_count,
                focus_minutes,
                total_cards,
                due_cards,
                mastery_pct,
                readiness_pct,
            });
        }
        out
    }

    /// Calcule les statistiques de progression, Focus et préparation aux examens par matière.
    pub fn get_subject_progress(&self) -> Vec<SubjectProgress> {
        let subjects = self.list_subjects().unwrap_or_default();
        let decks = self.list_decks().unwrap_or_default();
        self.compute_subject_progress(&subjects, &decks)
    }

    /// Remplace le contenu d'un schéma existant dans `assets/`.
    pub fn update_drawing_png(&self, filename: &str, png_bytes: &[u8]) -> Result<bool, String> {
        let Some(path) = self.get_asset_path(filename) else {
            return Ok(false);
        };
        fs::write(&path, png_bytes)
            .map_err(|e| format!("Impossible de mettre à jour l'image {:?} : {e}", path))?;
        Ok(true)
    }

    /// Supprime un asset existant de `assets/`.
    pub fn delete_asset(&self, filename: &str) -> Result<bool, String> {
        let Some(path) = self.get_asset_path(filename) else {
            return Ok(false);
        };
        fs::remove_file(&path)
            .map_err(|e| format!("Impossible de supprimer l'image {:?} : {e}", path))?;
        Ok(true)
    }

    /// Retourne le chemin résolu d'un asset si le nom est valide et reste confiné à `assets/`.
    pub fn get_asset_path(&self, filename: &str) -> Option<PathBuf> {
        if filename.contains("..") || !asset_filename_re().is_match(filename) {
            return None;
        }
        let base = fs::canonicalize(&self.assets_dir).ok()?;
        let candidate = self.assets_dir.join(filename);
        if !candidate.exists() {
            return None;
        }
        let resolved = fs::canonicalize(&candidate).ok()?;
        if !resolved.starts_with(&base) {
            return None;
        }
        Some(resolved)
    }

    // --- Préférences persistantes ---

    /// Charge `settings.json` (retourne les valeurs par défaut si absent ou invalide).
    pub fn get_settings(&self) -> AppSettings {
        let Ok(raw) = fs::read_to_string(&self.settings_path) else {
            return AppSettings::default();
        };
        serde_json::from_str::<AppSettings>(&raw).unwrap_or_default()
    }

    /// Enregistre `settings.json` en JSON formaté UTF-8.
    pub fn save_settings(&self, settings: &AppSettings) -> Result<AppSettings, String> {
        let json = serde_json::to_string_pretty(settings)
            .map_err(|e| format!("Erreur sérialisation settings.json : {e}"))?;
        fs::write(&self.settings_path, json)
            .map_err(|e| format!("Impossible d'écrire settings.json : {e}"))?;
        Ok(settings.clone())
    }
}
