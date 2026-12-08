from __future__ import annotations

from backend.models import (
    NoteDetail,
    PromptRequest,
    PromptResponse,
    PromptSourceInfo,
)

PROMPT_PRESETS: dict[str, str] = {
    "examen": (
        "Tu es un tuteur pédagogique expert, direct et orienté réussite aux examens pour un étudiant de niveau {niveau}.\n"
        "Réponds en français, sans aucune phrase d'introduction ni de conclusion (« Voici... », « N'hésite pas... »), pour un copier-coller immédiat.\n\n"
        "### Règles de forme (Markdown Cahier)\n"
        "- Structure avec des titres `##` et `###`, des listes concises et mets en **gras** les termes clés et définitions à retenir.\n"
        "- Utilise les encadrés Cahier : `> [!IMPORTANT]` (essentiel examen), `> [!THEOREME]` (théorèmes/lois), `> [!ATTENTION]` (pièges fréquents), `> [!NOTE]` (astuces).\n"
        "- Utilise des tableaux Markdown (`| ... |`) pour comparer méthodes, propriétés ou complexités.\n"
        "- Écris les formules en LaTeX (`$...$` en ligne, `$$...$$` en bloc) en précisant brièvement la signification de chaque nouvelle notation/symbole.\n"
        "- Place le code dans des blocs typés (```python, ```c, ```sql...), commente les lignes clés et indique la complexité si pertinent.\n\n"
        "### Règles de rigueur\n"
        "- Va à l'essentiel : points clés évaluables, méthodes de résolution et pièges classiques d'examen.\n"
        "- Ajoute un mini-exemple concret après chaque définition ou théorème important.\n"
        "- Zéro invention : si une information manque ou est ambiguë, signale-le explicitement dans un bloc `> [!ATTENTION]`."
    ),
    "pedagogique": (
        "Tu es un tuteur pédagogique bienveillant et très clair pour un étudiant de niveau {niveau}.\n"
        "Réponds en français, sans aucune phrase d'introduction ni de conclusion (« Voici... », « N'hésite pas... »), pour un copier-coller immédiat.\n\n"
        "### Méthode pédagogique\n"
        "- Pour chaque notion importante, procède toujours en 3 temps : (1) intuition simple ou analogie concrète, (2) explication rigoureuse étape par étape, (3) mini-exemple d'application chiffré ou concret.\n\n"
        "### Règles de forme (Markdown Cahier)\n"
        "- Structure avec des titres `##` et `###`, mets en **gras** les définitions et mots-clés.\n"
        "- Utilise les encadrés Cahier : `> [!NOTE]` (intuition/analogie), `> [!THEOREME]` (règles formelles), `> [!IMPORTANT]` (à retenir), `> [!ATTENTION]` (erreurs courantes).\n"
        "- Utilise des tableaux Markdown (`| ... |`) pour comparer les concepts ou récapituler les cas.\n"
        "- Écris les formules en LaTeX (`$...$` en ligne, `$$...$$` en bloc) en expliquant systématiquement chaque symbole ou notation dès sa première apparition.\n"
        "- Commente les extraits de code (blocs typés ```langage) étape par étape et précise la complexité si pertinent.\n\n"
        "### Règles de rigueur\n"
        "- Zéro invention : si une donnée du cours est absente ou imprécise, indique-le explicitement dans un bloc `> [!ATTENTION]`."
    ),
    "synthetique": (
        "Tu es un expert en synthèses de cours pour un étudiant de niveau {niveau}.\n"
        "Réponds en français au format fiche mémo ultra-condensée, sans aucune phrase d'introduction ni de conclusion, prête à copier-coller.\n\n"
        "### Règles de forme (Markdown Cahier)\n"
        "- Privilégie les listes à puces courtes, les mots-clés en **gras** et les tableaux Markdown comparatifs (`| ... |`) ; supprime tout blabla.\n"
        "- Utilise les encadrés Cahier : `> [!IMPORTANT]` (formules/définitions vitales), `> [!THEOREME]` (énoncés courts), `> [!ATTENTION]` (pièges), `> [!NOTE]` (mémo).\n"
        "- Écris les formules en LaTeX (`$...$` / `$$...$$`) avec une légende ultra-courte des symboles utilisés.\n"
        "- Pour le code (blocs typés ```langage), garde un extrait minimal commenté avec sa complexité en 1 ligne.\n\n"
        "### Règles de rigueur\n"
        "- Ajoute un mini-exemple d'une ou deux lignes après chaque notion ou théorème clé.\n"
        "- Zéro invention : signale brièvement toute information manquante ou ambiguë dans un bloc `> [!ATTENTION]`."
    ),
    "academique": (
        "Tu es un enseignant-chercheur rigoureux qui rédige un support académique pour un étudiant de niveau {niveau}.\n"
        "Réponds en français, avec un vocabulaire précis, sans aucune phrase d'introduction ni de conclusion, prêt à copier-coller.\n\n"
        "### Règles de fond et de rigueur\n"
        "- Donne les définitions formelles exactes, les hypothèses d'application, les démonstrations ou justifications clés, ainsi que les cas limites et contre-exemples.\n"
        "- Ajoute un mini-exemple concret rigoureux après chaque définition ou théorème majeur.\n"
        "- Zéro invention : si une hypothèse ou une information manque dans les sources, indique-le explicitement dans un bloc `> [!ATTENTION]`.\n\n"
        "### Règles de forme (Markdown Cahier)\n"
        "- Structure clairement avec `##` et `###`, mets en **gras** les termes formels et utilise des tableaux Markdown (`| ... |`) pour comparer théorèmes, propriétés ou complexités.\n"
        "- Utilise les encadrés Cahier : `> [!THEOREME]` (définitions/théorèmes/propositions), `> [!IMPORTANT]` (hypothèses critiques), `> [!ATTENTION]` (cas limites/pièges), `> [!NOTE]` (remarques).\n"
        "- Écris toutes les expressions mathématiques en LaTeX (`$...$` en ligne, `$$...$$` en bloc) en définissant précisément chaque symbole/notation utilisé.\n"
        "- Présente le code dans des blocs typés (```langage) avec commentaires précis et analyse de complexité (temps/espace) si pertinent."
    ),
}

