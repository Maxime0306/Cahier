use crate::models::{
    DetailLevel, NoteDetail, PromptAction, PromptRequest, PromptResponse, PromptSourceInfo,
};

pub const DEFAULT_GEMINI_BASE_PROMPT: &str = "Tu es un tuteur pédagogique expert pour un étudiant de niveau {niveau}.\nRéponds en français, de manière claire, structurée et directement exploitable.\nUtilise le format Markdown : titres hiérarchiques (##, ###), listes, blocs de code avec langage précisé, et formules mathématiques en LaTeX ($...$ en ligne, $$...$$ en bloc).";

fn detail_instruction(level: DetailLevel) -> &'static str {
    match level {
        DetailLevel::Concis => {
            "Sois très synthétique : va droit à l'essentiel avec des listes à puces courtes."
        }
        DetailLevel::Standard => {
            "Équilibre clarté et précision : explique les concepts clés avec des exemples concrets."
        }
        DetailLevel::Approfondi => {
            "Développe en profondeur : inclus nuances, démonstrations ou cas limites importants."
        }
    }
}

fn estimate_tokens(char_count: usize) -> usize {
    let q = char_count / 4;
    let r = char_count % 4;
    let rounded = if r > 2 || (r == 2 && q % 2 == 1) {
        q + 1
    } else {
        q
    };
    rounded.max(1)
}

/// Génère un prompt général optimisé pour Gemini 4 Hydrogen (mode low) afin de
/// convertir un document joint (PDF, DOCX, PPTX, diapos, scan) en Markdown propre.
pub fn build_document_conversion_prompt(
    study_level: &str,
    keep_exact: bool,
    extra: &str,
) -> PromptResponse {
    let fidelity_rule = if keep_exact {
        "Fidélité maximale : conserve l'intégralité des notions, définitions, exemples, formules et détails du document sans résumer ni omettre de partie."
    } else {
        "Nettoyage léger : conserve toutes les notions importantes, supprime les redondances de diapositives et reformule les phrases incomplètes pour obtenir un cours fluide."
    };

    let mut lines = vec![
        format!("Tu es un assistant de mise en forme de cours universitaires (niveau {study_level})."),
        "Convertis le document joint (PDF, DOCX, diaporama ou image de cours) en un fichier Markdown propre, structuré et directement utilisable dans un outil de prise de notes.".to_string(),
        String::new(),
        "## Règles de conversion (strictes)".to_string(),
        format!("1. {fidelity_rule}"),
        "2. Hiérarchie des titres : utilise `#` pour le titre principal du cours, puis `##` et `###` pour les sections et sous-sections.".to_string(),
        "3. Formules mathématiques : convertis TOUTES les formules en LaTeX valide (`$...$` en ligne, `$$...$$` pour les équations centrées).".to_string(),
        "4. Code informatique : place chaque extrait dans un bloc de code clôturé avec le langage précisé (ex. ```python, ```sql, ```c, ```java).".to_string(),
        "5. Tableaux et listes : reproduis les tableaux en syntaxe Markdown standard (`| col | col |`) et les énumérations en listes claires (`-` ou `1.`).".to_string(),
        "6. Définitions et points clés : mets en **gras** les termes importants et utilise des citations (`>`) pour les théorèmes, définitions ou remarques importantes.".to_string(),
        "7. Éléments visuels / schémas : si le document contient un schéma ou graphique important, décris-le brièvement entre crochets (ex. `> [Schéma : ...]`).".to_string(),
        "8. Supprime les éléments parasites (numéros de page, en-têtes/pieds de page répétitifs, filigranes).".to_string(),
        "9. Format de sortie : renvoie UNIQUEMENT le contenu Markdown final, sans phrase d'introduction ni conclusion autour, afin que je puisse le copier-coller directement dans mon cours.".to_string(),
    ];

    let extra_trimmed = extra.trim();
    if !extra_trimmed.is_empty() {
        lines.push(String::new());
        lines.push("## Consigne supplémentaire".to_string());
        lines.push(extra_trimmed.to_string());
    }

    let prompt_text = format!("{}\n", lines.join("\n").trim());
    let char_count = prompt_text.chars().count();

    PromptResponse {
        prompt: prompt_text,
        char_count,
        estimated_tokens: estimate_tokens(char_count),
        sources: Vec::new(),
    }
}

