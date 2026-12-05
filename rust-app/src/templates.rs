use crate::models::NoteKind;

/// Modèle pré-rempli pour la création d'une nouvelle note.
#[derive(Debug, Clone, Copy)]
pub struct NoteTemplate {
    pub id: &'static str,
    pub label: &'static str,
    pub default_kind: NoteKind,
    pub content: &'static str,
}

const TEMPLATES: &[NoteTemplate] = &[
    NoteTemplate {
        id: "blank",
        label: "Page vide",
        default_kind: NoteKind::Cours,
        content: "",
    },
    NoteTemplate {
        id: "cours",
        label: "Fiche de cours",
        default_kind: NoteKind::Cours,
        content: "## Objectifs du chapitre\n\n- Comprendre les notions clés\n- Maîtriser les définitions et théorèmes\n\n## Définitions & Propriétés\n\n> [!NOTE] Définition\n> Résumez ici la notion fondamentale du cours.\n\n## Développement\n\n### 1. Concept principal\n\nExplications détaillées et exemple concret.\n\n## À retenir pour l'examen\n\n- [ ] Relire les définitions\n- [ ] Refaire les exemples du cours\n",
    },
    NoteTemplate {
        id: "tp",
        label: "Compte-rendu de TP",
        default_kind: NoteKind::Exercices,
        content: "## Objectif du TP\n\nDécrivez le but de la séance pratique.\n\n## Environnement & Commandes\n\n```bash\n# Commandes utilisées\n```\n\n## Étapes réalisées\n\n- [ ] Exercice 1\n- [ ] Exercice 2\n- [ ] Tests de validation\n\n## Observations & Résultats\n\n| Test | Résultat attendu | Résultat obtenu |\n| --- | --- | --- |\n| Cas 1 | OK | |\n\n## Difficultés rencontrées\n\n> [!IMPORTANT] Bilan\n> Notez ici les points de blocage et leur solution.\n",
    },
    NoteTemplate {
        id: "revision",
        label: "Fiche de révision",
        default_kind: NoteKind::Fiche,
        content: "## Essentiel en 3 points\n\n1. Point clé 1\n2. Point clé 2\n3. Point clé 3\n\n## Formules & Règles\n\n$$\nf(x) = a x + b\n$$\n\n> [!THEOREME] Théorème clé\n> Énoncé synthétique à connaître par cœur.\n\n> [!ATTENTION] Piège classique\n> Attention aux conditions d'application !\n\n## Checklist de révision\n\n- [ ] Fiche lue\n- [ ] Flashcards testées\n- [ ] QCM validé à > 80%\n",
    },
    NoteTemplate {
        id: "annale",
        label: "Annale d'examen",
        default_kind: NoteKind::Exercices,
        content: "## Informations sujet\n\n- Session / Année :\n- Durée :\n- Documents autorisés :\n\n## Exercice 1 — Question de cours\n\n### Énoncé\n\n### Corrigé détaillé\n\n## Exercice 2 — Mise en pratique\n\n### Énoncé\n\n### Corrigé & Barème\n\n> [!ATTENTION] Erreurs fréquentes\n> Points de vigilance relevés sur le barème.\n",
    },
];

/// Retourne la liste complète des modèles de pages disponibles.
pub fn all_templates() -> &'static [NoteTemplate] {
    TEMPLATES
}

/// Retourne le modèle correspondant à un index de sélection.
pub fn template_by_index(index: usize) -> &'static NoteTemplate {
    TEMPLATES.get(index).unwrap_or(&TEMPLATES[0])
}
