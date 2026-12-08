/* === CAHIER — ADAPTATEUR HYBRIDE (API LOCALE PARTAGÉE / NAVIGATEUR INDEXEDDB) === */
(function (global) {
  "use strict";

  const DB_NAME = "cahier-web-db";
  const DB_VER = 1;

  const DEFAULT_TEMPLATES = [
    {
      id: "blank",
      label: "Page vide",
      default_kind: "cours",
      content: "",
    },
    {
      id: "cours",
      label: "Fiche de cours",
      default_kind: "cours",
      content:
        "## Objectifs du chapitre\n\n- Comprendre les notions clés\n- Maîtriser les définitions et théorèmes\n\n## Définitions & Propriétés\n\n> [!NOTE] Définition\n> Résumez ici la notion fondamentale du cours.\n\n## Développement\n\n### 1. Concept principal\n\nExplications détaillées et exemple concret.\n\n## À retenir pour l'examen\n\n- [ ] Relire les définitions\n- [ ] Refaire les exemples du cours\n",
    },
    {
      id: "tp",
      label: "Compte-rendu de TP",
      default_kind: "exercices",
      content:
        "## Objectif du TP\n\nDécrivez le but de la séance pratique.\n\n## Environnement & Commandes\n\n```bash\n# Commandes utilisées\n```\n\n## Étapes réalisées\n\n- [ ] Exercice 1\n- [ ] Exercice 2\n- [ ] Tests de validation\n\n## Observations & Résultats\n\n| Test | Résultat attendu | Résultat obtenu |\n| --- | --- | --- |\n| Cas 1 | OK | |\n\n## Difficultés rencontrées\n\n> [!IMPORTANT] Bilan\n> Notez ici les points de blocage et leur solution.\n",
    },
    {
      id: "revision",
      label: "Fiche de révision",
      default_kind: "fiche",
      content:
        "## Essentiel en 3 points\n\n1. Point clé 1\n2. Point clé 2\n3. Point clé 3\n\n## Formules & Règles\n\n$$\nf(x) = a x + b\n$$\n\n> [!THEOREME] Théorème clé\n> Énoncé synthétique à connaître par cœur.\n\n> [!ATTENTION] Piège classique\n> Attention aux conditions d'application !\n\n## Checklist de révision\n\n- [ ] Fiche lue\n- [ ] Flashcards testées\n- [ ] QCM validé à > 80%\n",
    },
    {
      id: "annale",
      label: "Annale d'examen",
      default_kind: "exercices",
      content:
        "## Informations sujet\n\n- Session / Année :\n- Durée :\n- Documents autorisés :\n\n## Exercice 1 — Question de cours\n\n### Énoncé\n\n### Corrigé détaillé\n\n## Exercice 2 — Mise en pratique\n\n### Énoncé\n\n### Corrigé & Barème\n\n> [!ATTENTION] Erreurs fréquentes\n> Points de vigilance relevés sur le barème.\n",
    },
  ];

  const GEMINI_PROMPT_PRESETS = {
    examen:
      "Tu es un tuteur pédagogique expert, direct et orienté réussite aux examens pour un étudiant de niveau {niveau}.\n" +
      "Réponds en français, sans aucune phrase d'introduction ni de conclusion (« Voici... », « N'hésite pas... »), pour un copier-coller immédiat.\n\n" +
      "### Règles de forme (Markdown Cahier)\n" +
      "- Structure avec des titres `##` et `###`, des listes concises et mets en **gras** les termes clés et définitions à retenir.\n" +
      "- Utilise les encadrés Cahier : `> [!IMPORTANT]` (essentiel examen), `> [!THEOREME]` (théorèmes/lois), `> [!ATTENTION]` (pièges fréquents), `> [!NOTE]` (astuces).\n" +
      "- Utilise des tableaux Markdown (`| ... |`) pour comparer méthodes, propriétés ou complexités.\n" +
      "- Écris les formules en LaTeX (`$...$` en ligne, `$$...$$` en bloc) en précisant brièvement la signification de chaque nouvelle notation/symbole.\n" +
      "- Place le code dans des blocs typés (```python, ```c, ```sql...), commente les lignes clés et indique la complexité si pertinent.\n\n" +
      "### Règles de rigueur\n" +
      "- Va à l'essentiel : points clés évaluables, méthodes de résolution et pièges classiques d'examen.\n" +
      "- Ajoute un mini-exemple concret après chaque définition ou théorème important.\n" +
      "- Zéro invention : si une information manque ou est ambiguë, signale-le explicitement dans un bloc `> [!ATTENTION]`.",
    pedagogique:
      "Tu es un tuteur pédagogique bienveillant et très clair pour un étudiant de niveau {niveau}.\n" +
      "Réponds en français, sans aucune phrase d'introduction ni de conclusion (« Voici... », « N'hésite pas... »), pour un copier-coller immédiat.\n\n" +
      "### Méthode pédagogique\n" +
      "- Pour chaque notion importante, procède toujours en 3 temps : (1) intuition simple ou analogie concrète, (2) explication rigoureuse étape par étape, (3) mini-exemple d'application chiffré ou concret.\n\n" +
      "### Règles de forme (Markdown Cahier)\n" +
      "- Structure avec des titres `##` et `###`, mets en **gras** les définitions et mots-clés.\n" +
      "- Utilise les encadrés Cahier : `> [!NOTE]` (intuition/analogie), `> [!THEOREME]` (règles formelles), `> [!IMPORTANT]` (à retenir), `> [!ATTENTION]` (erreurs courantes).\n" +
      "- Utilise des tableaux Markdown (`| ... |`) pour comparer les concepts ou récapituler les cas.\n" +
      "- Écris les formules en LaTeX (`$...$` en ligne, `$$...$$` en bloc) en expliquant systématiquement chaque symbole ou notation dès sa première apparition.\n" +
      "- Commente les extraits de code (blocs typés ```langage) étape par étape et précise la complexité si pertinent.\n\n" +
      "### Règles de rigueur\n" +
      "- Zéro invention : si une donnée du cours est absente ou imprécise, indique-le explicitement dans un bloc `> [!ATTENTION]`.",
    synthetique:
      "Tu es un expert en synthèses de cours pour un étudiant de niveau {niveau}.\n" +
      "Réponds en français au format fiche mémo ultra-condensée, sans aucune phrase d'introduction ni de conclusion, prête à copier-coller.\n\n" +
      "### Règles de forme (Markdown Cahier)\n" +
      "- Privilégie les listes à puces courtes, les mots-clés en **gras** et les tableaux Markdown comparatifs (`| ... |`) ; supprime tout blabla.\n" +
      "- Utilise les encadrés Cahier : `> [!IMPORTANT]` (formules/définitions vitales), `> [!THEOREME]` (énoncés courts), `> [!ATTENTION]` (pièges), `> [!NOTE]` (mémo).\n" +
      "- Écris les formules en LaTeX (`$...$` / `$$...$$`) avec une légende ultra-courte des symboles utilisés.\n" +
      "- Pour le code (blocs typés ```langage), garde un extrait minimal commenté avec sa complexité en 1 ligne.\n\n" +
      "### Règles de rigueur\n" +
      "- Ajoute un mini-exemple d'une ou deux lignes après chaque notion ou théorème clé.\n" +
      "- Zéro invention : signale brièvement toute information manquante ou ambiguë dans un bloc `> [!ATTENTION]`.",
    academique:
      "Tu es un enseignant-chercheur rigoureux qui rédige un support académique pour un étudiant de niveau {niveau}.\n" +
      "Réponds en français, avec un vocabulaire précis, sans aucune phrase d'introduction ni de conclusion, prêt à copier-coller.\n\n" +
      "### Règles de fond et de rigueur\n" +
      "- Donne les définitions formelles exactes, les hypothèses d'application, les démonstrations ou justifications clés, ainsi que les cas limites et contre-exemples.\n" +
      "- Ajoute un mini-exemple concret rigoureux après chaque définition ou théorème majeur.\n" +
      "- Zéro invention : si une hypothèse ou une information manque dans les sources, indique-le explicitement dans un bloc `> [!ATTENTION]`.\n\n" +
      "### Règles de forme (Markdown Cahier)\n" +
      "- Structure clairement avec `##` et `###`, mets en **gras** les termes formels et utilise des tableaux Markdown (`| ... |`) pour comparer théorèmes, propriétés ou complexités.\n" +
      "- Utilise les encadrés Cahier : `> [!THEOREME]` (définitions/théorèmes/propositions), `> [!IMPORTANT]` (hypothèses critiques), `> [!ATTENTION]` (cas limites/pièges), `> [!NOTE]` (remarques).\n" +
      "- Écris toutes les expressions mathématiques en LaTeX (`$...$` en ligne, `$$...$$` en bloc) en définissant précisément chaque symbole/notation utilisé.\n" +
      "- Présente le code dans des blocs typés (```langage) avec commentaires précis et analyse de complexité (temps/espace) si pertinent.",
  };
  const DEFAULT_GEMINI_BASE_PROMPT = GEMINI_PROMPT_PRESETS.examen;

  const DEFAULT_SETTINGS = {
    theme: "light",
    view_mode: "split",
    sidebar_collapsed: false,
    collapsed_subjects: [],
    last_note_id: null,
    grammar_lang: "fr",
    symbol_mode: "unicode",
    symbol_cat: "logique",
    ai_detail: "standard",
    ai_level: "BUT / Licence",
    ai_strict_only: false,
    convert_fidelity: "exact",
    draw_color: "#2f2f2f",
    draw_width: 4,
    draw_grid: true,
    show_outline: false,
    focus_mode: false,
    pomodoro_sessions: 0,
    pinned_note_ids: [],
    open_tab_ids: [],
    export_dir: null,
    sync_dir: null,
    editor_font_size: 14,
    reading_width: 820,
    high_contrast: false,
    dyslexia_mode: false,
    gemini_prompt_preset: "examen",
    gemini_base_prompt: "",
    pomodoro_work_mins: 25,
    pomodoro_break_mins: 5,
    default_flashcards_count: 8,
    default_qcm_count: 6,
  };

  function nowIso() {
    return new Date().toISOString().replace(/\.\d{3}Z$/, "+00:00");
  }

  function sanitizeSegment(name, fallback = "sans-titre") {
    let s = (name || "")
      .trim()
      .replace(/[<>:"/\\|?*\x00-\x1f]/g, "-")
      .replace(/\s+/g, " ")
      .replace(/^[ .]+|[ .]+$/g, "");
    if (!s || s === "." || s === "..") return fallback;
    return s.slice(0, 80);
  }

  function slugifyFilename(title) {
    const ascii = (title || "")
      .normalize("NFKD")
      .replace(/[\u0300-\u036f]/g, "");
    const slug = ascii
      .replace(/[^a-zA-Z0-9_-]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .toLowerCase();
    return slug.slice(0, 80) || "note";
  }

  function normalizeText(s) {
    return (s || "")
      .toLowerCase()
      .normalize("NFKD")
      .replace(/[\u0300-\u036f]/g, "");
  }

  function makeExcerpt(content, maxLen = 140) {
    let txt = (content || "")
      .replace(/```[\s\S]*?```/g, " ")
      .replace(/[#*_>`~\-\[\]()]/g, " ")
      .replace(/\s+/g, " ")
      .trim();
    if (txt.length <= maxLen) return txt;
    return txt.slice(0, maxLen - 1).trimEnd() + "…";
  }

  function extractWikilinks(content) {
    const out = [];
    const seen = new Set();
    const re = /\[\[([^\[\]]+?)\]\]/g;
    let m;
    while ((m = re.exec(content || "")) !== null) {
      const target = m[1].split("|")[0].trim();
      if (target && !seen.has(target)) {
        seen.add(target);
        out.push(target);
      }
    }
    return out;
  }

  function sm2Review(prev, deckId, cardIndex, quality) {
    const today = new Date().toISOString().slice(0, 10);
    const q = Math.max(0, Math.min(5, Number(quality) || 0));
    let repetitions = prev ? prev.repetitions : 0;
    let intervalDays = prev ? prev.interval_days : 0;
    let easeFactor = prev ? prev.ease_factor : 2.5;
    const totalReviews = (prev ? prev.total_reviews : 0) + 1;
    const totalCorrect = (prev ? prev.total_correct : 0) + (q >= 3 ? 1 : 0);

    if (q < 3) {
      repetitions = 0;
      intervalDays = 1;
    } else {
      repetitions += 1;
      if (repetitions === 1) intervalDays = q === 5 ? 4 : 1;
      else if (repetitions === 2) intervalDays = 6;
      else intervalDays = Math.max(1, Math.round(intervalDays * easeFactor));
    }

    easeFactor = easeFactor + (0.1 - (5 - q) * (0.08 + (5 - q) * 0.02));
    if (easeFactor < 1.3) easeFactor = 1.3;

    const due = new Date();
    due.setUTCDate(due.getUTCDate() + intervalDays);
    return {
      deck_id: deckId,
      card_index: cardIndex,
      repetitions,
      interval_days: intervalDays,
      ease_factor: easeFactor,
      due_date: due.toISOString().slice(0, 10),
      last_reviewed: today,
      total_reviews: totalReviews,
      total_correct: totalCorrect,
    };
  }

  function buildPromptLocal(payload, notes) {
    const actions = payload.actions || [];
    const actionLines = [];
    if (actions.includes("structure")) actionLines.push("- Propose un plan structuré et hiérarchisé des notions clés.");
    if (actions.includes("summary")) actionLines.push("- Rédige une fiche de synthèse claire et mémorisable avec définitions et formules.");
    if (actions.includes("explain")) actionLines.push("- Explique pédagogiquement les concepts complexes avec des exemples concrets.");
    if (actions.includes("flashcards")) {
      actionLines.push(
        `- Génère ${payload.flashcards_count || 8} flashcards dans un bloc JSON :\n\`\`\`json\n{"type":"flashcards","title":"...","items":[{"front":"Question","back":"Réponse"}]}\n\`\`\``
      );
    }
    if (actions.includes("qcm")) {
      actionLines.push(
        `- Génère ${payload.qcm_count || 6} QCM dans un bloc JSON :\n\`\`\`json\n{"type":"qcm","title":"...","items":[{"question":"...","choices":["A","B","C","D"],"answer_index":0,"explanation":"..."}]}\n\`\`\``
      );
    }
    if ((payload.custom_question || "").trim()) {
      actionLines.push(`- Question spécifique : ${payload.custom_question.trim()}`);
    }
    if (!actionLines.length) actionLines.push("- Réalise une fiche de révision synthétique.");

    const detailMap = {
      concis: "Sois très synthétique : va droit à l'essentiel avec des listes à puces courtes.",
      standard: "Équilibre clarté et précision : explique les concepts clés avec des exemples concrets.",
      approfondi: "Développe en profondeur : inclus nuances, démonstrations ou cas limites importants.",
    };
    const baseTpl = (payload.base_prompt || "").trim() || DEFAULT_GEMINI_BASE_PROMPT;
    const studyLevel = payload.study_level || "BUT / Licence";
    const blocks = [];
    blocks.push(
      baseTpl.replaceAll("{niveau}", studyLevel) +
        "\n" +
        (detailMap[payload.detail_level || "standard"] || detailMap.standard)
    );
    if (payload.strict_course_only) {
      blocks.push(
        "CONTRAINTE STRICTE : Appuie-toi UNIQUEMENT sur les ressources de cours fournies ci-dessous. Si une information manque, indique-le explicitement sans inventer."
      );
    } else {
      blocks.push(
        "Appuie-toi prioritairement sur les ressources de cours fournies ci-dessous, et complète brièvement si nécessaire pour clarifier un point."
      );
    }
    blocks.push("## Tâches à réaliser (dans cet ordre exact)\n" + actionLines.join("\n"));

    if ((payload.selected_text || "").trim()) {
      blocks.push(
        `### Extrait ciblé (${payload.selected_source_title || "Cours"})\n\n${payload.selected_text.trim()}`
      );
    }
    const sources = [];
    for (const n of notes) {
      blocks.push(`---\n### [${n.subject}] ${n.title}\n\n${n.content || ""}`);
      sources.push({ id: n.id, title: n.title, subject: n.subject, chars: (n.content || "").length });
    }
    const prompt = blocks.join("\n\n");
    return {
      prompt,
      char_count: prompt.length,
      estimated_tokens: Math.max(1, Math.round(prompt.length / 4)),
      sources,
    };
  }

  function buildConvertPromptLocal(level, keepExact, extra) {
    const modeTxt = keepExact
      ? "Convertis fidèlement l'intégralité du document en Markdown propre sans résumer."
      : "Convertis le document (diapos/PDF) en un cours Markdown structuré et nettoyé.";
    const parts = [
      `Niveau : ${level || "BUT / Licence"}.`,
      modeTxt,
      "Règles :",
      "- Utilise #, ##, ### pour la hiérarchie.",
      "- Mets les formules mathématiques en LaTeX ($...$ et $$...$$).",
      "- Formate les tableaux en Markdown | col | col |.",
      "- Utilise > [!NOTE], > [!IMPORTANT], > [!THEOREME], > [!ATTENTION] pour les points clés.",
    ];
    if ((extra || "").trim()) parts.push(`Consigne supplémentaire : ${extra.trim()}`);
    const prompt = parts.join("\n");
    return {
      prompt,
      char_count: prompt.length,
      estimated_tokens: Math.max(1, Math.round(prompt.length / 4)),
      sources: [],
    };
  }

  function extractDecksFromText(rawText) {
    const decks = [];
    const fenced = [...(rawText || "").matchAll(/```(?:json)?\s*([\s\S]*?)```/gi)].map((m) => m[1]);
    const candidates = fenced.length ? fenced : [rawText];
    for (const cand of candidates) {
      try {
        const parsed = JSON.parse((cand || "").trim());
        const arr = Array.isArray(parsed) ? parsed : [parsed];
        for (const obj of arr) {
          if (!obj || typeof obj !== "object") continue;
          const items = Array.isArray(obj.items) ? obj.items : [];
          if (!items.length) continue;
          const dtype = obj.type === "qcm" || items[0].choices ? "qcm" : "flashcards";
          decks.push({
            deck_type: dtype,
            title: obj.title || (dtype === "qcm" ? "QCM Gemini" : "Flashcards Gemini"),
            items,
          });
        }
      } catch (_) {}
    }
    return decks;
  }

  function escapeXml(s) {
    return (s || "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  }

  function parseMarkdownToFrontmatterFile(n) {
    const tagsYaml = (n.tags || []).length
      ? "tags:\n" + n.tags.map((t) => `- ${t}`).join("\n")
      : "tags: []";
    return `---\ntitle: ${JSON.stringify(n.title)}\nsubject: ${JSON.stringify(n.subject)}\n${tagsYaml}\nkind: ${n.kind || "cours"}\ncreated_at: ${n.created_at}\nupdated_at: ${n.updated_at}\n---\n\n${(n.content || "").trimEnd()}\n`;
  }

  function parseFrontmatterMarkdown(raw, fallbackSubject, fallbackStem) {
    let meta = {};
    let content = raw || "";
    if (content.startsWith("---\n") || content.startsWith("---\r\n")) {
      const m = content.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/);
      if (m) {
        const lines = m[1].split(/\r?\n/);
        let curKey = null;
        for (const ln of lines) {
          if (/^\s*-\s+/.test(ln) && curKey === "tags") {
            meta.tags = meta.tags || [];
            meta.tags.push(ln.replace(/^\s*-\s+/, "").trim().replace(/^["']|["']$/g, ""));
          } else {
            const kv = ln.match(/^([a-zA-Z0-9_]+)\s*:\s*(.*)$/);
            if (kv) {
              curKey = kv[1];
              let val = kv[2].trim();
              if (curKey === "tags") {
                if (val === "[]") meta.tags = [];
                else if (val) meta.tags = val.replace(/[\[\]]/g, "").split(",").map((x) => x.trim()).filter(Boolean);
                else meta.tags = [];
              } else {
                meta[curKey] = val.replace(/^["']|["']$/g, "");
              }
            }
          }
        }
        content = m[2].replace(/^\r?\n/, "");
      }
    }
    return {
      title: meta.title || fallbackStem.replace(/-/g, " "),
      subject: meta.subject || fallbackSubject,
      tags: Array.isArray(meta.tags) ? meta.tags : [],
      kind: ["cours", "fiche", "exercices", "autre"].includes(meta.kind) ? meta.kind : "cours",
      created_at: meta.created_at || nowIso(),
      updated_at: meta.updated_at || nowIso(),
      content,
    };
  }

  // --- Moteur IndexedDB autonome pour GitHub Pages / statique ---
  class BrowserDB {
    constructor() {
      this.db = null;
      this.assetUrls = new Map();
    }

    async open() {
      if (this.db) return this.db;
      this.db = await new Promise((resolve, reject) => {
        const req = indexedDB.open(DB_NAME, DB_VER);
        req.onupgradeneeded = (e) => {
          const db = e.target.result;
          for (const store of ["notes", "subjects", "decks", "srs", "sessions", "trash", "assets", "kv"]) {
            if (!db.objectStoreNames.contains(store)) {
              const keyPath = store === "notes" || store === "decks" || store === "trash" || store === "sessions"
                ? "id"
                : store === "subjects"
                  ? "name"
                  : store === "assets"
                    ? "filename"
                    : store === "srs"
                      ? "key"
                      : "k";
              db.createObjectStore(store, { keyPath });
            }
          }
        };
        req.onsuccess = () => resolve(req.result);
        req.onerror = () => reject(req.error);
      });

      const subs = await this._getAll("subjects");
      if (subs.length === 0) {
        await this._put("subjects", { name: "Exemple" });
        const ts = nowIso();
        await this._put("notes", {
          id: "Exemple/bienvenue",
          title: "Bienvenue dans Cahier (Mode En Ligne)",
          subject: "Exemple",
          tags: ["guide", "markdown"],
          kind: "cours",
          created_at: ts,
          updated_at: ts,
          content:
            "## Mode En Ligne autonome\n\nVous utilisez **Cahier** directement dans votre navigateur (stockage local `IndexedDB`).\n\n> [!NOTE] Synchronisation avec Cahier Rust\n> Ouvrez **Sauvegarde** dans la barre latérale pour **exporter/importer un fichier `.zip`** compatible 1:1 avec votre dossier `data/` local, ou synchroniser avec un dépôt GitHub privé.\n\n### Exemple de Maths & Code\n\n$$A = \\begin{pmatrix} 1 & 2 \\\\ 3 & 4 \\end{pmatrix}, \\quad \\det(A) = -2$$\n\n```python\ndef fib(n):\n    return n if n < 2 else fib(n-1) + fib(n-2)\n```\n\n- [x] Écrire des cours en Markdown + LaTeX\n- [ ] Réviser avec les Flashcards SM-2\n",
        });
      }
      return this.db;
    }

    async _tx(store, mode = "readonly") {
      const db = await this.open();
      return db.transaction(store, mode).objectStore(store);
    }

    _req(r) {
      return new Promise((resolve, reject) => {
        r.onsuccess = () => resolve(r.result);
        r.onerror = () => reject(r.error);
      });
    }

    async _getAll(store) {
      return this._req((await this._tx(store)).getAll());
    }
    async _get(store, key) {
      return this._req((await this._tx(store)).get(key));
    }
    async _put(store, val) {
      return this._req((await this._tx(store, "readwrite")).put(val));
    }
    async _del(store, key) {
      return this._req((await this._tx(store, "readwrite")).delete(key));
    }
    async _clear(store) {
      return this._req((await this._tx(store, "readwrite")).clear());
    }

    async getAssetBlobUrl(filename) {
      if (this.assetUrls.has(filename)) return this.assetUrls.get(filename);
      const rec = await this._get("assets", filename);
      if (!rec || !rec.blob) return null;
      const url = URL.createObjectURL(rec.blob);
      this.assetUrls.set(filename, url);
      return url;
    }
  }

  class CahierStore {
    constructor() {
      this.mode = "browser"; // "api" | "browser"
      this.bdb = new BrowserDB();
    }

    async init() {
      try {
        const ctrl = new AbortController();
        const timer = setTimeout(() => ctrl.abort(), 1200);
        const r = await fetch("./api/health", { signal: ctrl.signal, cache: "no-store" });
        clearTimeout(timer);
        if (r.ok) {
          const data = await r.json();
          if (data && data.status === "ok") {
            this.mode = "api";
            return this.mode;
          }
        }
      } catch (_) {}
      this.mode = "browser";
      await this.bdb.open();
      return this.mode;
    }

    async _apiJson(path, opts = {}) {
      const r = await fetch(path.startsWith("./") ? path : `./${path.replace(/^\//, "")}`, {
        headers: { "Content-Type": "application/json", ...(opts.headers || {}) },
        ...opts,
      });
      if (!r.ok) {
        let msg = `Erreur ${r.status}`;
        try {
          const d = await r.json();
          if (d && d.detail) msg = d.detail;
        } catch (_) {}
        throw new Error(msg);
      }
      return r.json();
    }

    async getTemplates() {
      if (this.mode === "api") return this._apiJson("./api/templates");
      return DEFAULT_TEMPLATES;
    }

    async getSettings() {
      if (this.mode === "api") {
        const s = await this._apiJson("./api/settings");
        return { ...DEFAULT_SETTINGS, ...s };
      }
      const rec = await this.bdb._get("kv", "settings");
      return { ...DEFAULT_SETTINGS, ...(rec ? rec.val : {}) };
    }

    async saveSettings(settings) {
      const merged = { ...DEFAULT_SETTINGS, ...settings };
      if (this.mode === "api") {
        return this._apiJson("./api/settings", { method: "PUT", body: JSON.stringify(merged) });
      }
      await this.bdb._put("kv", { k: "settings", val: merged });
      return merged;
    }

    async listSubjects() {
      if (this.mode === "api") return this._apiJson("./api/subjects");
      const subs = await this.bdb._getAll("subjects");
      const notes = await this.bdb._getAll("notes");
      const counts = {};
      for (const n of notes) counts[n.subject] = (counts[n.subject] || 0) + 1;
      for (const n of notes) {
        if (!subs.some((s) => s.name === n.subject)) subs.push({ name: n.subject });
      }
      return subs
        .map((s) => ({ name: s.name, note_count: counts[s.name] || 0 }))
        .sort((a, b) => a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
    }

    async createSubject(name) {
      if (this.mode === "api") {
        return this._apiJson("./api/subjects", { method: "POST", body: JSON.stringify({ name }) });
      }
      const safe = sanitizeSegment(name, "Nouvelle-matiere");
      await this.bdb._put("subjects", { name: safe });
      const notes = await this.bdb._getAll("notes");
      return { name: safe, note_count: notes.filter((n) => n.subject === safe).length };
    }

    async renameSubject(oldName, newName) {
      if (this.mode === "api") {
        return this._apiJson(`./api/subjects/${encodeURIComponent(oldName)}/rename`, {
          method: "PUT",
          body: JSON.stringify({ new_name: newName }),
        });
      }
      const safeNew = sanitizeSegment(newName, "");
      if (!safeNew || safeNew === oldName) return { renamed: true, moved: [] };
      const notes = await this.bdb._getAll("notes");
      const moved = [];
      await this.bdb._del("subjects", oldName);
      await this.bdb._put("subjects", { name: safeNew });
      for (const n of notes) {
        if (n.subject === oldName) {
          const stem = n.id.split("/")[1] || slugifyFilename(n.title);
          const newId = `${safeNew}/${stem}`;
          await this.bdb._del("notes", n.id);
          await this.bdb._put("notes", { ...n, id: newId, subject: safeNew, updated_at: nowIso() });
          moved.push({ old: n.id, new: newId });
        }
      }
      return { renamed: true, moved };
    }

    async trashSubject(name) {
      if (this.mode === "api") {
        return this._apiJson(`./api/subjects/${encodeURIComponent(name)}`, { method: "DELETE" });
      }
      const notes = (await this.bdb._getAll("notes")).filter((n) => n.subject === name);
      for (const n of notes) await this.bdb._del("notes", n.id);
      await this.bdb._del("subjects", name);
      const item = {
        id: Math.random().toString(16).slice(2, 14),
        item_type: "subject",
        original_id: name,
        title: name,
        subject: name,
        trash_path: name,
        deleted_at: nowIso(),
        payload_notes: notes,
      };
      await this.bdb._put("trash", item);
      return item;
    }

    async listNotes(subject = null) {
      if (this.mode === "api") {
        const q = subject ? `?subject=${encodeURIComponent(subject)}` : "";
        return this._apiJson(`./api/notes${q}`);
      }
      let notes = await this.bdb._getAll("notes");
      if (subject) notes = notes.filter((n) => n.subject === subject);
      return notes
        .map((n) => ({
          id: n.id,
          title: n.title,
          subject: n.subject,
          tags: n.tags || [],
          kind: n.kind || "cours",
          created_at: n.created_at,
          updated_at: n.updated_at,
          excerpt: makeExcerpt(n.content),
        }))
        .sort((a, b) => (b.updated_at || "").localeCompare(a.updated_at || ""));
    }

    async getNote(id) {
      if (this.mode === "api") return this._apiJson(`./api/notes/${id.split("/").map(encodeURIComponent).join("/")}`);
      const n = await this.bdb._get("notes", id);
      if (!n) throw new Error("Note introuvable.");
      return { ...n, excerpt: makeExcerpt(n.content) };
    }

    async createNote(payload) {
      if (this.mode === "api") {
        return this._apiJson("./api/notes", { method: "POST", body: JSON.stringify(payload) });
      }
      const safeSub = sanitizeSegment(payload.subject || "Général", "Général");
      await this.bdb._put("subjects", { name: safeSub });
      const baseSlug = slugifyFilename(payload.title || "Sans titre");
      const all = await this.bdb._getAll("notes");
      const ids = new Set(all.map((x) => x.id));
      let slug = baseSlug;
      let c = 2;
      while (ids.has(`${safeSub}/${slug}`)) {
        slug = `${baseSlug}-${c++}`;
      }
      const ts = nowIso();
      const note = {
        id: `${safeSub}/${slug}`,
        title: (payload.title || "Sans titre").trim(),
        subject: safeSub,
        tags: payload.tags || [],
        kind: payload.kind || "cours",
        created_at: ts,
        updated_at: ts,
        content: payload.content || "",
      };
      await this.bdb._put("notes", note);
      return { ...note, excerpt: makeExcerpt(note.content) };
    }

    async updateNote(id, payload) {
      if (this.mode === "api") {
        return this._apiJson(`./api/notes/${id.split("/").map(encodeURIComponent).join("/")}`, {
          method: "PUT",
          body: JSON.stringify(payload),
        });
      }
      const existing = await this.bdb._get("notes", id);
      if (!existing) throw new Error("Note introuvable.");
      const newSub = payload.subject ? sanitizeSegment(payload.subject, existing.subject) : existing.subject;
      await this.bdb._put("subjects", { name: newSub });
      let newId = id;
      if (newSub !== existing.subject) {
        const stem = id.split("/")[1] || slugifyFilename(existing.title);
        const ids = new Set((await this.bdb._getAll("notes")).map((x) => x.id));
        let slug = stem;
        let c = 2;
        while (ids.has(`${newSub}/${slug}`)) slug = `${stem}-${c++}`;
        newId = `${newSub}/${slug}`;
        await this.bdb._del("notes", id);
      }
      const updated = {
        ...existing,
        id: newId,
        title: payload.title !== undefined ? payload.title.trim() || "Sans titre" : existing.title,
        subject: newSub,
        content: payload.content !== undefined ? payload.content : existing.content,
        tags: payload.tags !== undefined ? payload.tags : existing.tags,
        kind: payload.kind !== undefined ? payload.kind : existing.kind,
        updated_at: nowIso(),
      };
      await this.bdb._put("notes", updated);
      return { ...updated, excerpt: makeExcerpt(updated.content) };
    }

    async trashNote(id) {
      if (this.mode === "api") {
        return this._apiJson(`./api/notes/${id.split("/").map(encodeURIComponent).join("/")}/trash`, {
          method: "POST",
        });
      }
      const n = await this.bdb._get("notes", id);
      if (!n) return null;
      await this.bdb._del("notes", id);
      const item = {
        id: Math.random().toString(16).slice(2, 14),
        item_type: "note",
        original_id: id,
        title: n.title,
        subject: n.subject,
        trash_path: id,
        deleted_at: nowIso(),
        payload_note: n,
      };
      await this.bdb._put("trash", item);
      return item;
    }

    async listTrash() {
      if (this.mode === "api") return this._apiJson("./api/trash");
      return (await this.bdb._getAll("trash")).sort((a, b) => (b.deleted_at || "").localeCompare(a.deleted_at || ""));
    }

    async restoreTrash(trashId) {
      if (this.mode === "api") return this._apiJson(`./api/trash/${encodeURIComponent(trashId)}/restore`, { method: "POST" });
      const item = await this.bdb._get("trash", trashId);
      if (!item) return null;
      if (item.item_type === "subject") {
        await this.bdb._put("subjects", { name: item.subject });
        for (const n of item.payload_notes || []) await this.bdb._put("notes", n);
      } else if (item.payload_note) {
        await this.bdb._put("subjects", { name: item.payload_note.subject });
        await this.bdb._put("notes", item.payload_note);
      }
      await this.bdb._del("trash", trashId);
      return { restored: true, id: item.original_id };
    }

    async purgeTrash(trashId) {
      if (this.mode === "api") return this._apiJson(`./api/trash/${encodeURIComponent(trashId)}`, { method: "DELETE" });
      await this.bdb._del("trash", trashId);
      return { deleted: true };
    }

    async emptyTrash() {
      if (this.mode === "api") return this._apiJson("./api/trash", { method: "DELETE" });
      await this.bdb._clear("trash");
      return { purged: 0 };
    }

    async searchNotes(query) {
      if (this.mode === "api") return this._apiJson(`./api/search?q=${encodeURIComponent(query)}`);
      const qn = normalizeText(query);
      if (!qn) return [];
      const tokens = qn.split(/\s+/).filter(Boolean);
      const notes = await this.bdb._getAll("notes");
      const out = [];
      for (const n of notes) {
        const hay = normalizeText(`${n.title} ${n.subject} ${(n.tags || []).join(" ")} ${n.content}`);
        if (tokens.every((t) => hay.includes(t))) {
          const idx = normalizeText(n.content || "").indexOf(tokens[0]);
          const snippet =
            idx >= 0
              ? (n.content || "").slice(Math.max(0, idx - 30), idx + 90).replace(/\s+/g, " ")
              : makeExcerpt(n.content, 110);
          out.push({
            id: n.id,
            title: n.title,
            subject: n.subject,
            tags: n.tags || [],
            kind: n.kind || "cours",
            updated_at: n.updated_at,
            snippet,
          });
        }
      }
      return out.slice(0, 25);
    }

    async reindex() {
      if (this.mode === "api") return this._apiJson("./api/reindex", { method: "POST" });
      return { indexed: (await this.bdb._getAll("notes")).length };
    }

    async getNoteLinks(note) {
      if (this.mode === "api") {
        return this._apiJson(`./api/notes/${note.id.split("/").map(encodeURIComponent).join("/")}/links`);
      }
      const all = await this.bdb._getAll("notes");
      const outgoing = extractWikilinks(note.content).map((target) => {
        const key = target.toLowerCase();
        const found = all.find((n) => {
          const slug = (n.id.split("/")[1] || "").toLowerCase();
          return n.id.toLowerCase() === key || (n.title || "").trim().toLowerCase() === key || slug === key;
        });
        return found
          ? { id: found.id, title: found.title, subject: found.subject, exists: true }
          : { id: `new:${target}`, title: target, subject: "", exists: false };
      });
      const tTitle = (note.title || "").trim().toLowerCase();
      const tId = (note.id || "").trim().toLowerCase();
      const tSlug = (note.id.split("/")[1] || "").trim().toLowerCase();
      const backlinks = all
        .filter((other) => other.id !== note.id)
        .filter((other) =>
          extractWikilinks(other.content).some((l) => {
            const low = l.toLowerCase();
            return low === tTitle || low === tId || (tSlug && low === tSlug);
          })
        )
        .map((n) => ({ id: n.id, title: n.title, subject: n.subject, kind: n.kind, updated_at: n.updated_at }));
      return { outgoing, backlinks };
    }

    async generatePrompt(payload) {
      let effectivePayload = { ...payload };
      if (!(effectivePayload.base_prompt || "").trim()) {
        const s = await this.getSettings();
        const custom = s && (s.gemini_base_prompt || "").trim();
        const presetId = (s && s.gemini_prompt_preset) || "examen";
        effectivePayload.base_prompt = custom || GEMINI_PROMPT_PRESETS[presetId] || DEFAULT_GEMINI_BASE_PROMPT;
      }
      if (this.mode === "api") {
        return this._apiJson("./api/prompts/generate", { method: "POST", body: JSON.stringify(effectivePayload) });
      }
      const notes = [];
      for (const id of effectivePayload.note_ids || []) {
        const n = await this.bdb._get("notes", id);
        if (n) notes.push(n);
      }
      return buildPromptLocal(effectivePayload, notes);
    }

    async getConvertPrompt(level, keepExact, extra) {
      if (this.mode === "api") {
        const qs = new URLSearchParams({ study_level: level, keep_exact: String(keepExact), extra });
        return this._apiJson(`./api/prompts/convert-document?${qs}`);
      }
      return buildConvertPromptLocal(level, keepExact, extra);
    }

    async listDecks() {
      if (this.mode === "api") return this._apiJson("./api/revisions");
      return (await this.bdb._getAll("decks")).sort((a, b) => (b.created_at || "").localeCompare(a.created_at || ""));
    }

    async importGeminiResponse(payload) {
      if (this.mode === "api") {
        return this._apiJson("./api/revisions/import", { method: "POST", body: JSON.stringify(payload) });
      }
      if (payload.mode === "new_note") {
        const note = await this.createNote({
          title: (payload.title || "").trim() || "Fiche générée par Gemini",
          subject: payload.subject || "Général",
          content: (payload.raw_text || "").trim(),
          tags: ["gemini", "revision"],
          kind: payload.kind || "fiche",
        });
        return { imported_type: "note", note };
      }
      const extracted = extractDecksFromText(payload.raw_text);
      if (!extracted.length) {
        throw new Error("Aucun bloc JSON de Flashcards ou QCM détecté.");
      }
      const created = [];
      for (const ex of extracted) {
        const deck = {
          id: Math.random().toString(16).slice(2, 14),
          title: (payload.title || "").trim() || ex.title,
          subject: sanitizeSegment(payload.subject || "Général", "Général"),
          deck_type: ex.deck_type,
          source_note_ids: payload.source_note_ids || [],
          items: ex.items,
          created_at: nowIso(),
        };
        await this.bdb._put("decks", deck);
        created.push(deck);
      }
      return { imported_type: "revisions", decks: created };
    }

    async deleteDeck(deckId) {
      if (this.mode === "api") return this._apiJson(`./api/revisions/${encodeURIComponent(deckId)}`, { method: "DELETE" });
      await this.bdb._del("decks", deckId);
      return { deleted: true };
    }

    async getSrsSummary() {
      if (this.mode === "api") return this._apiJson("./api/srs/summary");
      const decks = await this.listDecks();
      const srsAll = await this.bdb._getAll("srs");
      const map = new Map(srsAll.map((s) => [`${s.deck_id}::${s.card_index}`, s]));
      const today = new Date().toISOString().slice(0, 10);
      let total_due = 0;
      const due_by_deck = {};
      for (const d of decks) {
        let due = 0;
        for (let idx = 0; idx < (d.items || []).length; idx++) {
          const st = map.get(`${d.id}::${idx}`);
          if (!st || st.due_date <= today) due++;
        }
        due_by_deck[d.id] = due;
        total_due += due;
      }
      return { total_due, due_by_deck, cards: srsAll };
    }

    async reviewSrs(deckId, cardIndex, quality) {
      if (this.mode === "api") {
        return this._apiJson("./api/srs/review", {
          method: "POST",
          body: JSON.stringify({ deck_id: deckId, card_index: cardIndex, quality }),
        });
      }
      const key = `${deckId}::${cardIndex}`;
      const prev = await this.bdb._get("srs", key);
      const next = sm2Review(prev, deckId, cardIndex, quality);
      await this.bdb._put("srs", { ...next, key });
      return next;
    }

    async recordFocusSession(subject, durationSecs) {
      if (this.mode === "api") {
        return this._apiJson("./api/stats/focus", {
          method: "POST",
          body: JSON.stringify({ subject, duration_secs: durationSecs }),
        });
      }
      await this.bdb._put("sessions", {
        id: Math.random().toString(16).slice(2, 14),
        subject: sanitizeSegment(subject, "Général"),
        duration_secs: durationSecs,
        completed_at: nowIso(),
      });
      return { recorded: true };
    }

    async getSubjectStats() {
      if (this.mode === "api") return this._apiJson("./api/stats/subjects");
      const subs = await this.listSubjects();
      const decks = await this.listDecks();
      const srs = await this.getSrsSummary();
      const srsMap = new Map(srs.cards.map((c) => [`${c.deck_id}::${c.card_index}`, c]));
      const sessions = await this.bdb._getAll("sessions");
      const focusBySub = {};
      for (const s of sessions) {
        const k = (s.subject || "").toLowerCase();
        focusBySub[k] = (focusBySub[k] || 0) + (s.duration_secs || 0);
      }
      const today = new Date().toISOString().slice(0, 10);
      return subs.map((sub) => {
        const focus_minutes = Math.floor((focusBySub[sub.name.toLowerCase()] || 0) / 60);
        let total_cards = 0,
          due_cards = 0,
          reviews_sum = 0,
          correct_sum = 0;
        for (const d of decks.filter((x) => (x.subject || "").toLowerCase() === sub.name.toLowerCase())) {
          total_cards += (d.items || []).length;
          for (let idx = 0; idx < (d.items || []).length; idx++) {
            const st = srsMap.get(`${d.id}::${idx}`);
            if (st) {
              reviews_sum += st.total_reviews || 0;
              correct_sum += st.total_correct || 0;
              if (st.due_date <= today) due_cards++;
            } else {
              due_cards++;
            }
          }
        }
        const mastery_pct = reviews_sum > 0 ? Math.min(100, Math.floor((correct_sum * 100) / reviews_sum)) : 0;
        const cards_up = total_cards > 0 ? Math.floor(((total_cards - due_cards) * 100) / total_cards) : sub.note_count > 0 ? 40 : 0;
        const focus_score = Math.min(100, focus_minutes * 2);
        const readiness_pct = Math.min(100, Math.floor((mastery_pct * 5 + cards_up * 3 + focus_score * 2) / 10));
        return {
          subject: sub.name,
          note_count: sub.note_count,
          focus_minutes,
          total_cards,
          due_cards,
          mastery_pct,
          readiness_pct,
        };
      });
    }

    async checkGrammar(text, language) {
      if (this.mode === "api") {
        return this._apiJson("./api/grammar/check", { method: "POST", body: JSON.stringify({ text, language }) });
      }
      // Appel direct LanguageTool public depuis le navigateur en mode autonome
      try {
        const body = new URLSearchParams({ text: text.slice(0, 15000), language: language === "en" ? "en-US" : "fr" });
        const r = await fetch("https://api.languagetool.org/v2/check", {
          method: "POST",
          headers: { "Content-Type": "application/x-www-form-urlencoded" },
          body,
        });
        if (!r.ok) throw new Error();
        const data = await r.json();
        return {
          language,
          offline: false,
          matches: (data.matches || []).map((m) => ({
            offset: m.offset,
            length: m.length,
            original: text.slice(m.offset, m.offset + m.length),
            message: m.message,
            replacements: (m.replacements || []).slice(0, 5).map((x) => x.value),
          })),
        };
      } catch (_) {
        return { language, offline: true, matches: [], error: "Vérification grammaticale hors ligne." };
      }
    }

    async uploadDrawing(dataUrl, label) {
      if (this.mode === "api") {
        return this._apiJson("./api/assets/drawings", { method: "POST", body: JSON.stringify({ data_url: dataUrl, label }) });
      }
      const isSvg = dataUrl.startsWith("data:image/svg+xml");
      const ext = isSvg ? "svg" : "png";
      const res = await fetch(dataUrl);
      const blob = await res.blob();
      const filename = `schema-${Date.now()}-${Math.random().toString(16).slice(2, 6)}.${ext}`;
      await this.bdb._put("assets", { filename, blob, mime: blob.type || "image/png" });
      const url = `/api/assets/${filename}`;
      return { filename, url, markdown: `![${label || "Schéma"}](${url})` };
    }

    async updateDrawing(filename, dataUrl, label) {
      if (this.mode === "api") {
        return this._apiJson(`./api/assets/drawings/${encodeURIComponent(filename)}`, {
          method: "PUT",
          body: JSON.stringify({ data_url: dataUrl, label }),
        });
      }
      const res = await fetch(dataUrl);
      const blob = await res.blob();
      await this.bdb._put("assets", { filename, blob, mime: "image/png" });
      this.bdb.assetUrls.delete(filename);
      const url = `/api/assets/${filename}`;
      return { filename, url, markdown: `![${label || "Schéma"}](${url})` };
    }

    async uploadGenericAsset(filename, blobOrDataUrl, prefix = "img") {
      const dataUrl =
        typeof blobOrDataUrl === "string"
          ? blobOrDataUrl
          : await new Promise((resolve) => {
              const r = new FileReader();
              r.onload = () => resolve(r.result);
              r.readAsDataURL(blobOrDataUrl);
            });
      if (this.mode === "api") {
        return this._apiJson("./api/assets/upload", {
          method: "POST",
          body: JSON.stringify({ filename, data_b64: dataUrl, prefix }),
        });
      }
      const res = await fetch(dataUrl);
      const blob = await res.blob();
      const ext = (filename.split(".").pop() || "png").toLowerCase();
      const saved = `${prefix}-${Date.now()}-${Math.random().toString(16).slice(2, 6)}.${ext}`;
      await this.bdb._put("assets", { filename: saved, blob, mime: blob.type });
      return { filename: saved, url: `/api/assets/${saved}` };
    }

    async deleteAsset(filename) {
      if (this.mode === "api") {
        return this._apiJson(`./api/assets/${encodeURIComponent(filename)}`, { method: "DELETE" });
      }
      await this.bdb._del("assets", filename);
      this.bdb.assetUrls.delete(filename);
      return { deleted: true };
    }

    async importLocalDocument(file, subject) {
      const b64 = await new Promise((resolve) => {
        const r = new FileReader();
        r.onload = () => resolve(r.result);
        r.readAsDataURL(file);
      });
      if (this.mode === "api") {
        return this._apiJson("./api/import/document", {
          method: "POST",
          body: JSON.stringify({ filename: file.name, data_b64: b64, subject }),
        });
      }
      const ext = (file.name.split(".").pop() || "").toLowerCase();
      let content = "";
      if (ext === "md" || ext === "markdown" || ext === "txt") {
        content = await file.text();
      } else if (ext === "docx" && global.JSZip) {
        const zip = await global.JSZip.loadAsync(file);
        const xmlFile = zip.file("word/document.xml");
        if (xmlFile) {
          const xml = await xmlFile.async("string");
          const doc = new DOMParser().parseFromString(xml, "application/xml");
          const paras = [...doc.getElementsByTagName("w:p")];
          content = paras
            .map((p) => [...p.getElementsByTagName("w:t")].map((t) => t.textContent).join(""))
            .filter((t) => t.trim())
            .join("\n\n");
        }
      } else {
        throw new Error("En mode navigateur autonome, importez un .docx, .md ou .txt (ou lancez ./run.sh pour les PDF).");
      }
      const title = file.name.replace(/\.[^.]+$/, "").replace(/[-_]+/g, " ").trim() || "Document importé";
      return this.createNote({ title, subject, content, tags: ["import"], kind: "cours" });
    }

    async resolveAssetSrc(url) {
      if (!url || !url.startsWith("/api/assets/")) return url;
      if (this.mode === "api") return `.${url}`;
      const fname = url.replace("/api/assets/", "").split("?")[0];
      return (await this.bdb.getAssetBlobUrl(fname)) || url;
    }

    async exportBackupZipBlob() {
      if (this.mode === "api") {
        const r = await fetch("./api/backup/zip");
        if (!r.ok) throw new Error("Erreur export ZIP");
        return r.blob();
      }
      if (!global.JSZip) throw new Error("JSZip indisponible.");
      const zip = new global.JSZip();
      const notes = await this.bdb._getAll("notes");
      for (const n of notes) {
        const stem = n.id.split("/")[1] || slugifyFilename(n.title);
        zip.file(`notes/${n.subject}/${stem}.md`, parseMarkdownToFrontmatterFile(n));
      }
      const assets = await this.bdb._getAll("assets");
      for (const a of assets) {
        if (a.blob) zip.file(`assets/${a.filename}`, a.blob);
      }
      const settings = await this.getSettings();
      zip.file("settings.json", JSON.stringify(settings, null, 2));
      const decks = await this.bdb._getAll("decks");
      zip.file("decks.json", JSON.stringify(decks, null, 2));
      return zip.generateAsync({ type: "blob" });
    }

    async importBackupZipFile(file) {
      if (this.mode === "api") {
        const b64 = await new Promise((resolve) => {
          const r = new FileReader();
          r.onload = () => resolve(r.result);
          r.readAsDataURL(file);
        });
        return this._apiJson("./api/backup/import-zip", { method: "POST", body: JSON.stringify({ data_b64: b64 }) });
      }
      if (!global.JSZip) throw new Error("JSZip indisponible.");
      const zip = await global.JSZip.loadAsync(file);
      let count = 0;
      for (const [relPath, entry] of Object.entries(zip.files)) {
        if (entry.dir) continue;
        const parts = relPath.split("/").filter(Boolean);
        if (parts[0] === "notes" && parts.length >= 3 && parts[parts.length - 1].endsWith(".md")) {
          const subj = sanitizeSegment(parts[1], "Général");
          const stem = sanitizeSegment(parts[parts.length - 1].replace(/\.md$/, ""), "note");
          const raw = await entry.async("string");
          const parsed = parseFrontmatterMarkdown(raw, subj, stem);
          await this.bdb._put("subjects", { name: subj });
          await this.bdb._put("notes", { id: `${subj}/${stem}`, ...parsed });
          count++;
        } else if (parts[0] === "assets" && parts.length === 2) {
          const blob = await entry.async("blob");
          await this.bdb._put("assets", { filename: parts[1], blob, mime: blob.type });
          this.bdb.assetUrls.delete(parts[1]);
          count++;
        } else if (relPath === "settings.json") {
          try {
            const s = JSON.parse(await entry.async("string"));
            await this.saveSettings(s);
          } catch (_) {}
        } else if (relPath === "decks.json") {
          try {
            const ds = JSON.parse(await entry.async("string"));
            for (const d of ds || []) if (d && d.id) await this.bdb._put("decks", d);
          } catch (_) {}
        }
      }
      return { imported: count };
    }

    async gitSnapshot() {
      if (this.mode !== "api") {
        throw new Error("Snapshot Git local disponible uniquement lorsque le serveur local (./run.sh) est actif.");
      }
      return this._apiJson("./api/backup/git-snapshot", { method: "POST" });
    }

    async syncWithGitHub({ owner, repo, branch = "main", token, direction = "pull" }) {
      const headers = {
        Authorization: `Bearer ${token}`,
        Accept: "application/vnd.github+json",
      };
      const apiBase = `https://api.github.com/repos/${encodeURIComponent(owner)}/${encodeURIComponent(repo)}/contents`;

      async function ghGet(path) {
        const r = await fetch(`${apiBase}/${path}?ref=${encodeURIComponent(branch)}`, { headers });
        if (!r.ok) return null;
        return r.json();
      }
      async function ghPut(path, contentB64, message) {
        const existing = await ghGet(path);
        const body = { message, content: contentB64, branch };
        if (existing && existing.sha) body.sha = existing.sha;
        const r = await fetch(`${apiBase}/${path}`, {
          method: "PUT",
          headers: { ...headers, "Content-Type": "application/json" },
          body: JSON.stringify(body),
        });
        if (!r.ok) throw new Error(`GitHub PUT ${path} : ${r.status}`);
      }

      let count = 0;
      if (direction === "push") {
        const notes = this.mode === "api"
          ? await Promise.all((await this.listNotes()).map((m) => this.getNote(m.id)))
          : await this.bdb._getAll("notes");
        for (const n of notes) {
          const stem = n.id.split("/")[1] || slugifyFilename(n.title);
          const md = parseMarkdownToFrontmatterFile(n);
          const b64 = btoa(unescape(encodeURIComponent(md)));
          await ghPut(`data/notes/${n.subject}/${stem}.md`, b64, `Sync Cahier: ${n.title}`);
          count++;
        }
        return { count, message: `${count} note(s) poussée(s) sur GitHub.` };
      }

      // Pull from GitHub data/notes/
      const treeSubjects = await ghGet("data/notes");
      if (!Array.isArray(treeSubjects)) throw new Error("Dossier data/notes introuvable dans ce dépôt GitHub.");
      for (const dir of treeSubjects) {
        if (dir.type !== "dir") continue;
        const files = await ghGet(`data/notes/${dir.name}`);
        if (!Array.isArray(files)) continue;
        for (const f of files) {
          if (f.type !== "file" || !f.name.endsWith(".md")) continue;
          const fileObj = await ghGet(`data/notes/${dir.name}/${f.name}`);
          if (!fileObj || !fileObj.content) continue;
          const raw = decodeURIComponent(escape(atob(fileObj.content.replace(/\n/g, ""))));
          const stem = f.name.replace(/\.md$/, "");
          const parsed = parseFrontmatterMarkdown(raw, dir.name, stem);
          if (this.mode === "api") {
            try {
              await this.updateNote(`${dir.name}/${stem}`, parsed);
            } catch (_) {
              await this.createNote(parsed);
            }
          } else {
            await this.bdb._put("subjects", { name: parsed.subject });
            await this.bdb._put("notes", { id: `${parsed.subject}/${stem}`, ...parsed });
          }
          count++;
        }
      }
      return { count, message: `${count} note(s) récupérée(s) depuis GitHub.` };
    }
  }

  global.CahierStore = new CahierStore();
  global.CahierStore.DEFAULT_GEMINI_BASE_PROMPT = DEFAULT_GEMINI_BASE_PROMPT;
  global.CahierStore.GEMINI_PROMPT_PRESETS = GEMINI_PROMPT_PRESETS;
  global.CahierHelpers = { escapeXml, extractWikilinks, sm2Review, makeExcerpt, DEFAULT_GEMINI_BASE_PROMPT, GEMINI_PROMPT_PRESETS };
})(window);