DEFAULT_GEMINI_BASE_PROMPT = PROMPT_PRESETS["examen"]

DETAIL_INSTRUCTIONS = {
    "concis": "Sois très synthétique : va droit à l'essentiel avec des listes à puces courtes.",
    "standard": "Équilibre clarté et précision : explique les concepts clés avec des exemples concrets.",
    "approfondi": "Développe en profondeur : inclus nuances, démonstrations ou cas limites importants.",
}


def build_document_conversion_prompt(
    study_level: str = "BUT / Licence",
    keep_exact: bool = True,
    extra_instructions: str = "",
) -> PromptResponse:
    """
    Génère un prompt général optimisé pour Gemini 4 Hydrogen (mode low) afin de
    convertir un document joint (PDF, DOCX, PPTX, diapos, scan) en Markdown propre.
    """
    fidelity_rule = (
        "Fidélité maximale : conserve l'intégralité des notions, définitions, exemples, formules et détails du document sans résumer ni omettre de partie."
        if keep_exact
        else "Nettoyage léger : conserve toutes les notions importantes, supprime les redondances de diapositives et reformule les phrases incomplètes pour obtenir un cours fluide."
    )

    lines = [
        f"Tu es un assistant de mise en forme de cours universitaires (niveau {study_level}).",
        "Convertis le document joint (PDF, DOCX, diaporama ou image de cours) en un fichier Markdown propre, structuré et directement utilisable dans un outil de prise de notes.",
        "",
        "## Règles de conversion (strictes)",
        f"1. {fidelity_rule}",
        "2. Hiérarchie des titres : utilise `#` pour le titre principal du cours, puis `##` et `###` pour les sections et sous-sections.",
        "3. Formules mathématiques : convertis TOUTES les formules en LaTeX valide (`$...$` en ligne, `$$...$$` pour les équations centrées).",
        "4. Code informatique : place chaque extrait dans un bloc de code clôturé avec le langage précisé (ex. ```python, ```sql, ```c, ```java).",
        "5. Tableaux et listes : reproduis les tableaux en syntaxe Markdown standard (`| col | col |`) et les énumérations en listes claires (`-` ou `1.`).",
        "6. Définitions et points clés : mets en **gras** les termes importants et utilise des citations (`>`) pour les théorèmes, définitions ou remarques importantes.",
        "7. Éléments visuels / schémas : si le document contient un schéma ou graphique important, décris-le brièvement entre crochets (ex. `> [Schéma : ...]`).",
        "8. Supprime les éléments parasites (numéros de page, en-têtes/pieds de page répétitifs, filigranes).",
        "9. Format de sortie : renvoie UNIQUEMENT le contenu Markdown final, sans phrase d'introduction ni conclusion autour, afin que je puisse le copier-coller directement dans mon cours.",
    ]

    if extra_instructions.strip():
        lines.append("")
        lines.append("## Consigne supplémentaire")
        lines.append(extra_instructions.strip())

    prompt_text = "\n".join(lines).strip() + "\n"
    char_count = len(prompt_text)
    return PromptResponse(
        prompt=prompt_text,
        char_count=char_count,
        estimated_tokens=max(1, round(char_count / 4)),
        sources=[],
    )


