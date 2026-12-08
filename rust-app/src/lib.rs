pub mod audio;
pub mod backup;
pub mod doc_import;
pub mod exporter;
pub mod grammar;
pub mod importer;
pub mod models;
pub mod prompt_builder;
pub mod srs;
pub mod storage;
pub mod syntax;
pub mod templates;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Cursor, Read};

    use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
    use base64::Engine;
    use tempfile::TempDir;
    use zip::ZipArchive;

    use crate::exporter::{
        export_docx, export_html, export_markdown, export_pdf, export_subject_polycopie_docx,
        export_subject_polycopie_pdf, export_txt,
    };
    use crate::backup::{export_full_backup_zip, sync_to_folder};
    use crate::doc_import::import_docx_to_markdown;
    use crate::grammar::{check_grammar, check_grammar_at, mask_markdown_non_prose};
    use crate::importer::extract_revision_decks;
    use crate::models::{
        AppSettings, DeckType, DetailLevel, NoteCreate, NoteKind, NoteUpdate, PromptAction,
        PromptRequest,
    };
    use crate::prompt_builder::{build_document_conversion_prompt, build_prompt};
    use crate::srs::{export_deck_anki_apkg, export_deck_anki_csv, sm2_review};
    use crate::storage::{
        extract_wikilinks, make_excerpt, parse_markdown_file, sanitize_segment, slugify_filename,
        Storage,
    };
    use crate::syntax::{highlight_code_html, highlight_code_lines};
    use crate::templates::all_templates;

    const TINY_PNG_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";

    fn tiny_png_bytes() -> Vec<u8> {
        BASE64_STANDARD
            .decode(TINY_PNG_B64)
            .expect("valid base64 png")
    }

    #[test]
    fn test_subjects_notes_crud_and_path_traversal_safety() {
        let tmp = TempDir::new().unwrap();
        let storage = Storage::new(tmp.path().to_path_buf()).unwrap();

        // Création et liste de matières
        let subj = storage.create_subject("Algorithmique").unwrap();
        assert_eq!(subj.name, "Algorithmique");
        assert_eq!(subj.note_count, 0);

        let dotdot_subj = storage.create_subject("..").unwrap();
        assert_eq!(dotdot_subj.name, "Nouvelle-matiere");

        let evil_subj = storage.create_subject("../../etc/passwd").unwrap();
        assert!(!evil_subj.name.contains('/'));
        assert!(!evil_subj.name.contains('\\'));
        let notes_canon = fs::canonicalize(tmp.path().join("notes")).unwrap();
        let evil_canon = fs::canonicalize(tmp.path().join("notes").join(&evil_subj.name)).unwrap();
        assert_eq!(evil_canon.parent(), Some(notes_canon.as_path()));

        // Création de note + slugification
        let note = storage
            .create_note(&NoteCreate {
                title: "Tri Fusion et Complexité".to_string(),
                subject: "Algorithmique".to_string(),
                content: "# Tri Fusion\n\nComplexité en $O(n \\log n)$.\n".to_string(),
                tags: vec!["algo".to_string(), "tri".to_string()],
                kind: NoteKind::Cours,
            })
            .unwrap();
        assert_eq!(note.id, "Algorithmique/tri-fusion-et-complexite");
        assert!(tmp
            .path()
            .join("notes/Algorithmique/tri-fusion-et-complexite.md")
            .exists());

        // Deuxième note avec le même titre -> suffixe -2
        let note_dup = storage
            .create_note(&NoteCreate {
                title: "Tri Fusion et Complexité".to_string(),
                subject: "Algorithmique".to_string(),
                content: "Variante".to_string(),
                tags: vec![],
                kind: NoteKind::Fiche,
            })
            .unwrap();
        assert_eq!(note_dup.id, "Algorithmique/tri-fusion-et-complexite-2");

        // Lecture
        let fetched = storage.get_note(&note.id).unwrap().unwrap();
        assert!(fetched.content.contains("Complexité"));
        assert_eq!(fetched.tags, vec!["algo", "tri"]);

        // Liste globale et filtrée
        assert_eq!(storage.list_notes(None).unwrap().len(), 2);
        assert_eq!(
            storage.list_notes(Some("Algorithmique")).unwrap().len(),
            2
        );
        assert_eq!(storage.list_notes(Some("Inexistante")).unwrap().len(), 0);

        // Mise à jour contenu + déplacement vers une autre matière
        let updated = storage
            .update_note(
                &note.id,
                &NoteUpdate {
                    subject: Some("Structures".to_string()),
                    content: Some("# Tri Fusion\n\nAlgorithme diviser pour régner.\n".to_string()),
                    tags: Some(vec!["algo".to_string(), "examen".to_string()]),
                    ..Default::default()
                },
            )
            .unwrap()
            .unwrap();
        assert_eq!(updated.id, "Structures/tri-fusion-et-complexite");
        assert!(updated.content.contains("diviser pour régner"));
        assert!(storage.get_note(&note.id).unwrap().is_none());

        // Protection contre le path traversal sur les notes et assets
        assert!(storage.get_note("../etc/passwd").is_err());
        assert!(storage.get_note("Algorithmique/../../secret").is_err());
        assert!(storage.get_note("/etc/passwd").is_err());
        assert!(storage.get_note("sans-slash").is_err());
        assert!(storage
            .update_note("../secret", &NoteUpdate::default())
            .is_err());
        assert!(storage.delete_note("../secret").is_err());
        assert!(storage.get_asset_path("../notes/test.md").is_none());
        assert!(storage.get_asset_path("sub/image.png").is_none());
        assert!(storage.get_asset_path("script.sh").is_none());

        // Suppression
        assert!(storage.delete_note(&updated.id).unwrap());
        assert!(storage.get_note(&updated.id).unwrap().is_none());
        assert!(!storage.delete_note(&updated.id).unwrap());
    }

    #[test]
    fn test_slugify_sanitize_excerpt_and_yaml_frontmatter_compat() {
        assert_eq!(
            slugify_filename("Tri Fusion & Complexité — Édition 2"),
            "tri-fusion-complexite-edition-2"
        );
        assert_eq!(slugify_filename("!!!"), "note");
        assert_eq!(sanitize_segment("..", "fallback"), "fallback");
        assert_eq!(sanitize_segment("  Maths / Algo  ", "def"), "Maths - Algo");

        let excerpt = make_excerpt("# Titre\n\n```rust\nlet x = 1;\n```\n\nUn **texte** simple.", 30);
        assert_eq!(excerpt, "Titre Un texte simple.");

        // Compatibilité stricte avec un fichier .md produit par l'app Python
        let python_md = "---\ntitle: Bienvenue & Guide\nsubject: Exemple\ntags:\n- guide\n- markdown\nkind: cours\ncreated_at: '2026-12-04T08:00:00+00:00'\nupdated_at: '2026-12-04T09:18:07+00:00'\n---\n\n# Contenu\n";
        let (meta, body) = parse_markdown_file(python_md);
        assert_eq!(meta.title.as_deref(), Some("Bienvenue & Guide"));
        assert_eq!(meta.tags, vec!["guide", "markdown"]);
        assert_eq!(body, "# Contenu\n");

        // Frontmatter YAML invalide ou partiel -> repli propre via #[serde(default)]
        let (broken_meta, broken_body) =
            parse_markdown_file("---\n: invalid: [yaml\n---\n\nCorps intact");
        assert!(broken_meta.title.is_none());
        assert_eq!(broken_body, "Corps intact");
    }

    #[test]
    fn test_fts5_search_french_diacritics_and_reindex() {
        let tmp = TempDir::new().unwrap();
        let storage = Storage::new(tmp.path().to_path_buf()).unwrap();

        storage
            .create_note(&NoteCreate {
                title: "Algèbre Linéaire".to_string(),
                subject: "Maths".to_string(),
                content: "Une matrice inversible possède un déterminant non nul.".to_string(),
                tags: vec!["matrice".to_string(), "déterminant".to_string()],
                kind: NoteKind::Cours,
            })
            .unwrap();

        let results = storage.search_notes("algebre determinant", 30).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "Algèbre Linéaire");
        assert_eq!(results[0].subject, "Maths");

        // Requête vide / ponctuation seule
        assert!(storage.search_notes("   ---   ", 10).unwrap().is_empty());

        // Écriture directe sur disque puis réindexation
        let ext_dir = tmp.path().join("notes").join("Réseau");
        fs::create_dir_all(&ext_dir).unwrap();
        fs::write(
            ext_dir.join("tcp.md"),
            "---\ntitle: Protocole TCP\nsubject: Réseau\ntags: []\nkind: fiche\n---\n\nContrôle de congestion.\n",
        )
        .unwrap();
        let indexed = storage.reindex_all().unwrap();
        assert_eq!(indexed, 2);
        let net_res = storage.search_notes("congestion", 10).unwrap();
        assert_eq!(net_res.len(), 1);
        assert_eq!(net_res[0].id, "Réseau/tcp");
    }

    #[test]
    fn test_prompt_generation_multi_course_selection_and_convert_doc() {
        let tmp = TempDir::new().unwrap();
        let storage = Storage::new(tmp.path().to_path_buf()).unwrap();

        let n1 = storage
            .create_note(&NoteCreate {
                title: "Chapitre 1 SQL".to_string(),
                subject: "BDD".to_string(),
                content: "SELECT * FROM etudiants;".to_string(),
                tags: vec!["sql".to_string()],
                kind: NoteKind::Cours,
            })
            .unwrap();
        let n2 = storage
            .create_note(&NoteCreate {
                title: "Chapitre 2 Jointures".to_string(),
                subject: "BDD".to_string(),
                content: "INNER JOIN et LEFT JOIN.".to_string(),
                tags: vec![],
                kind: NoteKind::Cours,
            })
            .unwrap();

        let req = PromptRequest {
            note_ids: vec![n1.id.clone(), n2.id.clone()],
            selected_text: "LEFT JOIN garde toutes les lignes de gauche".to_string(),
            selected_source_title: "Chapitre 2 Jointures".to_string(),
            actions: vec![
                PromptAction::Summary,
                PromptAction::Flashcards,
                PromptAction::Qcm,
                PromptAction::Question,
            ],
            custom_question: "Quelle est la différence entre INNER JOIN et LEFT JOIN ?".to_string(),
            detail_level: DetailLevel::Concis,
            study_level: "BUT Informatique".to_string(),
            strict_course_only: true,
            flashcards_count: 8,
            qcm_count: 6,
            ..Default::default()
        };

        let resp = build_prompt(&req, &[n1, n2]);
        assert!(resp.prompt.contains("BUT Informatique"));
        assert!(resp.prompt.contains("CONTRAINTE STRICTE"));
        assert!(resp.prompt.contains("<extrait_selectionne"));
        assert!(resp.prompt.contains("Chapitre 1 SQL"));
        assert!(resp.prompt.contains("Chapitre 2 Jointures"));
        assert!(resp.prompt.contains("\"type\": \"flashcards\""));
        assert!(resp.prompt.contains("\"type\": \"qcm\""));
        assert!(resp.prompt.contains("INNER JOIN et LEFT JOIN"));
        assert_eq!(resp.char_count, resp.prompt.chars().count());
        assert!(resp.estimated_tokens > 0);
        assert_eq!(resp.sources.len(), 3);

        // Conversion document PDF/DOCX
        let conv_exact =
            build_document_conversion_prompt("BUT Informatique", true, "Garde les exercices");
        assert!(conv_exact.prompt.contains("PDF, DOCX"));
        assert!(conv_exact.prompt.contains("LaTeX"));
        assert!(conv_exact.prompt.contains("Fidélité maximale"));
        assert!(conv_exact.prompt.contains("Garde les exercices"));

        let conv_clean = build_document_conversion_prompt("BUT / Licence", false, "");
        assert!(conv_clean.prompt.contains("Nettoyage léger"));
    }

    #[test]
    fn test_import_flashcards_qcm_json_and_qr_fallback() {
        let tmp = TempDir::new().unwrap();
        let storage = Storage::new(tmp.path().to_path_buf()).unwrap();

        let gemini_reply = r#"
Voici tes révisions basées sur le cours !

```json
{
  "type": "flashcards",
  "title": "Bases SQL",
  "items": [
    {"front": "Que fait LEFT JOIN ?", "back": "Retourne toutes les lignes de la table de gauche."},
    {"q": "Que fait GROUP BY ?", "reponse": "Regroupe les lignes ayant des valeurs identiques."}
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
    },
    {
      "question": "Index invalide borné à 0 ?",
      "options": ["A", "B"],
      "answer_index": 99
    }
  ]
}
```
"#;

        let decks = extract_revision_decks(gemini_reply);
        assert_eq!(decks.len(), 2);
        assert_eq!(decks[0].0, DeckType::Flashcards);
        assert_eq!(decks[0].1, "Bases SQL");
        assert_eq!(decks[0].2.len(), 2);
        assert_eq!(decks[1].0, DeckType::Qcm);
        assert_eq!(decks[1].1, "Quiz SQL");
        assert_eq!(decks[1].2[0]["answer_index"], 1);
        assert_eq!(decks[1].2[1]["answer_index"], 0);

        // Persistance SQLite des decks
        for (dtype, title, items) in &decks {
            storage
                .save_deck(title, "BDD", *dtype, &["BDD/sql".to_string()], items)
                .unwrap();
        }
        let saved = storage.list_decks().unwrap();
        assert_eq!(saved.len(), 2);
        assert!(storage.delete_deck(&saved[0].id).unwrap());
        assert_eq!(storage.list_decks().unwrap().len(), 1);

        // JSON brut sans blocs ```json
        let raw_json = r#"{"title": "Brut", "items": [{"front": "F1", "back": "B1"}]}"#;
        let raw_decks = extract_revision_decks(raw_json);
        assert_eq!(raw_decks.len(), 1);
        assert_eq!(raw_decks[0].0, DeckType::Flashcards);

        // Fallback Markdown Q: / R:
        let qr_md = "**Q1:** Qu'est-ce qu'une clé primaire ?\n**R1:** Un identifiant unique.\n\nQuestion 2 : Que signifie SQL ?\nRéponse 2 : Structured Query Language.";
        let qr_decks = extract_revision_decks(qr_md);
        assert_eq!(qr_decks.len(), 1);
        assert_eq!(qr_decks[0].0, DeckType::Flashcards);
        assert_eq!(qr_decks[0].1, "Flashcards importées");
        assert_eq!(qr_decks[0].2.len(), 2);
        assert_eq!(qr_decks[0].2[0]["front"], "Qu'est-ce qu'une clé primaire ?");
        assert_eq!(qr_decks[0].2[0]["back"], "Un identifiant unique.");
    }

    #[test]
    fn test_settings_persistence_across_restart() {
        let tmp = TempDir::new().unwrap();
        let s1 = Storage::new(tmp.path().to_path_buf()).unwrap();

        let defaults = s1.get_settings();
        assert_eq!(defaults.theme, "light");
        assert_eq!(defaults.draw_width, 4);
        assert!(defaults.draw_grid);

        let updated = AppSettings {
            theme: "color".to_string(),
            view_mode: "split".to_string(),
            sidebar_collapsed: true,
            collapsed_subjects: vec!["Maths".to_string()],
            last_note_id: Some("Maths/algebre".to_string()),
            grammar_lang: "en".to_string(),
            symbol_mode: "latex".to_string(),
            symbol_cat: "info".to_string(),
            ai_detail: DetailLevel::Approfondi,
            ai_level: "BUT 2".to_string(),
            ai_strict_only: true,
            convert_fidelity: "clean".to_string(),
            draw_color: "#2383e2".to_string(),
            draw_width: 9,
            draw_grid: false,
            show_outline: true,
            focus_mode: true,
            pomodoro_sessions: 3,
            pinned_note_ids: vec!["Maths/algebre".to_string()],
            open_tab_ids: vec!["Maths/algebre".to_string(), "Algo/tri".to_string()],
            export_dir: Some("/home/maxime/Downloads".to_string()),
            sync_dir: Some("/tmp/cahier-sync".to_string()),
            editor_font_size: 16,
            reading_width: 920,
            high_contrast: true,
            dyslexia_mode: true,
            ..Default::default()
        };
        s1.save_settings(&updated).unwrap();
        assert!(tmp.path().join("settings.json").exists());

        // Nouvelle instance simulant un redémarrage
        let s2 = Storage::new(tmp.path().to_path_buf()).unwrap();
        assert_eq!(s2.get_settings(), updated);

        // Désérialisation partielle via #[serde(default)]
        fs::write(tmp.path().join("settings.json"), r#"{"theme": "dark"}"#).unwrap();
        let partial = s2.get_settings();
        assert_eq!(partial.theme, "dark");
        assert_eq!(partial.grammar_lang, "fr");
        assert_eq!(partial.draw_width, 4);
    }

    #[test]
    fn test_drawing_assets_save_update_delete() {
        let tmp = TempDir::new().unwrap();
        let storage = Storage::new(tmp.path().to_path_buf()).unwrap();
        let png = tiny_png_bytes();

        let filename = storage.save_drawing_png(&png).unwrap();
        assert!(filename.starts_with("schema-") && filename.ends_with(".png"));

        let path = storage.get_asset_path(&filename).unwrap();
        let disk_bytes = fs::read(&path).unwrap();
        assert!(disk_bytes.starts_with(b"\x89PNG"));

        let updated_bytes = b"\x89PNG\r\n\x1a\nFAKE_UPDATED".to_vec();
        assert!(storage
            .update_drawing_png(&filename, &updated_bytes)
            .unwrap());
        assert_eq!(fs::read(&path).unwrap(), updated_bytes);

        assert!(storage.delete_asset(&filename).unwrap());
        assert!(storage.get_asset_path(&filename).is_none());
        assert!(!storage.delete_asset(&filename).unwrap());
    }

    #[test]
    fn test_grammar_masking_preserves_length_and_newlines() {
        let raw = "Voici une formule $x^2 + y^2$ et du `code` et un bloc:\n```python\nx = 1 # café\n```\nBloc math:\n$$\n\\sum_{i=1}^n i\n$$\nLien https://example.com/cours?x=1 fin du texte avec accents éàù.";
        let masked = mask_markdown_non_prose(raw);

        assert_eq!(masked.chars().count(), raw.chars().count());
        assert_eq!(masked.matches('\n').count(), raw.matches('\n').count());
        assert!(!masked.contains("x^2"));
        assert!(!masked.contains("python"));
        assert!(!masked.contains("café"));
        assert!(!masked.contains("sum_{i=1}"));
        assert!(!masked.contains("https://"));
        assert!(!masked.contains("`code`"));
        assert!(masked.contains("Voici une formule"));
        assert!(masked.contains("fin du texte avec accents éàù."));

        // Vérification sans réseau quand le texte ne contient aucune prose
        let only_code = check_grammar("```rust\nlet x = 1;\n```", "fr");
        assert!(!only_code.offline);
        assert!(only_code.matches.is_empty());

        // Repli offline propre si le endpoint est indisponible
        let offline_res = check_grammar_at("Bonjour tout le monde", "fr", "http://127.0.0.1:9/unreachable");
        assert!(offline_res.offline);
        assert!(offline_res.matches.is_empty());
        assert!(offline_res.error.is_some());
    }

    #[test]
    fn test_export_pdf_docx_html_md_txt() {
        let tmp = TempDir::new().unwrap();
        let storage = Storage::new(tmp.path().to_path_buf()).unwrap();
        let filename = storage.save_drawing_png(&tiny_png_bytes()).unwrap();

        let content = format!(
            "## Introduction générale\n\n\
             Un graphe **orienté** avec *italique* et `O(V + E)` → coût optimal.\n\n\
             > Théorème : La somme des degrés vaut $2|E|$.\n\n\
             - Sommets\n\
             - Arêtes\n\n\
             1. Étape une\n\
             2. Étape deux\n\n\
             | Algorithme | Complexité |\n\
             | --- | --- |\n\
             | BFS | O(V + E) |\n\n\
             ```python\nprint('ok')\n```\n\n\
             ![Graphe orienté](/api/assets/{filename})\n"
        );

        let note = storage
            .create_note(&NoteCreate {
                title: "Cours Graphes & Complexité".to_string(),
                subject: "Algo".to_string(),
                content,
                tags: vec!["algo".to_string(), "graphes".to_string()],
                kind: NoteKind::Cours,
            })
            .unwrap();

        // Markdown
        let md_bytes = export_markdown(&note);
        let md_str = String::from_utf8(md_bytes).unwrap();
        assert!(md_str.contains("# Cours Graphes & Complexité"));
        assert!(md_str.contains("Tags : algo, graphes"));

        // TXT
        let txt_bytes = export_txt(&note);
        let txt_str = String::from_utf8(txt_bytes).unwrap();
        assert!(txt_str.contains("COURS GRAPHES & COMPLEXITÉ"));
        assert!(!txt_str.contains("**orienté**"));
        assert!(txt_str.contains("orienté"));

        // HTML (image base64 embarquée)
        let html_bytes = export_html(&note, &storage);
        let html_str = String::from_utf8(html_bytes).unwrap();
        assert!(html_str.contains("data:image/png;base64,"));
        assert!(html_str.contains("<strong>orienté</strong>"));
        assert!(html_str.contains("<table>"));

        // DOCX (archive ZIP OOXML complète avec word/document.xml et word/media/)
        let docx_bytes = export_docx(&note, &storage).unwrap();
        assert!(docx_bytes.starts_with(b"PK"));
        let mut archive = ZipArchive::new(Cursor::new(&docx_bytes)).unwrap();
        for required in [
            "[Content_Types].xml",
            "_rels/.rels",
            "word/document.xml",
            "word/_rels/document.xml.rels",
            "word/styles.xml",
            "word/media/image1.png",
        ] {
            assert!(
                archive.by_name(required).is_ok(),
                "Entrée DOCX manquante : {required}"
            );
        }
        let mut doc_xml = String::new();
        archive
            .by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut doc_xml)
            .unwrap();
        assert!(doc_xml.contains("<w:drawing>"));
        assert!(doc_xml.contains("<w:tbl>"));
        assert!(doc_xml.contains("Cours Graphes &amp; Complexité"));

        // PDF 1.4 pur Rust
        let pdf_bytes = export_pdf(&note, &storage).unwrap();
        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
        let pdf_lossy = String::from_utf8_lossy(&pdf_bytes);
        assert!(pdf_lossy.contains("/Encoding /WinAnsiEncoding"));
        assert!(pdf_lossy.contains("/Subtype /Image"));
        assert!(pdf_lossy.contains("xref"));
        assert!(pdf_lossy.ends_with("%%EOF\n"));
    }

    #[test]
    fn test_python_data_dir_compatibility_and_multipage_pdf() {
        let tmp = TempDir::new().unwrap();
        let notes_ia = tmp.path().join("notes").join("IA");
        let assets = tmp.path().join("assets");
        fs::create_dir_all(&notes_ia).unwrap();
        fs::create_dir_all(&assets).unwrap();

        fs::write(
            assets.join("schema-20261204-134015-0b0030.png"),
            tiny_png_bytes(),
        )
        .unwrap();
        fs::write(
            notes_ia.join("cours.md"),
            "---\ntitle: Cours d'IA\nsubject: IA\ntags: []\nkind: cours\ncreated_at: '2026-12-04T13:05:58+00:00'\nupdated_at: '2026-12-04T14:08:43+00:00'\n---\n\n### Perception\u{00a0}: NA + règle application\n* on prédit → erreur → ajustement w\n\n![Schéma xor](/api/assets/schema-20261204-134015-0b0030.png)\n",
        )
        .unwrap();
        fs::write(
            tmp.path().join("settings.json"),
            r##"{
  "theme": "light",
  "view_mode": "split",
  "sidebar_collapsed": false,
  "collapsed_subjects": ["Qdev"],
  "last_note_id": "IA/cours",
  "grammar_lang": "fr",
  "symbol_mode": "unicode",
  "symbol_cat": "info",
  "ai_detail": "standard",
  "ai_level": "BUT / Licence",
  "ai_strict_only": false,
  "convert_fidelity": "exact",
  "draw_color": "#2f2f2f",
  "draw_width": 4,
  "draw_grid": true
}"##,
        )
        .unwrap();

        let storage = Storage::new(tmp.path().to_path_buf()).unwrap();
        let subjects = storage.list_subjects().unwrap();
        assert_eq!(subjects.len(), 1);
        assert_eq!(subjects[0].name, "IA");
        assert_eq!(subjects[0].note_count, 1);

        let note = storage.get_note("IA/cours").unwrap().unwrap();
        assert_eq!(note.title, "Cours d'IA");
        assert_eq!(note.created_at, "2026-12-04T13:05:58+00:00");
        assert!(storage.search_notes("ajustement", 10).unwrap().len() == 1);

        let settings = storage.get_settings();
        assert_eq!(settings.view_mode, "split");
        assert_eq!(settings.last_note_id.as_deref(), Some("IA/cours"));
        assert_eq!(settings.collapsed_subjects, vec!["Qdev"]);

        // Export PDF multi-pages avec caractères WinAnsi et hors WinAnsi
        let long_body = (0..80)
            .map(|i| format!("Paragraphe numéro {i} avec accents éàùçœ€ et flèche → test.\n"))
            .collect::<Vec<_>>()
            .join("\n");
        let long_note = storage
            .create_note(&NoteCreate {
                title: "Long Cours".to_string(),
                subject: "IA".to_string(),
                content: long_body,
                tags: vec![],
                kind: NoteKind::Cours,
            })
            .unwrap();
        let pdf = export_pdf(&long_note, &storage).unwrap();
        let pdf_str = String::from_utf8_lossy(&pdf);
        assert!(pdf_str.contains("/Count 2") || pdf_str.contains("/Count 3") || pdf_str.contains("/Count 4"));
    }

    #[test]
    fn test_syntax_highlighting_and_templates() {
        let lines = highlight_code_lines("def fib(n):\n    return n\n", "python", false);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].iter().any(|s| s.text.contains("def")));

        let html = highlight_code_html("fn main() { let x = 42; }", "rust");
        assert!(html.contains("<span style=\"color:#"));
        assert!(html.contains("main"));

        let tpls = all_templates();
        assert!(tpls.len() >= 5);
        assert!(tpls.iter().any(|t| t.id == "tp" && t.content.contains("- [ ]")));
    }

    #[test]
    fn test_srs_sm2_and_anki_exports() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        let s1 = sm2_review(None, "deck1", 0, 4, today);
        assert_eq!(s1.repetitions, 1);
        assert_eq!(s1.interval_days, 1);
        let s2 = sm2_review(Some(&s1), "deck1", 0, 4, today);
        assert_eq!(s2.repetitions, 2);
        assert_eq!(s2.interval_days, 6);
        let reset = sm2_review(Some(&s2), "deck1", 0, 0, today);
        assert_eq!(reset.repetitions, 0);
        assert_eq!(reset.interval_days, 1);

        let deck = crate::models::RevisionDeck {
            id: "d1".to_string(),
            title: "Révisions IA".to_string(),
            subject: "IA".to_string(),
            deck_type: DeckType::Flashcards,
            source_note_ids: vec![],
            items: vec![serde_json::json!({"front": "Qu'est-ce qu'un perceptron ?", "back": "Un classifieur linéaire."})],
            created_at: "2026-12-05T00:00:00Z".to_string(),
        };
        let csv = String::from_utf8(export_deck_anki_csv(&deck)).unwrap();
        assert!(csv.contains("perceptron\tUn classifieur linéaire.\tIA") || csv.contains("Qu'est-ce qu'un perceptron ?\t"));

        let apkg = export_deck_anki_apkg(&deck).unwrap();
        assert!(apkg.starts_with(b"PK"));
        let mut archive = ZipArchive::new(Cursor::new(&apkg)).unwrap();
        assert!(archive.by_name("collection.anki2").is_ok());
        assert!(archive.by_name("media").is_ok());
    }

    #[test]
    fn test_trash_rename_subject_backlinks_polycopie_docx_import_and_backup() {
        let tmp = TempDir::new().unwrap();
        let storage = Storage::new(tmp.path().to_path_buf()).unwrap();

        let math_note = storage
            .create_note(&NoteCreate {
                title: "Vecteurs".to_string(),
                subject: "Maths".to_string(),
                content: "Produit scalaire et normes.\n\n> [!THEOREME] Cauchy-Schwarz\n> $|u \\cdot v| \\le \\|u\\|\\|v\\|$\n\n- [x] Relu\n".to_string(),
                tags: vec!["algebre".to_string()],
                kind: NoteKind::Cours,
            })
            .unwrap();
        let ia_note = storage
            .create_note(&NoteCreate {
                title: "Perceptron".to_string(),
                subject: "IA".to_string(),
                content: "Voir [[Vecteurs]] pour le produit scalaire.\n\n| Entrée | Poids |\n| --- | --- |\n| x1 | w1 |\n".to_string(),
                tags: vec!["ia".to_string()],
                kind: NoteKind::Cours,
            })
            .unwrap();

        // Wikilinks & backlinks
        assert_eq!(extract_wikilinks(&ia_note.content), vec!["Vecteurs"]);
        let backlinks = storage.find_backlinks(&math_note);
        assert_eq!(backlinks.len(), 1);
        assert_eq!(backlinks[0].title, "Perceptron");

        // Trash & restore
        let trashed = storage.move_note_to_trash(&ia_note.id).unwrap().unwrap();
        assert_eq!(storage.list_trash().unwrap().len(), 1);
        assert!(storage.get_note(&ia_note.id).unwrap().is_none());
        let restored = storage.restore_trash_item(&trashed.id).unwrap().unwrap();
        assert_eq!(restored, ia_note.id);
        assert!(storage.get_note(&ia_note.id).unwrap().is_some());

        // Rename subject
        let moved = storage.rename_subject("IA", "Intelligence Artificielle").unwrap();
        assert_eq!(moved.len(), 1);
        let renamed_note = storage.get_note(&moved[0].1).unwrap().unwrap();
        assert_eq!(renamed_note.subject, "Intelligence Artificielle");

        // Polycopié PDF + DOCX & local DOCX roundtrip import
        let poly_pdf = export_subject_polycopie_pdf("Maths", &[math_note.clone()], &storage).unwrap();
        assert!(poly_pdf.starts_with(b"%PDF-1.4"));
        let poly_docx = export_subject_polycopie_docx("Maths", &[math_note], &storage).unwrap();
        let docx_file = tmp.path().join("poly.docx");
        fs::write(&docx_file, &poly_docx).unwrap();
        let (imp_title, imp_md) = import_docx_to_markdown(&docx_file).unwrap();
        assert_eq!(imp_title, "poly");
        assert!(imp_md.contains("Cauchy-Schwarz") || imp_md.contains("Vecteurs"));

        // Backup ZIP & Sync folder
        let zip_dest = tmp.path().join("backup.zip");
        let zipped = export_full_backup_zip(tmp.path(), &zip_dest).unwrap();
        assert!(zipped >= 2);
        assert!(zip_dest.is_file());
        let sync_dest = tmp.path().join("cloud");
        let synced = sync_to_folder(tmp.path(), &sync_dest).unwrap();
        assert!(synced >= 2);
        assert!(sync_dest.join("notes/Maths/vecteurs.md").is_file());
    }

    #[test]
    fn test_incremental_sync_and_merged_syntax_spans() {
        let tmp = TempDir::new().unwrap();
        let storage = Storage::new(tmp.path().to_path_buf()).unwrap();
        let note = storage
            .create_note(&NoteCreate {
                title: "Complexite".to_string(),
                subject: "Algo".to_string(),
                content: "Initial content alpha.".to_string(),
                tags: vec!["algo".to_string()],
                kind: NoteKind::Cours,
            })
            .unwrap();

        // Deuxième ouverture : même fingerprint, doit détecter 1 note et permettre la recherche
        drop(storage);
        let storage2 = Storage::new(tmp.path().to_path_buf()).unwrap();
        assert_eq!(storage2.sync_index_incremental().unwrap(), 1);
        assert_eq!(storage2.search_notes("alpha", 10).unwrap().len(), 1);

        // Modification externe directe sur disque (taille différente) : sync_index_incremental met à jour FTS5
        let note_path = tmp.path().join("notes/Algo/complexite.md");
        fs::write(
            &note_path,
            "---\ntitle: Complexite\nsubject: Algo\nkind: cours\n---\n\nNouveau mot clef omega_unique.\n",
        )
        .unwrap();
        assert_eq!(storage2.sync_index_incremental().unwrap(), 1);
        assert_eq!(storage2.search_notes("omega_unique", 10).unwrap().len(), 1);
        assert_eq!(storage2.search_notes("alpha", 10).unwrap().len(), 0);
        assert_eq!(note.subject, "Algo");

        // Vérifier que les spans consécutifs de même couleur sont bien fusionnés
        let spans = crate::syntax::highlight_code_lines("x = 123 + 456  # un commentaire long", "python", false);
        assert_eq!(spans.len(), 1);
        assert!(!spans[0].is_empty());
        for pair in spans[0].windows(2) {
            assert_ne!(
                (pair[0].r, pair[0].g, pair[0].b),
                (pair[1].r, pair[1].g, pair[1].b),
                "Deux spans adjacents ne devraient pas avoir la même couleur"
            );
        }
    }

    #[test]
    fn test_custom_gemini_base_prompt_settings_and_audio_delete() {
        let tmp = TempDir::new().unwrap();
        let storage = Storage::new(tmp.path().to_path_buf()).unwrap();

        let mut settings = storage.get_settings();
        settings.gemini_base_prompt = "Coach {niveau} ultra concis en français.".to_string();
        settings.pomodoro_work_mins = 40;
        settings.pomodoro_break_mins = 10;
        settings.default_flashcards_count = 12;
        settings.default_qcm_count = 9;
        storage.save_settings(&settings).unwrap();

        let reloaded = storage.get_settings();
        assert_eq!(reloaded.gemini_base_prompt, settings.gemini_base_prompt);
        assert_eq!(reloaded.pomodoro_work_mins, 40);
        assert_eq!(reloaded.pomodoro_break_mins, 10);
        assert_eq!(reloaded.default_flashcards_count, 12);
        assert_eq!(reloaded.default_qcm_count, 9);

        let resp = build_prompt(
            &PromptRequest {
                study_level: "Master 1".to_string(),
                base_prompt: reloaded.gemini_base_prompt.clone(),
                actions: vec![PromptAction::Summary],
                ..Default::default()
            },
            &[],
        );
        assert!(resp
            .prompt
            .starts_with("Coach Master 1 ultra concis en français."));

        // Vérifier création et suppression de mémos vocaux (.wav et .webm)
        let wav_path = storage.assets_dir.join("memo-test.wav");
        let webm_path = storage.assets_dir.join("memo-test.webm");
        fs::write(&wav_path, b"RIFFDATA").unwrap();
        fs::write(&webm_path, b"WEBMDATA").unwrap();
        assert!(storage.delete_asset("memo-test.wav").unwrap());
        assert!(storage.delete_asset("memo-test.webm").unwrap());
        assert!(!wav_path.exists());
        assert!(!webm_path.exists());
    }
}