/// Génère un prompt structuré et sans ambiguïté, spécialement optimisé pour
/// Gemini 4 Hydrogen en mode `low`.
pub fn build_prompt(request: &PromptRequest, notes: &[NoteDetail]) -> PromptResponse {
    let mut actions = request.actions.clone();
    if actions.is_empty() && !request.custom_question.trim().is_empty() {
        actions.push(PromptAction::Question);
    }
    if actions.is_empty() {
        actions.push(PromptAction::Summary);
    }

    let mut lines: Vec<String> = Vec::new();

    // 1. Rôle et cadre général (clair et direct pour Hydrogen Low)
    let base_tpl = if request.base_prompt.trim().is_empty() {
        DEFAULT_GEMINI_BASE_PROMPT
    } else {
        request.base_prompt.trim()
    };
    let resolved_base = base_tpl.replace("{niveau}", &request.study_level);
    lines.push(resolved_base);
    lines.push(detail_instruction(request.detail_level).to_string());

    if request.strict_course_only {
        lines.push(
            "CONTRAINTE STRICTE : Appuie-toi UNIQUEMENT sur les ressources de cours fournies ci-dessous. Si une information manque, indique-le explicitement sans inventer.".to_string(),
        );
    } else {
        lines.push(
            "Appuie-toi prioritairement sur les ressources de cours fournies ci-dessous, et complète brièvement si nécessaire pour clarifier un point.".to_string(),
        );
    }

    // 2. Tâches demandées (numérotées pour guider Hydrogen Low étape par étape)
    lines.push(String::new());
    lines.push("## Tâches à réaliser (dans cet ordre exact)".to_string());
    let mut step = 1usize;

    if actions.contains(&PromptAction::Structure) {
        lines.push(format!(
            "{step}. **Structurer et nettoyer les notes** : Réorganise les notes brutes en un cours propre (plan logique H2/H3, définitions mises en gras, correction des fautes, mise en forme propre du code et du LaTeX) sans perdre d'information technique."
        ));
        step += 1;
    }

    if actions.contains(&PromptAction::Summary) {
        lines.push(format!(
            "{step}. **Fiche de révision synthétique** : Produis une fiche claire contenant : (a) L'essentiel à retenir, (b) Les définitions / formules / syntaxes clés, (c) Les pièges fréquents ou points d'attention en examen."
        ));
        step += 1;
    }

    if actions.contains(&PromptAction::Explain) {
        lines.push(format!(
            "{step}. **Explication et reformulation pédagogique** : Explique le contenu sélectionné en 3 temps : (a) Intuition simple / analogie, (b) Explication rigoureuse étape par étape (avec formules LaTeX ou trace de code si pertinent), (c) Exemple concret d'application."
        ));
        step += 1;
    }

    if actions.contains(&PromptAction::Question) || !request.custom_question.trim().is_empty() {
        let q_text = if request.custom_question.trim().is_empty() {
            "Réponds aux questions implicites soulevées par ces notes."
        } else {
            request.custom_question.trim()
        };
        lines.push(format!(
            "{step}. **Réponse à ma question** : Réponds précisément à la question suivante en citant les notions du cours :\n   > {q_text}"
        ));
        step += 1;
    }

    if actions.contains(&PromptAction::Flashcards) {
        lines.push(format!(
            "{step}. **Générer {} Flashcards de révision** : Couvre les notions les plus importantes (questions courtes et précises au recto, réponses claires au verso). Termine cette section par un bloc JSON STRICT exactement au format suivant (sans commentaire dans le JSON) :\n```json\n{{\n  \"type\": \"flashcards\",\n  \"title\": \"Titre court du deck\",\n  \"items\": [\n    {{\"front\": \"Question ou concept ?\", \"back\": \"Réponse claire et précise\"}}\n  ]\n}}\n```",
            request.flashcards_count
        ));
        step += 1;
    }

    if actions.contains(&PromptAction::Qcm) {
        lines.push(format!(
            "{step}. **Générer un QCM de {} questions** : 4 propositions par question (1 seule bonne réponse, distracteurs crédibles) + une brève explication. Termine cette section par un bloc JSON STRICT exactement au format suivant (`answer_index` entre 0 et 3, sans commentaire dans le JSON) :\n```json\n{{\n  \"type\": \"qcm\",\n  \"title\": \"Titre court du QCM\",\n  \"items\": [\n    {{\n      \"question\": \"Énoncé de la question ?\",\n      \"choices\": [\"Choix A\", \"Choix B\", \"Choix C\", \"Choix D\"],\n      \"answer_index\": 0,\n      \"explanation\": \"Pourquoi la réponse A est correcte.\"\n    }}\n  ]\n}}\n```",
            request.qcm_count
        ));
        step += 1;
    }

    let _ = step;

    // 3. Ressources injectées
    lines.push(String::new());
    lines.push("## Ressources de cours fournies".to_string());

    let mut sources_info: Vec<PromptSourceInfo> = Vec::new();

    if !request.selected_text.trim().is_empty() {
        let src_title = if request.selected_source_title.trim().is_empty() {
            "Extrait sélectionné"
        } else {
            request.selected_source_title.trim()
        };
        let sel = request.selected_text.trim();
        lines.push(format!("<extrait_selectionne source=\"{src_title}\">"));
        lines.push(sel.to_string());
        lines.push("</extrait_selectionne>".to_string());
        sources_info.push(PromptSourceInfo {
            id: "selection".to_string(),
            title: format!("Extrait : {src_title}"),
            subject: "Sélection".to_string(),
            chars: sel.chars().count(),
        });
    }

    for (idx, note) in notes.iter().enumerate() {
        let tags_str = if note.tags.is_empty() {
            "aucun".to_string()
        } else {
            note.tags.join(", ")
        };
        lines.push(String::new());
        lines.push(format!(
            "<cours index=\"{}\" matiere=\"{}\" titre=\"{}\" tags=\"{tags_str}\">",
            idx + 1,
            note.subject,
            note.title
        ));
        let body = note.content.trim();
        lines.push(if body.is_empty() {
            "(Cours vide)".to_string()
        } else {
            body.to_string()
        });
        lines.push("</cours>".to_string());
        sources_info.push(PromptSourceInfo {
            id: note.id.clone(),
            title: note.title.clone(),
            subject: note.subject.clone(),
            chars: note.content.chars().count(),
        });
    }

    if sources_info.is_empty() {
        lines.push(
            "(Aucune note sélectionnée — réponds uniquement à partir de la question ci-dessus.)"
                .to_string(),
        );
    }

    let prompt_text = format!("{}\n", lines.join("\n").trim());
    let char_count = prompt_text.chars().count();

    PromptResponse {
        prompt: prompt_text,
        char_count,
        estimated_tokens: estimate_tokens(char_count),
        sources: sources_info,
    }
}