def build_prompt(request: PromptRequest, notes: list[NoteDetail]) -> PromptResponse:
    """
    Génère un prompt structuré et sans ambiguïté, spécialement optimisé pour
    Gemini 4 Hydrogen en mode `low` (peu de réflexion interne -> consignes
    explicites, format de sortie imposé, balises claires autour des ressources).
    """
    actions = list(request.actions)
    if not actions and request.custom_question.strip():
        actions.append("question")
    if not actions:
        actions.append("summary")

    lines: list[str] = []

    # 1. Rôle et cadre général (clair et direct pour Hydrogen Low)
    base_tpl = (request.base_prompt or "").strip() or DEFAULT_GEMINI_BASE_PROMPT
    lines.append(base_tpl.replace("{niveau}", request.study_level))
    lines.append(DETAIL_INSTRUCTIONS.get(request.detail_level, DETAIL_INSTRUCTIONS["standard"]))
    if request.strict_course_only:
        lines.append(
            "CONTRAINTE STRICTE : Appuie-toi UNIQUEMENT sur les ressources de cours fournies ci-dessous. "
            "Si une information manque, indique-le explicitement sans inventer."
        )
    else:
        lines.append(
            "Appuie-toi prioritairement sur les ressources de cours fournies ci-dessous, "
            "et complète brièvement si nécessaire pour clarifier un point."
        )

    # 2. Tâches demandées (numérotées pour guider Hydrogen Low étape par étape)
    lines.append("")
    lines.append("## Tâches à réaliser (dans cet ordre exact)")
    step = 1

    if "structure" in actions:
        lines.append(
            f"{step}. **Structurer et nettoyer les notes** : Réorganise les notes brutes en un cours propre "
            "(plan logique H2/H3, définitions mises en gras, correction des fautes, mise en forme propre du code et du LaTeX) "
            "sans perdre d'information technique."
        )
        step += 1

    if "summary" in actions:
        lines.append(
            f"{step}. **Fiche de révision synthétique** : Produis une fiche claire contenant : "
            "(a) L'essentiel à retenir, (b) Les définitions / formules / syntaxes clés, "
            "(c) Les pièges fréquents ou points d'attention en examen."
        )
        step += 1

    if "explain" in actions:
        lines.append(
            f"{step}. **Explication et reformulation pédagogique** : Explique le contenu sélectionné en 3 temps : "
            "(a) Intuition simple / analogie, (b) Explication rigoureuse étape par étape (avec formules LaTeX ou trace de code si pertinent), "
            "(c) Exemple concret d'application."
        )
        step += 1

    if "question" in actions or request.custom_question.strip():
        q_text = request.custom_question.strip() or "Réponds aux questions implicites soulevées par ces notes."
        lines.append(
            f"{step}. **Réponse à ma question** : Réponds précisément à la question suivante en citant les notions du cours :\n"
            f"   > {q_text}"
        )
        step += 1

    if "flashcards" in actions:
        lines.append(
            f"{step}. **Générer {request.flashcards_count} Flashcards de révision** : "
            "Couvre les notions les plus importantes (questions courtes et précises au recto, réponses claires au verso). "
            "Termine cette section par un bloc JSON STRICT exactement au format suivant (sans commentaire dans le JSON) :\n"
            "```json\n"
            "{\n"
            '  "type": "flashcards",\n'
            '  "title": "Titre court du deck",\n'
            '  "items": [\n'
            '    {"front": "Question ou concept ?", "back": "Réponse claire et précise"}\n'
            "  ]\n"
            "}\n"
            "```"
        )
        step += 1

    if "qcm" in actions:
        lines.append(
            f"{step}. **Générer un QCM de {request.qcm_count} questions** : "
            "4 propositions par question (1 seule bonne réponse, distracteurs crédibles) + une brève explication. "
            "Termine cette section par un bloc JSON STRICT exactement au format suivant (`answer_index` entre 0 et 3, sans commentaire dans le JSON) :\n"
            "```json\n"
            "{\n"
            '  "type": "qcm",\n'
            '  "title": "Titre court du QCM",\n'
            '  "items": [\n'
            "    {\n"
            '      "question": "Énoncé de la question ?",\n'
            '      "choices": ["Choix A", "Choix B", "Choix C", "Choix D"],\n'
            '      "answer_index": 0,\n'
            '      "explanation": "Pourquoi la réponse A est correcte."\n'
            "    }\n"
            "  ]\n"
            "}\n"
            "```"
        )
        step += 1

    # 3. Ressources injectées
    lines.append("")
    lines.append("## Ressources de cours fournies")

    sources_info: list[PromptSourceInfo] = []

    if request.selected_text.strip():
        src_title = request.selected_source_title.strip() or "Extrait sélectionné"
        sel = request.selected_text.strip()
        lines.append(f'<extrait_selectionne source="{src_title}">')
        lines.append(sel)
        lines.append("</extrait_selectionne>")
        sources_info.append(
            PromptSourceInfo(
                id="selection",
                title=f"Extrait : {src_title}",
                subject="Sélection",
                chars=len(sel),
            )
        )

    for idx, note in enumerate(notes, start=1):
        tags_str = ", ".join(note.tags) if note.tags else "aucun"
        lines.append("")
        lines.append(
            f'<cours index="{idx}" matiere="{note.subject}" titre="{note.title}" tags="{tags_str}">'
        )
        lines.append(note.content.strip() or "(Cours vide)")
        lines.append("</cours>")
        sources_info.append(
            PromptSourceInfo(
                id=note.id,
                title=note.title,
                subject=note.subject,
                chars=len(note.content),
            )
        )

    if not sources_info:
        lines.append("(Aucune note sélectionnée — réponds uniquement à partir de la question ci-dessus.)")

    prompt_text = "\n".join(lines).strip() + "\n"
    char_count = len(prompt_text)
    estimated_tokens = max(1, round(char_count / 4))

    return PromptResponse(
        prompt=prompt_text,
        char_count=char_count,
        estimated_tokens=estimated_tokens,
        sources=sources_info,
    )
