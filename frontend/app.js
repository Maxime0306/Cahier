/* === CAHIER — APPLICATION WEB COMPLÈTE (PARITÉ 100% RUST) === */
(function () {
  "use strict";

  const Store = window.CahierStore;
  const $ = (sel) => document.querySelector(sel);
  const $$ = (sel) => [...document.querySelectorAll(sel)];

  const SYMBOLS = {
    logique: [
      ["∀", "\\forall", "Pour tout"], ["∃", "\\exists", "Il existe"], ["∄", "\\nexists", "N'existe pas"],
      ["¬", "\\neg", "Non"], ["∧", "\\land", "Et"], ["∨", "\\lor", "Ou"],
      ["⇒", "\\Rightarrow", "Implique"], ["⇔", "\\Leftrightarrow", "Équivaut"], ["⊤", "\\top", "Vrai"], ["⊥", "\\bot", "Faux"],
    ],
    ensembles: [
      ["∈", "\\in", "Appartient"], ["∉", "\\notin", "N'appartient pas"], ["⊂", "\\subset", "Inclus"],
      ["⊆", "\\subseteq", "Inclus ou égal"], ["∪", "\\cup", "Union"], ["∩", "\\cap", "Intersection"],
      ["∅", "\\emptyset", "Vide"], ["ℝ", "\\mathbb{R}", "Réels"], ["ℕ", "\\mathbb{N}", "Naturels"], ["ℤ", "\\mathbb{Z}", "Entiers"],
    ],
    maths: [
      ["≤", "\\leqslant", "Inférieur ou égal"], ["≥", "\\geqslant", "Supérieur ou égal"], ["≠", "\\neq", "Différent"],
      ["≈", "\\approx", "Environ"], ["≡", "\\equiv", "Congru"], ["∑", "\\sum", "Somme"],
      ["∏", "\\prod", "Produit"], ["∫", "\\int", "Intégrale"], ["√", "\\sqrt{}", "Racine"],
      ["∞", "\\infty", "Infini"], ["∂", "\\partial", "Dérivée partielle"], ["∇", "\\nabla", "Gradient"], ["±", "\\pm", "Plus ou moins"],
    ],
    grec: [
      ["α", "\\alpha", "alpha"], ["β", "\\beta", "beta"], ["γ", "\\gamma", "gamma"], ["δ", "\\delta", "delta"],
      ["ε", "\\varepsilon", "epsilon"], ["θ", "\\theta", "theta"], ["λ", "\\lambda", "lambda"], ["μ", "\\mu", "mu"],
      ["π", "\\pi", "pi"], ["σ", "\\sigma", "sigma"], ["φ", "\\varphi", "phi"], ["ω", "\\omega", "omega"],
      ["Δ", "\\Delta", "Delta"], ["Θ", "\\Theta", "Theta"], ["Σ", "\\Sigma", "Sigma"], ["Ω", "\\Omega", "Omega"],
    ],
    info: [
      ["→", "\\to", "Flèche"], ["↦", "\\mapsto", "Associe"], ["←", "\\leftarrow", "Affectation"],
      ["⋈", "\\bowtie", "Jointure SQL"], ["σ", "\\sigma", "Sélection"], ["π", "\\pi", "Projection"],
      ["⊕", "\\oplus", "XOR"], ["⟨", "\\langle", "Chevron G"], ["⟩", "\\rangle", "Chevron D"], ["‖", "\\Vert", "Norme"],
    ],
  };

  const state = {
    subjects: [],
    notes: [],
    decks: [],
    srsSummary: { total_due: 0, due_by_deck: {}, cards: [] },
    trash: [],
    templates: [],
    settings: {},
    currentNote: null,
    dirty: false,
    filterKind: "",
    filterTag: "",
    openTabIds: [],
    pinnedNoteIds: [],
    selectedPickerIds: new Set(),
    selectedExcerpt: "",
    selectedExcerptSource: "",
    grammarMatches: [],
    findMatches: [],
    findCurrent: 0,
    revTab: "decks",
    activeDeck: null,
    revIdx: 0,
    revFlipped: false,
    pomodoroSecs: 25 * 60,
    pomodoroRunning: false,
    pomodoroIsBreak: false,
    pomodoroTimer: null,
    mediaRecorder: null,
    audioChunks: [],
    audioStartTime: 0,
  };

  let saveTimer = null;
  let previewTimer = null;
  let searchTimer = null;
  let toastTimer = null;

  function esc(s) {
    return (s || "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
  }

  function showToast(msg) {
    const el = $("#toast");
    el.textContent = msg;
    el.classList.remove("hidden");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => el.classList.add("hidden"), 2600);
  }

  function downloadBlob(blob, filename) {
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  function applySettingsToDom(s) {
    const theme = ["light", "dark", "color"].includes(s.theme) ? s.theme : "light";
    document.documentElement.setAttribute("data-theme", theme);
    document.documentElement.setAttribute("data-dyslexia", s.dyslexia_mode ? "true" : "false");
    document.documentElement.setAttribute("data-high-contrast", s.high_contrast ? "true" : "false");
    document.documentElement.style.setProperty("--editor-font-size", `${s.editor_font_size || 14}px`);
    document.documentElement.style.setProperty("--reading-width", `${s.reading_width || 820}px`);

    const hlLink = $("#hljs-theme");
    if (hlLink) {
      hlLink.href =
        theme === "dark"
          ? "https://cdn.jsdelivr.net/npm/highlight.js@11.10.0/styles/github-dark.min.css"
          : "https://cdn.jsdelivr.net/npm/highlight.js@11.10.0/styles/github.min.css";
    }

    $$("#theme-segment .theme-seg-btn").forEach((b) => b.classList.toggle("active", b.dataset.theme === theme));

    const mode = s.view_mode || "split";
    const panes = $("#editor-panes");
    panes.classList.remove("mode-edit", "mode-split", "mode-preview");
    panes.classList.add(`mode-${mode}`);
    $$("#view-switcher .seg-btn").forEach((b) => b.classList.toggle("active", b.dataset.view === mode));

    $("#sidebar").classList.toggle("collapsed", !!s.sidebar_collapsed);
    $("#btn-show-sidebar").classList.toggle("hidden", !s.sidebar_collapsed);
    $("#outline-panel").classList.toggle("hidden", !s.show_outline);
    $("#app-shell").classList.toggle("focus-mode", !!s.focus_mode);

    $("#pref-font-size").value = s.editor_font_size || 14;
    $("#pref-font-val").textContent = s.editor_font_size || 14;
    $("#pref-reading-width").value = s.reading_width || 820;
    $("#pref-width-val").textContent = s.reading_width || 820;
    $("#pref-dyslexia").checked = !!s.dyslexia_mode;
    $("#pref-high-contrast").checked = !!s.high_contrast;

    if ($("#grammar-lang") && s.grammar_lang) $("#grammar-lang").value = s.grammar_lang;
    if ($("#ai-level") && s.ai_level) $("#ai-level").value = s.ai_level;
    if ($("#ai-detail") && s.ai_detail) $("#ai-detail").value = s.ai_detail;
    if ($("#ai-strict-only")) $("#ai-strict-only").checked = !!s.ai_strict_only;
    if (s.symbol_mode) {
      $$(".sym-mode-btn").forEach((b) => b.classList.toggle("active", b.dataset.mode === s.symbol_mode));
    }
    const activePreset = (s.gemini_base_prompt || "").trim() ? "custom" : s.gemini_prompt_preset || "examen";
    if ($("#ai-preset")) $("#ai-preset").value = activePreset;
    $$(".gemini-preset-btn").forEach((b) => b.classList.toggle("active", b.dataset.preset === activePreset));
  }

  async function persistSettings() {
    state.settings.open_tab_ids = state.openTabIds;
    state.settings.pinned_note_ids = state.pinnedNoteIds;
    try {
      await Store.saveSettings(state.settings);
    } catch (_) {}
  }

  function insertAtCursor(text) {
    const ta = $("#note-content");
    const start = ta.selectionStart ?? ta.value.length;
    const end = ta.selectionEnd ?? ta.value.length;
    ta.value = ta.value.slice(0, start) + text + ta.value.slice(end);
    ta.selectionStart = ta.selectionEnd = start + text.length;
    ta.focus();
    schedulePreviewAndSave();
  }

  function wrapSelection(before, after, fallback) {
    const ta = $("#note-content");
    const start = ta.selectionStart ?? ta.value.length;
    const end = ta.selectionEnd ?? ta.value.length;
    const sel = ta.value.slice(start, end) || fallback;
    ta.value = ta.value.slice(0, start) + before + sel + after + ta.value.slice(end);
    ta.selectionStart = start + before.length;
    ta.selectionEnd = start + before.length + sel.length;
    ta.focus();
    schedulePreviewAndSave();
  }

  // === RENDU MARKDOWN + LATEX + CALLOUTS + CHECKBOXES + WIKILINKS ===
  async function renderPreview() {
    const raw = $("#note-content").value || "";
    const container = $("#preview-inner");
    const words = raw.trim() ? raw.trim().split(/\s+/).length : 0;
    $("#stat-words").textContent = words;
    $("#stat-read").textContent = `~${Math.max(1, Math.ceil(words / 200))} min`;

    // Protéger les blocs de code puis les formules $$...$$ et $...$ pour que Marked ne corrompe pas LaTeX
    const codeTokens = [];
    let safeMd = raw.replace(/```[\s\S]*?```/g, (m) => {
      const idx = codeTokens.length;
      codeTokens.push(m);
      return `@@CODE_${idx}@@`;
    });

    const mathTokens = [];
    safeMd = safeMd.replace(/\$\$([\s\S]*?)\$\$/g, (_, inner) => {
      const idx = mathTokens.length;
      mathTokens.push({ display: true, expr: inner.trim() });
      return `\n\n<div class="math-slot" data-mid="${idx}"></div>\n\n`;
    });
    safeMd = safeMd.replace(/\$([^$\n]+?)\$/g, (_, inner) => {
      const idx = mathTokens.length;
      mathTokens.push({ display: false, expr: inner.trim() });
      return `<span class="math-slot" data-mid="${idx}"></span>`;
    });

    // Protéger les audios [Label](/api/assets/file.wav) et images ![]()
    let schemasCount = 0;
    safeMd = safeMd.replace(
      /^\[([^\]]*)\]\((\/api\/assets\/([a-zA-Z0-9._-]+\.(?:wav|ogg|mp3|m4a|webm))(?:\?[^)]*)?)\)$/gmi,
      (_, lbl, url, fname) =>
        `<div class="audio-card" data-audio-url="${esc(url)}" data-filename="${esc(fname)}"><span>🎙 ${esc(lbl || "Mémo vocal")}</span><div class="audio-card-actions"><audio controls src=""></audio><button class="btn btn-danger btn-sm audio-del-btn" title="Supprimer le mémo vocal">Supprimer</button></div></div>`
    );
    safeMd = safeMd.replace(
      /^!\[([^\]]*)\]\((\/api\/assets\/([a-zA-Z0-9._-]+\.(?:png|jpg|jpeg|webp|svg))(?:\?[^)]*)?)\)$/gm,
      (_, alt, url, fname) => {
        schemasCount++;
        return `<div class="schema-card" data-asset-url="${esc(url)}" data-filename="${esc(fname)}" data-alt="${esc(alt || "Schéma")}"><div class="schema-card-header"><span>${esc(alt || "Schéma")}</span><div style="display:flex;gap:6px"><button class="btn-subtle btn-sm schema-edit-btn">Modifier</button><button class="btn btn-danger btn-sm schema-del-btn">Supprimer</button></div></div><div class="schema-img-frame"><img src="" alt="${esc(alt)}" /></div></div>`;
      }
    );

    // Wikilinks [[...]]
    safeMd = safeMd.replace(/\[\[([^\[\]]+?)\]\]/g, (_, inner) => {
      const target = inner.split("|")[0].trim();
      const label = (inner.split("|")[1] || target).trim();
      const key = target.toLowerCase();
      const found = state.notes.find((n) => {
        const slug = (n.id.split("/")[1] || "").toLowerCase();
        return n.id.toLowerCase() === key || (n.title || "").trim().toLowerCase() === key || slug === key;
      });
      return found
        ? `<a class="wikilink-pill" data-wiki-id="${esc(found.id)}">${esc(label)}</a>`
        : `<a class="wikilink-pill missing" data-wiki-create="${esc(target)}">${esc(label)} (à créer)</a>`;
    });

    // Restaurer code
    safeMd = safeMd.replace(/@@CODE_(\d+)@@/g, (_, idx) => codeTokens[Number(idx)]);

    let html = window.marked ? window.marked.parse(safeMd, { breaks: true, gfm: true }) : `<pre>${esc(raw)}</pre>`;

    // Transformer les blockquotes Callout > [!NOTE] / [!IMPORTANT] / [!ATTENTION] / [!THÉORÈME]
    const tmp = document.createElement("div");
    tmp.innerHTML = html;

    tmp.querySelectorAll("blockquote").forEach((bq) => {
      const firstP = bq.querySelector("p");
      if (!firstP) return;
      const txt = firstP.innerHTML;
      const m = txt.match(/^\[!([A-Za-zÀ-ÖØ-öø-ÿ_]+)\]\s*([\s\S]*)$/);
      if (m) {
        const typeRaw = m[1].toUpperCase();
        const isAttn = typeRaw.includes("ATTENTION") || typeRaw.includes("WARNING");
        const box = document.createElement("div");
        box.className = `callout ${isAttn ? "callout-attention" : ""}`;
        const lines = m[2].split(/<br\s*\/?>|\n/);
        const title = lines[0] || typeRaw;
        firstP.innerHTML = lines.slice(1).join("<br>");
        box.innerHTML = `<div class="callout-title">${title}</div>`;
        while (bq.firstChild) box.appendChild(bq.firstChild);
        bq.replaceWith(box);
      }
    });

    // Cases à cocher interactives reliées aux lignes source
    const srcLines = raw.split(/\r?\n/);
    const chkLineIndices = [];
    srcLines.forEach((ln, idx) => {
      if (/^\s*[-*+]\s+\[[ xX]\]\s+/.test(ln)) chkLineIndices.push(idx);
    });
    let chkCursor = 0;
    tmp.querySelectorAll('li input[type="checkbox"]').forEach((cb) => {
      const li = cb.closest("li");
      if (li) {
        li.classList.add("task-list-item");
        if (cb.checked) li.classList.add("checked");
        const lineIdx = chkLineIndices[chkCursor++];
        cb.disabled = false;
        cb.dataset.sourceLine = String(lineIdx ?? -1);
        // Envelopper le texte dans un span pour barrer proprement
        const span = document.createElement("span");
        while (cb.nextSibling) span.appendChild(cb.nextSibling);
        li.appendChild(span);
      }
    });

    // Rendu KaTeX
    tmp.querySelectorAll(".math-slot").forEach((slot) => {
      const item = mathTokens[Number(slot.dataset.mid)];
      if (!item) return;
      if (window.katex) {
        try {
          window.katex.render(item.expr, slot, { displayMode: item.display, throwOnError: false });
          return;
        } catch (_) {}
      }
      slot.textContent = item.expr;
    });

    // Highlight.js
    const codeBlocks = tmp.querySelectorAll("pre code");
    $("#stat-code").textContent = codeBlocks.length;
    $("#stat-schemas").textContent = schemasCount;
    if (window.hljs) {
      codeBlocks.forEach((el) => {
        try { window.hljs.highlightElement(el); } catch (_) {}
      });
    }

    // Plan du cours
    const outlineEl = $("#outline-list");
    outlineEl.innerHTML = "";
    tmp.querySelectorAll("h1, h2, h3, h4").forEach((h, idx) => {
      h.id = `sec-${idx}`;
      const lvl = Number(h.tagName.slice(1));
      const row = document.createElement("div");
      row.className = "outline-item";
      row.style.paddingLeft = `${(lvl - 1) * 10 + 8}px`;
      row.textContent = h.textContent;
      row.onclick = () => {
        const target = container.querySelector(`#sec-${idx}`);
        if (target) target.scrollIntoView({ behavior: "smooth", block: "start" });
      };
      outlineEl.appendChild(row);
    });

    // Pied de note : Tags cliquables + Wikilinks + Rétroliens
    const footer = document.createElement("div");
    footer.className = "preview-footer";

    const tags = ($("#note-tags").value || "")
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    if (tags.length) {
      const tRow = document.createElement("div");
      tRow.className = "chips-row";
      for (const tg of tags) {
        const b = document.createElement("button");
        b.className = "tag-chip";
        b.textContent = `#${tg}`;
        b.onclick = () => toggleTagFilter(tg);
        tRow.appendChild(b);
      }
      footer.appendChild(tRow);
    }

    container.innerHTML = "";
    while (tmp.firstChild) container.appendChild(tmp.firstChild);
    container.appendChild(footer);

    // Résoudre les images et audios (API locale vs IndexedDB blob)
    for (const card of container.querySelectorAll(".schema-card")) {
      const img = card.querySelector("img");
      const src = await Store.resolveAssetSrc(card.dataset.assetUrl);
      if (img) img.src = src;
      card.querySelector(".schema-edit-btn").onclick = () => openDrawingModal(card.dataset.filename, card.dataset.alt);
      card.querySelector(".schema-del-btn").onclick = async () => {
        await Store.deleteAsset(card.dataset.filename);
        const ta = $("#note-content");
        ta.value = ta.value
          .split(/\r?\n/)
          .filter((l) => !l.includes(card.dataset.filename))
          .join("\n");
        schedulePreviewAndSave();
        showToast("Schéma supprimé.");
      };
    }

    for (const ac of container.querySelectorAll(".audio-card")) {
      const audio = ac.querySelector("audio");
      if (audio) audio.src = await Store.resolveAssetSrc(ac.dataset.audioUrl);
      const delBtn = ac.querySelector(".audio-del-btn");
      if (delBtn) {
        delBtn.onclick = async () => {
          const fname = ac.dataset.filename;
          if (!fname) return;
          await Store.deleteAsset(fname);
          const ta = $("#note-content");
          ta.value = ta.value
            .split(/\r?\n/)
            .filter((l) => !l.includes(fname))
            .join("\n");
          schedulePreviewAndSave();
          showToast("Mémo vocal supprimé.");
        };
      }
    }

    // Events cases à cocher & wikilinks
    container.querySelectorAll('input[type="checkbox"]').forEach((cb) => {
      cb.onchange = () => {
        const lineIdx = Number(cb.dataset.sourceLine);
        if (lineIdx < 0) return;
        const ta = $("#note-content");
        const lines = ta.value.split(/\r?\n/);
        if (lines[lineIdx]) {
          lines[lineIdx] = cb.checked
            ? lines[lineIdx].replace(/\[ \]/, "[x]")
            : lines[lineIdx].replace(/\[[xX]\]/, "[ ]");
          ta.value = lines.join("\n");
          schedulePreviewAndSave();
        }
      };
    });

    container.querySelectorAll("[data-wiki-id]").forEach((a) => {
      a.onclick = () => openNote(a.dataset.wikiId);
    });
    container.querySelectorAll("[data-wiki-create]").forEach((a) => {
      a.onclick = async () => {
        const created = await Store.createNote({
          title: a.dataset.wikiCreate,
          subject: state.currentNote ? state.currentNote.subject : "Général",
          content: `# ${a.dataset.wikiCreate}\n\n`,
          tags: [],
          kind: "cours",
        });
        await refreshData();
        await openNote(created.id);
      };
    });

    // Rétroliens & liens sortants
    if (state.currentNote) {
      try {
        const links = await Store.getNoteLinks(state.currentNote);
        if ((links.outgoing || []).length || (links.backlinks || []).length) {
          const card = document.createElement("div");
          card.className = "links-card";
          if (links.outgoing.length) {
            const t = document.createElement("div");
            t.className = "links-card-title";
            t.textContent = "LIENS CITÉS [[...]]";
            card.appendChild(t);
            const row = document.createElement("div");
            row.className = "chips-row";
            for (const lk of links.outgoing) {
              const btn = document.createElement("button");
              btn.className = "tag-chip";
              btn.textContent = lk.exists ? lk.title : `${lk.title} (à créer)`;
              btn.onclick = () => (lk.exists ? openNote(lk.id) : null);
              row.appendChild(btn);
            }
            card.appendChild(row);
          }
          if (links.backlinks.length) {
            const t = document.createElement("div");
            t.className = "links-card-title";
            t.style.marginTop = "8px";
            t.textContent = "RÉTROLIENS (PAGES QUI CITENT CE COURS)";
            card.appendChild(t);
            const row = document.createElement("div");
            row.className = "chips-row";
            for (const bl of links.backlinks) {
              const btn = document.createElement("button");
              btn.className = "tag-chip";
              btn.textContent = `${bl.subject} · ${bl.title}`;
              btn.onclick = () => openNote(bl.id);
              row.appendChild(btn);
            }
            card.appendChild(row);
          }
          footer.appendChild(card);
        }
      } catch (_) {}
    }
  }

  // === SIDEBAR, ONGLETS & ACCUEIL ===
  function renderSidebar() {
    const tree = $("#subjects-tree");
    tree.innerHTML = "";
    const activeId = state.currentNote ? state.currentNote.id : "";
    const collapsed = new Set(state.settings.collapsed_subjects || []);

    const subNames = state.subjects.map((s) => s.name);
    if (!subNames.length) subNames.push("Général");

    const bySub = {};
    subNames.forEach((s) => (bySub[s] = []));
    for (const n of state.notes) {
      if (state.filterKind && n.kind !== state.filterKind) continue;
      if (state.filterTag && !(n.tags || []).some((t) => t.toLowerCase() === state.filterTag.toLowerCase())) continue;
      if (!bySub[n.subject]) bySub[n.subject] = [];
      bySub[n.subject].push(n);
    }

    for (const sub of subNames) {
      const list = bySub[sub] || [];
      if ((state.filterKind || state.filterTag) && !list.length) continue;
      const isCol = collapsed.has(sub);

      const sRow = document.createElement("div");
      sRow.className = "subject-row";
      sRow.innerHTML = `<span>${isCol ? "▸" : "▾"}</span><span>📁</span><span style="flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(sub)}</span><span class="subject-row-actions"><button class="icon-btn tiny sub-ren" title="Renommer">✎</button><button class="icon-btn tiny sub-add" title="Nouveau cours">+</button><button class="icon-btn tiny danger sub-del" title="Mettre en corbeille">🗑</button></span>`;
      sRow.onclick = (e) => {
        if (e.target.closest(".subject-row-actions")) return;
        if (isCol) collapsed.delete(sub);
        else collapsed.add(sub);
        state.settings.collapsed_subjects = [...collapsed];
        persistSettings();
        renderSidebar();
      };
      sRow.querySelector(".sub-add").onclick = (e) => {
        e.stopPropagation();
        openCreateModal(sub);
      };
      sRow.querySelector(".sub-ren").onclick = async (e) => {
        e.stopPropagation();
        const nn = prompt(`Renommer la matière « ${sub} » en :`, sub);
        if (nn && nn.trim() && nn.trim() !== sub) {
          await Store.renameSubject(sub, nn.trim());
          await refreshData();
          showToast("Matière renommée.");
        }
      };
      sRow.querySelector(".sub-del").onclick = async (e) => {
        e.stopPropagation();
        if (confirm(`Mettre la matière « ${sub} » et ses cours à la corbeille ?`)) {
          await Store.trashSubject(sub);
          if (state.currentNote && state.currentNote.subject === sub) showHome();
          await refreshData();
          showToast("Matière déplacée à la corbeille.");
        }
      };
      tree.appendChild(sRow);

      if (!isCol) {
        for (const n of list) {
          const nRow = document.createElement("div");
          nRow.className = `note-row ${n.id === activeId ? "active" : ""}`;
          const icon = n.kind === "fiche" ? "📝" : n.kind === "exercices" ? "✏️" : "📄";
          nRow.innerHTML = `<span>${icon}</span><span class="note-row-title">${esc(n.title)}</span><span class="note-kind-badge">${esc(n.kind)}</span>`;
          nRow.onclick = () => openNote(n.id);
          tree.appendChild(nRow);
        }
      }
    }

    // Selects de matières
    const subOpts = subNames.map((s) => `<option value="${esc(s)}">${esc(s)}</option>`).join("");
    ["#note-subject", "#create-subject", "#convert-note-subject", "#import-subject"].forEach((id) => {
      const el = $(id);
      if (el) el.innerHTML = subOpts;
    });
    if (state.currentNote) $("#note-subject").value = state.currentNote.subject;

    renderTabs();
    renderHome();
  }

  function renderTabs() {
    const listEl = $("#tabs-list");
    listEl.innerHTML = "";
    const activeId = state.currentNote ? state.currentNote.id : "";
    const map = new Map(state.notes.map((n) => [n.id, n]));
    state.openTabIds = state.openTabIds.filter((id) => map.has(id));

    for (const id of state.openTabIds) {
      const n = map.get(id);
      const chip = document.createElement("div");
      chip.className = `tab-chip ${id === activeId ? "active" : ""}`;
      chip.innerHTML = `<span class="tab-chip-title">${esc(n.title)}</span><button class="tab-close">✕</button>`;
      chip.onclick = (e) => {
        if (e.target.classList.contains("tab-close")) {
          state.openTabIds = state.openTabIds.filter((x) => x !== id);
          if (id === activeId) {
            const next = state.openTabIds[state.openTabIds.length - 1];
            if (next) openNote(next);
            else showHome();
          } else {
            persistSettings();
            renderTabs();
          }
          return;
        }
        openNote(id);
      };
      listEl.appendChild(chip);
    }
  }

  function renderHome() {
    const pinnedSet = new Set(state.pinnedNoteIds);
    const pinnedNotes = state.notes.filter((n) => pinnedSet.has(n.id));
    $("#home-pinned-wrap").classList.toggle("hidden", !pinnedNotes.length);
    const makeCard = (n) => {
      const d = document.createElement("div");
      d.className = "note-card";
      d.innerHTML = `<div class="note-card-meta">${esc(n.subject)} · ${esc(n.kind)}</div><div class="note-card-title">${esc(n.title)}</div><div class="note-card-excerpt">${esc(n.excerpt || "Cours vide")}</div>`;
      d.onclick = () => openNote(n.id);
      return d;
    };
    const pGrid = $("#home-pinned-grid");
    pGrid.innerHTML = "";
    pinnedNotes.forEach((n) => pGrid.appendChild(makeCard(n)));

    const rGrid = $("#home-recent-grid");
    rGrid.innerHTML = "";
    state.notes.slice(0, 3).forEach((n) => rGrid.appendChild(makeCard(n)));
  }

  function showHome() {
    state.currentNote = null;
    $("#home-screen").classList.remove("hidden");
    $("#page-scroll").classList.add("hidden");
    $("#view-switcher").classList.add("hidden");
    $("#btn-pin-note").classList.add("hidden");
    $("#btn-delete-note").classList.add("hidden");
    $("#crumb-subject").textContent = "Cahier";
    $("#crumb-title").textContent = "Accueil";
    renderSidebar();
  }

  async function openNote(id) {
    if (state.dirty) await saveCurrentNote();
    const note = await Store.getNote(id);
    state.currentNote = note;
    if (!state.openTabIds.includes(note.id)) {
      state.openTabIds.push(note.id);
      if (state.openTabIds.length > 8) state.openTabIds.shift();
    }
    $("#home-screen").classList.add("hidden");
    $("#page-scroll").classList.remove("hidden");
    $("#view-switcher").classList.remove("hidden");
    $("#btn-pin-note").classList.remove("hidden");
    $("#btn-delete-note").classList.remove("hidden");

    $("#crumb-subject").textContent = note.subject;
    $("#crumb-title").textContent = note.title;
    $("#note-title").value = note.title;
    $("#note-subject").value = note.subject;
    $("#note-kind").value = note.kind || "cours";
    $("#note-tags").value = (note.tags || []).join(", ");
    $("#note-content").value = note.content || "";
    $("#save-status").textContent = "Enregistré";

    const isPinned = state.pinnedNoteIds.includes(note.id);
    $("#btn-pin-note").textContent = isPinned ? "★" : "☆";

    state.settings.last_note_id = note.id;
    state.dirty = false;
    await persistSettings();
    renderSidebar();
    await renderPreview();
    $("#note-preview").scrollTop = 0;
  }

  async function saveCurrentNote() {
    if (!state.currentNote) return;
    const oldId = state.currentNote.id;
    const payload = {
      title: $("#note-title").value.trim() || "Sans titre",
      subject: $("#note-subject").value,
      kind: $("#note-kind").value,
      tags: $("#note-tags").value.split(",").map((s) => s.trim()).filter(Boolean),
      content: $("#note-content").value,
    };
    const updated = await Store.updateNote(oldId, payload);
    state.currentNote = updated;
    state.dirty = false;
    $("#save-status").textContent = "Enregistré";
    $("#crumb-subject").textContent = updated.subject;
    $("#crumb-title").textContent = updated.title;

    if (oldId !== updated.id) {
      state.openTabIds = state.openTabIds.map((x) => (x === oldId ? updated.id : x));
      state.pinnedNoteIds = state.pinnedNoteIds.map((x) => (x === oldId ? updated.id : x));
      if (state.selectedPickerIds.delete(oldId)) state.selectedPickerIds.add(updated.id);
      await refreshData();
    } else {
      const idx = state.notes.findIndex((n) => n.id === updated.id);
      if (idx >= 0) {
        state.notes[idx] = { ...state.notes[idx], ...updated };
      }
      renderSidebar();
    }
    state.settings.last_note_id = updated.id;
    await persistSettings();
  }

  function schedulePreviewAndSave() {
    state.dirty = true;
    $("#save-status").textContent = "Enregistrement…";
    clearTimeout(previewTimer);
    previewTimer = setTimeout(() => renderPreview(), 120);
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => saveCurrentNote(), 450);
  }

  function toggleTagFilter(tag) {
    state.filterTag = state.filterTag.toLowerCase() === tag.toLowerCase() ? "" : tag;
    $("#active-tag-chip").classList.toggle("hidden", !state.filterTag);
    $("#active-tag-label").textContent = `#${state.filterTag}`;
    renderSidebar();
  }

  async function refreshData() {
    const [subs, notes, decks, srs, trash] = await Promise.all([
      Store.listSubjects(),
      Store.listNotes(),
      Store.listDecks(),
      Store.getSrsSummary(),
      Store.listTrash(),
    ]);
    state.subjects = subs;
    state.notes = notes;
    state.decks = decks;
    state.srsSummary = srs;
    state.trash = trash;
    $("#revisions-badge").textContent = srs.total_due ?? 0;
    $("#trash-badge").textContent = trash.length;
    renderSidebar();
  }

  // === POMODORO ===
  function updatePomodoroDisplay() {
    const m = String(Math.floor(state.pomodoroSecs / 60)).padStart(2, "0");
    const s = String(state.pomodoroSecs % 60).padStart(2, "0");
    $("#btn-pomodoro").textContent = `${state.pomodoroIsBreak ? "☕" : "⏱"} ${m}:${s}`;
    $("#btn-pomodoro").classList.toggle("running", state.pomodoroRunning);
  }

  function togglePomodoro() {
    if (state.pomodoroRunning) {
      state.pomodoroRunning = false;
      clearInterval(state.pomodoroTimer);
      updatePomodoroDisplay();
      return;
    }
    state.pomodoroRunning = true;
    updatePomodoroDisplay();
    state.pomodoroTimer = setInterval(async () => {
      const workMins = Math.max(1, Math.min(120, Number(state.settings.pomodoro_work_mins || 25)));
      const breakMins = Math.max(1, Math.min(60, Number(state.settings.pomodoro_break_mins || 5)));
      if (state.pomodoroSecs > 0) {
        state.pomodoroSecs--;
      } else {
        if (!state.pomodoroIsBreak) {
          state.settings.pomodoro_sessions = (state.settings.pomodoro_sessions || 0) + 1;
          await persistSettings();
          await Store.recordFocusSession(state.currentNote ? state.currentNote.subject : "Général", workMins * 60);
          state.pomodoroIsBreak = true;
          state.pomodoroSecs = breakMins * 60;
          showToast(`Session Focus terminée ! Pause de ${breakMins} minute(s).`);
        } else {
          state.pomodoroIsBreak = false;
          state.pomodoroSecs = workMins * 60;
          showToast("Pause terminée — prêt pour une session Focus !");
        }
      }
      updatePomodoroDisplay();
    }, 1000);
  }

  // === NOUVEAU COURS & TEMPLATES ===
  function openCreateModal(defaultSubject = null) {
    $("#create-title").value = "";
    if (defaultSubject) $("#create-subject").value = defaultSubject;
    $("#create-template").innerHTML = state.templates
      .map((t, i) => `<option value="${i}">${esc(t.label)}</option>`)
      .join("");
    $("#create-modal").classList.remove("hidden");
    $("#create-title").focus();
  }

  // === DESSIN CANVAS ===
  const draw = {
    tool: "pen",
    color: "#2f2f2f",
    width: 4,
    grid: true,
    drawing: false,
    startX: 0,
    startY: 0,
    lastX: 0,
    lastY: 0,
    history: [],
    hIdx: -1,
    snap: null,
    editingFilename: null,
  };

  function paintGrid(ctx, w, h) {
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(0, 0, w, h);
    if (!draw.grid) return;
    ctx.strokeStyle = "#eef0f4";
    ctx.lineWidth = 1;
    for (let x = 0; x < w; x += 20) {
      ctx.beginPath(); ctx.moveTo(x + 0.5, 0); ctx.lineTo(x + 0.5, h); ctx.stroke();
    }
    for (let y = 0; y < h; y += 20) {
      ctx.beginPath(); ctx.moveTo(0, y + 0.5); ctx.lineTo(w, y + 0.5); ctx.stroke();
    }
  }

  function pushDrawHistory() {
    const canvas = $("#drawing-canvas");
    const ctx = canvas.getContext("2d");
    draw.history = draw.history.slice(0, draw.hIdx + 1);
    draw.history.push(ctx.getImageData(0, 0, canvas.width, canvas.height));
    if (draw.history.length > 30) draw.history.shift();
    draw.hIdx = draw.history.length - 1;
  }

  async function openDrawingModal(editFilename = null, editLabel = "") {
    draw.editingFilename = editFilename;
    $("#drawing-modal-title").textContent = editFilename ? `Modifier : ${editFilename}` : "Tableau de schéma";
    $("#drawing-label").value = editLabel || "";
    $("#drawing-modal").classList.remove("hidden");

    const canvas = $("#drawing-canvas");
    const ctx = canvas.getContext("2d");
    paintGrid(ctx, canvas.width, canvas.height);
    if (editFilename) {
      const url = await Store.resolveAssetSrc(`/api/assets/${editFilename}`);
      const img = new Image();
      img.onload = () => {
        ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
        draw.history = [];
        draw.hIdx = -1;
        pushDrawHistory();
      };
      img.src = url;
    } else {
      draw.history = [];
      draw.hIdx = -1;
      pushDrawHistory();
    }
  }

  function initDrawingEvents() {
    const canvas = $("#drawing-canvas");
    const ctx = canvas.getContext("2d");
    const coords = (e) => {
      const r = canvas.getBoundingClientRect();
      return [
        ((e.clientX - r.left) * canvas.width) / r.width,
        ((e.clientY - r.top) * canvas.height) / r.height,
      ];
    };

    $$(".draw-tool").forEach((b) => {
      b.onclick = () => {
        draw.tool = b.dataset.tool;
        $$(".draw-tool").forEach((x) => x.classList.toggle("active", x === b));
      };
    });
    $$(".swatch").forEach((b) => {
      b.onclick = () => {
        draw.color = b.dataset.color;
        $$(".swatch").forEach((x) => x.classList.toggle("active", x === b));
      };
    });
    $("#draw-width").oninput = (e) => (draw.width = Number(e.target.value));
    $("#draw-grid").onchange = (e) => {
      draw.grid = e.target.checked;
      paintGrid(ctx, canvas.width, canvas.height);
      pushDrawHistory();
    };
    $("#draw-zoom").onchange = (e) => {
      canvas.style.transform = `scale(${e.target.value})`;
    };
    $("#btn-draw-undo").onclick = () => {
      if (draw.hIdx > 0) ctx.putImageData(draw.history[--draw.hIdx], 0, 0);
    };
    $("#btn-draw-redo").onclick = () => {
      if (draw.hIdx + 1 < draw.history.length) ctx.putImageData(draw.history[++draw.hIdx], 0, 0);
    };
    $("#btn-draw-clear").onclick = () => {
      paintGrid(ctx, canvas.width, canvas.height);
      pushDrawHistory();
    };

    canvas.onpointerdown = (e) => {
      const [x, y] = coords(e);
      if (draw.tool === "text") {
        const txt = prompt("Texte à placer sur le schéma :");
        if (txt) {
          ctx.fillStyle = draw.color;
          ctx.font = `${Math.max(14, draw.width * 3.5)}px -apple-system, sans-serif`;
          ctx.fillText(txt, x, y);
          pushDrawHistory();
        }
        return;
      }
      draw.drawing = true;
      draw.startX = draw.lastX = x;
      draw.startY = draw.lastY = y;
      draw.snap = ctx.getImageData(0, 0, canvas.width, canvas.height);
    };

    canvas.onpointermove = (e) => {
      if (!draw.drawing) return;
      const [x, y] = coords(e);
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      if (draw.tool === "pen" || draw.tool === "eraser") {
        ctx.strokeStyle = draw.tool === "eraser" ? "#ffffff" : draw.color;
        ctx.lineWidth = draw.tool === "eraser" ? draw.width * 3 : draw.width;
        ctx.beginPath();
        ctx.moveTo(draw.lastX, draw.lastY);
        ctx.lineTo(x, y);
        ctx.stroke();
        draw.lastX = x;
        draw.lastY = y;
      } else {
        ctx.putImageData(draw.snap, 0, 0);
        ctx.strokeStyle = draw.color;
        ctx.lineWidth = draw.width;
        ctx.beginPath();
        if (draw.tool === "line" || draw.tool === "arrow") {
          ctx.moveTo(draw.startX, draw.startY);
          ctx.lineTo(x, y);
          ctx.stroke();
          if (draw.tool === "arrow") {
            const ang = Math.atan2(y - draw.startY, x - draw.startX);
            const hl = 12;
            ctx.beginPath();
            ctx.moveTo(x, y);
            ctx.lineTo(x - hl * Math.cos(ang - 0.4), y - hl * Math.sin(ang - 0.4));
            ctx.moveTo(x, y);
            ctx.lineTo(x - hl * Math.cos(ang + 0.4), y - hl * Math.sin(ang + 0.4));
            ctx.stroke();
          }
        } else if (draw.tool === "rect") {
          ctx.strokeRect(draw.startX, draw.startY, x - draw.startX, y - draw.startY);
        } else if (draw.tool === "ellipse") {
          ctx.ellipse((draw.startX + x) / 2, (draw.startY + y) / 2, Math.abs(x - draw.startX) / 2, Math.abs(y - draw.startY) / 2, 0, 0, Math.PI * 2);
          ctx.stroke();
        }
      }
    };

    canvas.onpointerup = () => {
      if (!draw.drawing) return;
      draw.drawing = false;
      pushDrawHistory();
    };

    $("#btn-save-drawing").onclick = async () => {
      const dataUrl = canvas.toDataURL("image/png");
      const label = $("#drawing-label").value.trim() || "Schéma";
      if (draw.editingFilename) {
        await Store.updateDrawing(draw.editingFilename, dataUrl, label);
        await renderPreview();
      } else {
        const res = await Store.uploadDrawing(dataUrl, label);
        insertAtCursor(`\n${res.markdown}\n`);
      }
      $("#drawing-modal").classList.add("hidden");
      showToast("Schéma enregistré.");
    };

    $("#btn-save-drawing-svg").onclick = async () => {
      const pngUrl = canvas.toDataURL("image/png");
      const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="860" height="440"><image href="${pngUrl}" width="860" height="440"/></svg>`;
      const dataUrl = "data:image/svg+xml;base64," + btoa(unescape(encodeURIComponent(svg)));
      const label = $("#drawing-label").value.trim() || "Schéma";
      const res = await Store.uploadDrawing(dataUrl, label);
      insertAtCursor(`\n${res.markdown}\n`);
      $("#drawing-modal").classList.add("hidden");
      showToast("Schéma SVG inséré.");
    };
  }

  // === RÉVISIONS SM-2 & STATISTIQUES ===
  async function renderRevisionModal() {
    const body = $("#revision-body");
    body.innerHTML = "";
    $$("#revision-modal [data-revtab]").forEach((t) => t.classList.toggle("active", t.dataset.revtab === state.revTab));

    if (state.revTab === "stats") {
      const stats = await Store.getSubjectStats();
      if (!stats.length) {
        body.innerHTML = `<p style="color:var(--text-sec)">Aucune matière disponible.</p>`;
        return;
      }
      for (const s of stats) {
        const card = document.createElement("div");
        card.className = "revision-item-card";
        card.style.flexDirection = "column";
        card.style.alignItems = "stretch";
        card.innerHTML = `<div style="display:flex;justify-content:space-between"><b>${esc(s.subject)}</b><span>Préparation examen : <b style="color:var(--accent)">${s.readiness_pct}%</b></span></div><div class="progress-bar-track"><div class="progress-bar-fill" style="width:${s.readiness_pct}%"></div></div><div style="font-size:12px;color:var(--text-sec);display:flex;gap:14px;flex-wrap:wrap"><span>Cours : ${s.note_count}</span><span>Focus : ${s.focus_minutes} min</span><span>Cartes dues : ${s.due_cards}/${s.total_cards}</span><span>Réussite : ${s.mastery_pct}%</span></div>`;
        body.appendChild(card);
      }
      return;
    }

    if (state.activeDeck) {
      const deck = state.activeDeck;
      const items = deck.items || [];
      if (state.revIdx >= items.length) {
        body.innerHTML = `<div class="flashcard-stage"><h3>Session terminée !</h3><button class="btn btn-primary" id="btn-rev-back">Retour aux decks</button></div>`;
        $("#btn-rev-back").onclick = () => {
          state.activeDeck = null;
          renderRevisionModal();
        };
        return;
      }
      const item = items[state.revIdx];
      const stage = document.createElement("div");
      stage.className = "flashcard-stage";

      if (deck.deck_type === "flashcards") {
        stage.innerHTML = `<div style="font-size:12px;color:var(--text-sec)">Carte ${state.revIdx + 1} / ${items.length}</div><div style="font-size:18px;font-weight:700">${esc(item.front)}</div>${state.revFlipped ? `<hr style="width:100%;border:none;border-top:1px solid var(--border)"><div style="font-size:15px">${esc(item.back)}</div>` : `<button class="btn btn-outline" id="btn-flip-card">Retourner la carte</button>`}`;
        body.appendChild(stage);
        if (!state.revFlipped) {
          $("#btn-flip-card").onclick = () => {
            state.revFlipped = true;
            renderRevisionModal();
          };
        } else {
          const row = document.createElement("div");
          row.className = "srs-rating-row";
          [
            [0, "À revoir (1 j)", "btn-danger"],
            [3, "Difficile", "btn-outline"],
            [4, "Bien", "btn-outline"],
            [5, "Facile", "btn-primary"],
          ].forEach(([q, lbl, cls]) => {
            const b = document.createElement("button");
            b.className = `btn ${cls}`;
            b.textContent = lbl;
            b.onclick = async () => {
              await Store.reviewSrs(deck.id, state.revIdx, q);
              state.revIdx++;
              state.revFlipped = false;
              await refreshData();
              renderRevisionModal();
            };
            row.appendChild(b);
          });
          body.appendChild(row);
        }
      } else {
        stage.innerHTML = `<div style="font-size:12px;color:var(--text-sec)">Question ${state.revIdx + 1} / ${items.length}</div><div style="font-size:16px;font-weight:700">${esc(item.question)}</div><div id="qcm-choices" style="display:flex;flex-direction:column;gap:8px;text-align:left"></div>`;
        body.appendChild(stage);
        const cBox = $("#qcm-choices");
        (item.choices || []).forEach((ch, idx) => {
          const b = document.createElement("button");
          b.className = "btn btn-outline full-width";
          b.style.justifyContent = "flex-start";
          b.textContent = `${String.fromCharCode(65 + idx)}) ${ch}`;
          b.onclick = async () => {
            const ok = idx === (item.answer_index || 0);
            await Store.reviewSrs(deck.id, state.revIdx, ok ? 4 : 0);
            showToast(ok ? "Bonne réponse !" : `Réponse attendue : ${String.fromCharCode(65 + (item.answer_index || 0))}`);
            state.revIdx++;
            await refreshData();
            renderRevisionModal();
          };
          cBox.appendChild(b);
        });
      }
      return;
    }

    if (!state.decks.length) {
      body.innerHTML = `<p style="color:var(--text-sec)">Aucun deck pour l'instant. Générez des Flashcards ou un QCM via <b>Prompt Gemini</b> puis importez la réponse.</p>`;
      return;
    }

    for (const d of state.decks) {
      const due = state.srsSummary.due_by_deck[d.id] ?? d.items.length;
      const card = document.createElement("div");
      card.className = "revision-item-card";
      card.innerHTML = `<div><b>${esc(d.title)}</b><div style="font-size:12px;color:var(--text-sec)">${esc(d.subject)} · ${esc(d.deck_type)} · ${(d.items || []).length} cartes · <b style="color:var(--accent)">${due} due(s)</b></div></div><div style="display:flex;gap:6px;flex-wrap:wrap"><button class="btn btn-primary btn-sm rev-start">Réviser</button><button class="btn btn-outline btn-sm rev-csv">Anki CSV</button>${Store.mode === "api" ? `<button class="btn btn-outline btn-sm rev-apkg">Anki .apkg</button>` : ""}<button class="btn btn-danger btn-sm rev-del">✕</button></div>`;
      card.querySelector(".rev-start").onclick = () => {
        state.activeDeck = d;
        state.revIdx = 0;
        state.revFlipped = false;
        renderRevisionModal();
      };
      card.querySelector(".rev-csv").onclick = () => {
        if (Store.mode === "api") {
          window.open(`./api/revisions/${encodeURIComponent(d.id)}/export?fmt=csv`, "_blank");
        } else {
          const rows = (d.items || []).map((it) => `${it.front || it.question || ""}\t${it.back || ""}\t${d.subject}`);
          downloadBlob(new Blob([rows.join("\n")], { type: "text/csv;charset=utf-8" }), `${d.title}_anki.csv`);
        }
      };
      const apkgBtn = card.querySelector(".rev-apkg");
      if (apkgBtn) {
        apkgBtn.onclick = () => window.open(`./api/revisions/${encodeURIComponent(d.id)}/export?fmt=apkg`, "_blank");
      }
      card.querySelector(".rev-del").onclick = async () => {
        await Store.deleteDeck(d.id);
        await refreshData();
        renderRevisionModal();
      };
      body.appendChild(card);
    }
  }

  // === PROMPT GEMINI DRAWER ===
  function syncPicker() {
    const filter = ($("#picker-filter").value || "").trim().toLowerCase();
    const list = $("#course-picker-list");
    list.innerHTML = "";
    for (const n of state.notes) {
      if (filter && !n.title.toLowerCase().includes(filter) && !n.subject.toLowerCase().includes(filter)) continue;
      const row = document.createElement("label");
      row.className = "picker-item";
      const cb = document.createElement("input");
      cb.type = "checkbox";
      cb.checked = state.selectedPickerIds.has(n.id);
      cb.onchange = () => {
        if (cb.checked) state.selectedPickerIds.add(n.id);
        else state.selectedPickerIds.delete(n.id);
        updatePickerMeta();
      };
      row.appendChild(cb);
      row.appendChild(document.createTextNode(`${n.subject} — ${n.title}`));
      list.appendChild(row);
    }
    updatePickerMeta();
  }

  async function updatePickerMeta() {
    $("#picker-count").textContent = `${state.selectedPickerIds.size} sélectionné(s)`;
    $("#excerpt-banner").classList.toggle("hidden", !state.selectedExcerpt);
    $("#excerpt-label").textContent = `Extrait surligné (${state.selectedExcerpt.length} car.)`;

    // Compter les schémas dans les cours sélectionnés
    let schemaCount = 0;
    for (const id of state.selectedPickerIds) {
      try {
        const n = await Store.getNote(id);
        const matches = (n.content || "").match(/!\[[^\]]*\]\(\/api\/assets\/[^)]+\)/g);
        if (matches) schemaCount += matches.length;
      } catch (_) {}
    }
    $("#prompt-schemas-banner").classList.toggle("hidden", schemaCount === 0);
    $("#prompt-schemas-label").textContent = `${schemaCount} schéma(s) détecté(s) : exportez le PDF avec schémas pour Gemini`;
  }

  // === INITIALISATION & ÉVÉNEMENTS ===
  async function init() {
    const mode = await Store.init();
    $("#mode-badge").textContent = mode === "api" ? "Local · BDD" : "En ligne · Web";
    $("#local-git-card").classList.toggle("hidden", mode !== "api");

    state.templates = await Store.getTemplates();
    state.settings = await Store.getSettings();
    state.openTabIds = state.settings.open_tab_ids || [];
    state.pinnedNoteIds = state.settings.pinned_note_ids || [];
    state.pomodoroSecs = Math.max(1, Math.min(120, Number(state.settings.pomodoro_work_mins || 25))) * 60;
    updatePomodoroDisplay();
    applySettingsToDom(state.settings);
    await refreshData();

    const ghCfg = JSON.parse(localStorage.getItem("cahier-gh-sync") || "{}");
    if (ghCfg.owner) $("#gh-owner").value = ghCfg.owner;
    if (ghCfg.repo) $("#gh-repo").value = ghCfg.repo;
    if (ghCfg.branch) $("#gh-branch").value = ghCfg.branch;

    // Ouvrir la dernière note ou l'accueil
    const lastId = state.settings.last_note_id;
    if (lastId && state.notes.some((n) => n.id === lastId)) {
      await openNote(lastId);
    } else {
      showHome();
    }

    // Navigation & Sidebar
    $("#btn-home").onclick = showHome;
    $("#btn-toggle-sidebar").onclick = () => {
      state.settings.sidebar_collapsed = true;
      applySettingsToDom(state.settings);
      persistSettings();
    };
    $("#btn-show-sidebar").onclick = () => {
      state.settings.sidebar_collapsed = false;
      applySettingsToDom(state.settings);
      persistSettings();
    };
    $("#btn-focus-mode").onclick = () => {
      state.settings.focus_mode = !state.settings.focus_mode;
      applySettingsToDom(state.settings);
      persistSettings();
    };
    $("#btn-pomodoro").onclick = togglePomodoro;

    $$("#theme-segment .theme-seg-btn").forEach((b) => {
      b.onclick = () => {
        state.settings.theme = b.dataset.theme;
        applySettingsToDom(state.settings);
        persistSettings();
      };
    });

    $$("#view-switcher .seg-btn").forEach((b) => {
      b.onclick = () => {
        state.settings.view_mode = b.dataset.view;
        applySettingsToDom(state.settings);
        persistSettings();
        if (b.dataset.view !== "edit") renderPreview();
      };
    });

    $$("#kind-filter-row .kind-pill").forEach((b) => {
      b.onclick = () => {
        state.filterKind = b.dataset.kind;
        $$("#kind-filter-row .kind-pill").forEach((x) => x.classList.toggle("active", x === b));
        renderSidebar();
      };
    });
    $("#btn-clear-tag-filter").onclick = () => toggleTagFilter(state.filterTag);

    // Recherche FTS5
    $("#search-input").oninput = (e) => {
      const q = e.target.value.trim();
      clearTimeout(searchTimer);
      if (!q) {
        $("#search-results").classList.add("hidden");
        return;
      }
      searchTimer = setTimeout(async () => {
        const hits = await Store.searchNotes(q);
        const box = $("#search-results");
        box.innerHTML = "";
        if (!hits.length) {
          box.innerHTML = `<div class="search-hit"><div class="search-hit-meta">Aucun résultat</div></div>`;
        } else {
          for (const h of hits) {
            const div = document.createElement("div");
            div.className = "search-hit";
            div.innerHTML = `<div class="search-hit-title">${esc(h.title)}</div><div class="search-hit-meta">${esc(h.subject)} · ${esc(h.snippet || "").replace(/<\/?mark>/g, "")}</div>`;
            div.onclick = () => {
              box.classList.add("hidden");
              $("#search-input").value = "";
              openNote(h.id);
            };
            box.appendChild(div);
          }
        }
        box.classList.remove("hidden");
      }, 90);
    };

    // Éditeur & autosave
    $("#note-content").oninput = schedulePreviewAndSave;
    $("#note-title").oninput = schedulePreviewAndSave;
    $("#note-tags").oninput = schedulePreviewAndSave;
    $("#note-subject").onchange = saveCurrentNote;
    $("#note-kind").onchange = saveCurrentNote;

    // Collage & drag/drop d'images
    const handleImageFile = async (file) => {
      if (!file || !file.type.startsWith("image/")) return;
      const res = await Store.uploadGenericAsset(file.name || "image.png", file, "img");
      insertAtCursor(`\n![${file.name || "Image"}](${res.url})\n`);
      showToast("Image insérée.");
    };
    $("#note-content").addEventListener("paste", async (e) => {
      const items = [...(e.clipboardData?.items || [])];
      const imgItem = items.find((it) => it.type.startsWith("image/"));
      if (imgItem) {
        e.preventDefault();
        await handleImageFile(imgItem.getAsFile());
      }
    });
    $("#note-content").addEventListener("dragover", (e) => e.preventDefault());
    $("#note-content").addEventListener("drop", async (e) => {
      const file = e.dataTransfer?.files?.[0];
      if (file && file.type.startsWith("image/")) {
        e.preventDefault();
        await handleImageFile(file);
      }
    });

    $("#btn-insert-image").onclick = () => $("#file-image-input").click();
    $("#file-image-input").onchange = async (e) => {
      if (e.target.files[0]) await handleImageFile(e.target.files[0]);
      e.target.value = "";
    };

    // Mémo vocal navigateur
    $("#btn-record-audio").onclick = async () => {
      const btn = $("#btn-record-audio");
      if (state.mediaRecorder && state.mediaRecorder.state === "recording") {
        state.mediaRecorder.stop();
        btn.classList.remove("recording");
        btn.textContent = "Mémo";
        return;
      }
      try {
        const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
        state.audioChunks = [];
        state.audioStartTime = Date.now();
        const mr = new MediaRecorder(stream);
        mr.ondataavailable = (ev) => { if (ev.data.size) state.audioChunks.push(ev.data); };
        mr.onstop = async () => {
          stream.getTracks().forEach((t) => t.stop());
          const blob = new Blob(state.audioChunks, { type: "audio/webm" });
          const secs = Math.max(1, Math.round((Date.now() - state.audioStartTime) / 1000));
          const res = await Store.uploadGenericAsset("memo.webm", blob, "memo");
          insertAtCursor(`\n[Mémo vocal (${secs}s)](${res.url})\n`);
          showToast(`Mémo vocal enregistré (${secs}s).`);
        };
        mr.start();
        state.mediaRecorder = mr;
        btn.classList.add("recording");
        btn.textContent = "⏹ Stop";
      } catch (_) {
        showToast("Microphone inaccessible ou permission refusée.");
      }
    };

    // Barre formatage
    $$(".format-bar [data-md]").forEach((b) => {
      b.onclick = () => {
        const m = b.dataset.md;
        if (m === "h2") insertAtCursor("\n## Titre de section\n");
        else if (m === "h3") insertAtCursor("\n### Sous-titre\n");
        else if (m === "bold") wrapSelection("**", "**", "texte");
        else if (m === "code") insertAtCursor("\n```python\n# code\n```\n");
        else if (m === "math-block") insertAtCursor("\n$$\n\\sum_{i=1}^{n} i = \\frac{n(n+1)}{2}\n$$\n");
        else if (m === "table") insertAtCursor("\n| Colonne 1 | Colonne 2 | Colonne 3 |\n| --- | --- | --- |\n| Valeur 1 | Valeur 2 | Valeur 3 |\n| Valeur 4 | Valeur 5 | Valeur 6 |\n");
        else if (m === "checkbox") insertAtCursor("\n- [ ] Tâche à faire\n");
        else if (m === "callout") insertAtCursor("\n> [!NOTE] À retenir\n> Point essentiel du cours.\n");
      };
    });

    // Symboles
    let symCat = state.settings.symbol_cat || "logique";
    let symMode = state.settings.symbol_mode || "unicode";
    const renderSymbols = () => {
      const q = ($("#symbols-search").value || "").trim().toLowerCase();
      const grid = $("#symbols-grid");
      grid.innerHTML = "";
      const list = q
        ? Object.values(SYMBOLS).flat().filter(([s, l, n]) => `${s} ${l} ${n}`.toLowerCase().includes(q))
        : SYMBOLS[symCat] || [];
      for (const [sym, latex, name] of list) {
        const btn = document.createElement("button");
        btn.className = "sym-btn";
        btn.textContent = sym;
        btn.title = `${name} (${latex})`;
        btn.onclick = () => insertAtCursor(symMode === "latex" ? latex : sym);
        grid.appendChild(btn);
      }
    };
    $("#btn-open-symbols").onclick = () => {
      $("#symbols-panel").classList.toggle("hidden");
      renderSymbols();
    };
    $("#btn-close-symbols").onclick = () => $("#symbols-panel").classList.add("hidden");
    $$("#symbols-tabs .sym-tab").forEach((b) => {
      b.onclick = () => {
        symCat = b.dataset.cat;
        $$("#symbols-tabs .sym-tab").forEach((x) => x.classList.toggle("active", x === b));
        renderSymbols();
      };
    });
    $$(".sym-mode-btn").forEach((b) => {
      b.onclick = () => {
        symMode = b.dataset.mode;
        state.settings.symbol_mode = symMode;
        $$(".sym-mode-btn").forEach((x) => x.classList.toggle("active", x === b));
        persistSettings();
      };
    });
    $("#symbols-search").oninput = renderSymbols;

    // Grammaire
    $("#btn-check-grammar").onclick = async () => {
      const panel = $("#grammar-panel");
      panel.classList.remove("hidden");
      $("#grammar-summary").textContent = "Analyse en cours…";
      const res = await Store.checkGrammar($("#note-content").value, $("#grammar-lang").value);
      state.grammarMatches = res.matches || [];
      const list = $("#grammar-list");
      list.innerHTML = "";
      if (!state.grammarMatches.length) {
        $("#grammar-summary").textContent = res.error || "Aucune faute détectée !";
        $("#btn-grammar-apply-all").classList.add("hidden");
        return;
      }
      $("#grammar-summary").textContent = `${state.grammarMatches.length} suggestion(s)`;
      $("#btn-grammar-apply-all").classList.remove("hidden");
      for (const m of state.grammarMatches) {
        const rep = (m.replacements || [])[0] || "";
        const row = document.createElement("div");
        row.className = "grammar-item";
        row.innerHTML = `<div><b>${esc(m.original)}</b> → <span style="color:var(--accent)">${esc(rep || "?")}</span><div style="font-size:11.5px;color:var(--text-sec)">${esc(m.message)}</div></div>${rep ? `<button class="btn-subtle btn-sm g-fix">Corriger</button>` : ""}`;
        const fix = row.querySelector(".g-fix");
        if (fix) {
          fix.onclick = () => {
            const ta = $("#note-content");
            ta.value = ta.value.slice(0, m.offset) + rep + ta.value.slice(m.offset + m.length);
            schedulePreviewAndSave();
            $("#btn-check-grammar").click();
          };
        }
        list.appendChild(row);
      }
    };
    $("#btn-grammar-apply-all").onclick = () => {
      const ta = $("#note-content");
      let txt = ta.value;
      const sorted = [...state.grammarMatches].sort((a, b) => b.offset - a.offset);
      for (const m of sorted) {
        const rep = (m.replacements || [])[0];
        if (rep) txt = txt.slice(0, m.offset) + rep + txt.slice(m.offset + m.length);
      }
      ta.value = txt;
      schedulePreviewAndSave();
      $("#grammar-panel").classList.add("hidden");
      showToast("Corrections appliquées.");
    };
    $("#btn-close-grammar").onclick = () => $("#grammar-panel").classList.add("hidden");

    // Find & Replace
    const refreshFind = () => {
      const q = $("#find-query").value;
      const txt = $("#note-content").value;
      state.findMatches = [];
      state.findCurrent = 0;
      if (q) {
        const re = new RegExp(q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "gi");
        let m;
        while ((m = re.exec(txt)) !== null) {
          state.findMatches.push([m.index, m.index + m[0].length]);
        }
      }
      $("#find-status").textContent = state.findMatches.length ? `1 / ${state.findMatches.length}` : "0 / 0";
    };
    $("#btn-toggle-find").onclick = () => {
      $("#find-bar").classList.toggle("hidden");
      if (!$("#find-bar").classList.contains("hidden")) $("#find-query").focus();
    };
    $("#btn-close-find").onclick = () => $("#find-bar").classList.add("hidden");
    $("#find-query").oninput = refreshFind;
    $("#btn-find-next").onclick = () => {
      if (!state.findMatches.length) return;
      state.findCurrent = (state.findCurrent + 1) % state.findMatches.length;
      const [s, e] = state.findMatches[state.findCurrent];
      $("#note-content").focus();
      $("#note-content").setSelectionRange(s, e);
      $("#find-status").textContent = `${state.findCurrent + 1} / ${state.findMatches.length}`;
    };
    $("#btn-find-prev").onclick = () => {
      if (!state.findMatches.length) return;
      state.findCurrent = (state.findCurrent - 1 + state.findMatches.length) % state.findMatches.length;
      const [s, e] = state.findMatches[state.findCurrent];
      $("#note-content").focus();
      $("#note-content").setSelectionRange(s, e);
      $("#find-status").textContent = `${state.findCurrent + 1} / ${state.findMatches.length}`;
    };
    $("#btn-replace-one").onclick = () => {
      if (!state.findMatches.length) return;
      const [s, e] = state.findMatches[state.findCurrent];
      const ta = $("#note-content");
      ta.value = ta.value.slice(0, s) + $("#replace-query").value + ta.value.slice(e);
      schedulePreviewAndSave();
      refreshFind();
    };
    $("#btn-replace-all").onclick = () => {
      const q = $("#find-query").value;
      if (!q) return;
      const re = new RegExp(q.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "gi");
      const ta = $("#note-content");
      ta.value = ta.value.replace(re, $("#replace-query").value);
      schedulePreviewAndSave();
      refreshFind();
      showToast("Occurrences remplacées.");
    };

    // Actions création, matière, favori, corbeille
    $("#btn-new-note").onclick = () => openCreateModal();
    $("#btn-tab-new").onclick = () => openCreateModal();
    $("#btn-empty-new-note").onclick = () => openCreateModal();
    $("#btn-cancel-create").onclick = () => $("#create-modal").classList.add("hidden");
    $("#btn-close-create").onclick = () => $("#create-modal").classList.add("hidden");
    $("#create-backdrop").onclick = () => $("#create-modal").classList.add("hidden");
    $("#btn-confirm-create").onclick = async () => {
      const title = $("#create-title").value.trim() || "Sans titre";
      const subject = $("#create-subject").value || "Général";
      const tpl = state.templates[Number($("#create-template").value) || 0] || state.templates[0];
      const created = await Store.createNote({
        title,
        subject,
        content: tpl ? tpl.content : "",
        tags: [],
        kind: tpl ? tpl.default_kind : "cours",
      });
      $("#create-modal").classList.add("hidden");
      await refreshData();
      await openNote(created.id);
    };

    $("#btn-new-subject").onclick = async () => {
      const name = prompt("Nom de la nouvelle matière :");
      if (name && name.trim()) {
        await Store.createSubject(name.trim());
        await refreshData();
      }
    };
    $("#btn-reindex").onclick = async () => {
      const r = await Store.reindex();
      await refreshData();
      showToast(`${r.indexed} page(s) synchronisée(s).`);
    };
    $("#btn-pin-note").onclick = async () => {
      if (!state.currentNote) return;
      const id = state.currentNote.id;
      if (state.pinnedNoteIds.includes(id)) state.pinnedNoteIds = state.pinnedNoteIds.filter((x) => x !== id);
      else state.pinnedNoteIds.push(id);
      $("#btn-pin-note").textContent = state.pinnedNoteIds.includes(id) ? "★" : "☆";
      await persistSettings();
      renderHome();
    };
    $("#btn-delete-note").onclick = async () => {
      if (!state.currentNote) return;
      await Store.trashNote(state.currentNote.id);
      state.openTabIds = state.openTabIds.filter((x) => x !== state.currentNote.id);
      showHome();
      await refreshData();
      showToast("Cours déplacé à la corbeille.");
    };

    // Import PDF / DOCX / MD
    $("#btn-import-doc").onclick = () => $("#file-doc-input").click();
    $("#btn-empty-import").onclick = () => $("#file-doc-input").click();
    $("#file-doc-input").onchange = async (e) => {
      const file = e.target.files[0];
      e.target.value = "";
      if (!file) return;
      try {
        const sub = state.currentNote ? state.currentNote.subject : (state.subjects[0]?.name || "Général");
        const created = await Store.importLocalDocument(file, sub);
        await refreshData();
        await openNote(created.id);
        showToast("Document importé.");
      } catch (err) {
        showToast(err.message);
      }
    };

    // Menu ••• & Exports
    $("#btn-export-menu").onclick = (e) => {
      e.stopPropagation();
      $("#export-menu").classList.toggle("hidden");
    };
    document.addEventListener("click", () => $("#export-menu").classList.add("hidden"));
    $("#btn-menu-outline").onclick = () => {
      state.settings.show_outline = !state.settings.show_outline;
      applySettingsToDom(state.settings);
      persistSettings();
    };
    // Paramètres (Gemini, Apparence, Pomodoro & Éditeur)
    const detectGeminiPresetId = (text) => {
      const t = (text || "").trim();
      const presets = Store.GEMINI_PROMPT_PRESETS || {};
      if (!t || t === (presets.examen || "").trim()) return "examen";
      for (const [id, val] of Object.entries(presets)) {
        if (t === (val || "").trim()) return id;
      }
      return "custom";
    };
    const resolveEffectiveBasePrompt = (s) => {
      const custom = (s.gemini_base_prompt || "").trim();
      if (custom) return custom;
      const presets = Store.GEMINI_PROMPT_PRESETS || {};
      return presets[s.gemini_prompt_preset || "examen"] || Store.DEFAULT_GEMINI_BASE_PROMPT || "";
    };
    const syncPresetButtonsUi = (presetId) => {
      $$(".gemini-preset-btn").forEach((b) => b.classList.toggle("active", b.dataset.preset === presetId));
      if ($("#ai-preset")) $("#ai-preset").value = presetId;
    };
    const openPrefsModal = () => {
      const s = state.settings;
      const effPrompt = resolveEffectiveBasePrompt(s);
      const presetId = (s.gemini_base_prompt || "").trim()
        ? detectGeminiPresetId(s.gemini_base_prompt)
        : s.gemini_prompt_preset || "examen";
      $("#pref-gemini-base-prompt").value = effPrompt;
      syncPresetButtonsUi(presetId);
      $("#pref-ai-level").value = s.ai_level || "BUT / Licence";
      $("#pref-ai-detail").value = s.ai_detail || "standard";
      $("#pref-flashcards-count").value = s.default_flashcards_count || 8;
      $("#pref-qcm-count").value = s.default_qcm_count || 6;
      $("#pref-ai-strict").checked = !!s.ai_strict_only;
      $("#pref-theme").value = ["light", "dark", "color"].includes(s.theme) ? s.theme : "light";
      $("#pref-font-size").value = s.editor_font_size || 14;
      $("#pref-font-val").textContent = s.editor_font_size || 14;
      $("#pref-reading-width").value = s.reading_width || 820;
      $("#pref-width-val").textContent = s.reading_width || 820;
      $("#pref-dyslexia").checked = !!s.dyslexia_mode;
      $("#pref-high-contrast").checked = !!s.high_contrast;
      $("#pref-symbol-mode").value = s.symbol_mode === "latex" ? "latex" : "unicode";
      $("#pref-grammar-lang").value = s.grammar_lang === "en" ? "en" : "fr";
      $("#pref-pomo-work").value = s.pomodoro_work_mins || 25;
      $("#pref-pomo-break").value = s.pomodoro_break_mins || 5;
      $("#prefs-modal").classList.remove("hidden");
    };
    const savePrefsFromModal = async (closeModal = true) => {
      const rawPrompt = ($("#pref-gemini-base-prompt").value || "").trim();
      const detected = detectGeminiPresetId(rawPrompt);
      state.settings.gemini_prompt_preset = detected;
      state.settings.gemini_base_prompt = detected === "custom" ? rawPrompt : "";
      state.settings.ai_level = $("#pref-ai-level").value.trim() || "BUT / Licence";
      state.settings.ai_detail = $("#pref-ai-detail").value || "standard";
      state.settings.default_flashcards_count = Math.max(1, Math.min(50, Number($("#pref-flashcards-count").value) || 8));
      state.settings.default_qcm_count = Math.max(1, Math.min(50, Number($("#pref-qcm-count").value) || 6));
      state.settings.ai_strict_only = $("#pref-ai-strict").checked;
      state.settings.theme = $("#pref-theme").value || "light";
      state.settings.editor_font_size = Number($("#pref-font-size").value) || 14;
      state.settings.reading_width = Number($("#pref-reading-width").value) || 820;
      state.settings.dyslexia_mode = $("#pref-dyslexia").checked;
      state.settings.high_contrast = $("#pref-high-contrast").checked;
      state.settings.symbol_mode = $("#pref-symbol-mode").value === "latex" ? "latex" : "unicode";
      symMode = state.settings.symbol_mode;
      state.settings.grammar_lang = $("#pref-grammar-lang").value === "en" ? "en" : "fr";

      const prevWork = Number(state.settings.pomodoro_work_mins || 25);
      const prevBreak = Number(state.settings.pomodoro_break_mins || 5);
      const newWork = Math.max(1, Math.min(120, Number($("#pref-pomo-work").value) || 25));
      const newBreak = Math.max(1, Math.min(60, Number($("#pref-pomo-break").value) || 5));
      state.settings.pomodoro_work_mins = newWork;
      state.settings.pomodoro_break_mins = newBreak;
      if (!state.pomodoroRunning) {
        if (!state.pomodoroIsBreak && newWork !== prevWork) {
          state.pomodoroSecs = newWork * 60;
          updatePomodoroDisplay();
        } else if (state.pomodoroIsBreak && newBreak !== prevBreak) {
          state.pomodoroSecs = newBreak * 60;
          updatePomodoroDisplay();
        }
      }
      applySettingsToDom(state.settings);
      await persistSettings();
      if (closeModal) {
        $("#prefs-modal").classList.add("hidden");
        showToast("Paramètres enregistrés.");
      }
    };
    $("#btn-menu-prefs").onclick = openPrefsModal;
    if ($("#btn-open-prefs")) $("#btn-open-prefs").onclick = openPrefsModal;
    if ($("#btn-open-prefs-top")) $("#btn-open-prefs-top").onclick = openPrefsModal;

    $$("#export-menu [data-export]").forEach((b) => {
      b.onclick = async () => {
        if (!state.currentNote) return showToast("Ouvrez un cours pour exporter.");
        const fmt = b.dataset.export;
        if (fmt === "print") return window.print();
        if (fmt === "poly-pdf" || fmt === "poly-docx") {
          if (Store.mode !== "api") return window.print();
          const f = fmt === "poly-pdf" ? "pdf" : "docx";
          return window.open(`./api/export-subject/${encodeURIComponent(state.currentNote.subject)}?fmt=${f}`, "_blank");
        }
        if (Store.mode === "api") {
          const nid = state.currentNote.id.split("/").map(encodeURIComponent).join("/");
          return window.open(`./api/export/${nid}?fmt=${fmt}`, "_blank");
        }
        if (fmt === "md") downloadBlob(new Blob([`# ${state.currentNote.title}\n\n${$("#note-content").value}`], { type: "text/markdown" }), `${state.currentNote.title}.md`);
        else if (fmt === "txt") downloadBlob(new Blob([$("#note-content").value], { type: "text/plain" }), `${state.currentNote.title}.txt`);
        else if (fmt === "html") downloadBlob(new Blob([`<!DOCTYPE html><html><meta charset="utf-8"><title>${esc(state.currentNote.title)}</title><body>${$("#preview-inner").innerHTML}</body></html>`], { type: "text/html" }), `${state.currentNote.title}.html`);
        else window.print();
      };
    });

    $("#btn-close-prefs").onclick = () => savePrefsFromModal(true);
    $("#prefs-backdrop").onclick = () => savePrefsFromModal(true);
    $("#btn-save-prefs").onclick = () => savePrefsFromModal(true);
    $("#btn-reset-gemini-prompt").onclick = async () => {
      $("#pref-gemini-base-prompt").value = Store.DEFAULT_GEMINI_BASE_PROMPT || "";
      state.settings.gemini_prompt_preset = "examen";
      state.settings.gemini_base_prompt = "";
      syncPresetButtonsUi("examen");
      await persistSettings();
      showToast("Prompt Gemini réinitialisé (Examen & Points clés).");
    };
    $$(".gemini-preset-btn").forEach((btn) => {
      btn.onclick = async () => {
        const id = btn.dataset.preset;
        const text = (Store.GEMINI_PROMPT_PRESETS && Store.GEMINI_PROMPT_PRESETS[id]) || Store.DEFAULT_GEMINI_BASE_PROMPT || "";
        $("#pref-gemini-base-prompt").value = text;
        state.settings.gemini_prompt_preset = id;
        state.settings.gemini_base_prompt = "";
        syncPresetButtonsUi(id);
        await persistSettings();
        showToast(`Profil Gemini activé : ${btn.textContent}.`);
      };
    });
    if ($("#ai-preset")) {
      $("#ai-preset").onchange = async (e) => {
        const id = e.target.value;
        if (id !== "custom") {
          state.settings.gemini_prompt_preset = id;
          state.settings.gemini_base_prompt = "";
          syncPresetButtonsUi(id);
          await persistSettings();
        }
      };
    }
    $("#pref-theme").onchange = (e) => {
      state.settings.theme = e.target.value;
      applySettingsToDom(state.settings);
      persistSettings();
    };
    $("#pref-font-size").oninput = (e) => {
      state.settings.editor_font_size = Number(e.target.value);
      applySettingsToDom(state.settings);
      persistSettings();
    };
    $("#pref-reading-width").oninput = (e) => {
      state.settings.reading_width = Number(e.target.value);
      applySettingsToDom(state.settings);
      persistSettings();
    };
    $("#pref-dyslexia").onchange = (e) => {
      state.settings.dyslexia_mode = e.target.checked;
      applySettingsToDom(state.settings);
      persistSettings();
    };
    $("#pref-high-contrast").onchange = (e) => {
      state.settings.high_contrast = e.target.checked;
      applySettingsToDom(state.settings);
      persistSettings();
    };

    // Corbeille
    const openTrashModal = async () => {
      await refreshData();
      const box = $("#trash-list");
      box.innerHTML = "";
      if (!state.trash.length) box.innerHTML = `<p style="color:var(--text-sec)">La corbeille est vide.</p>`;
      for (const tr of state.trash) {
        const row = document.createElement("div");
        row.className = "revision-item-card";
        row.innerHTML = `<div><b>${esc(tr.title)}</b><div style="font-size:12px;color:var(--text-sec)">${esc(tr.item_type)} · ${esc(tr.subject)} · ${esc((tr.deleted_at || "").slice(0, 10))}</div></div><div style="display:flex;gap:6px"><button class="btn btn-primary btn-sm tr-res">Restaurer</button><button class="btn btn-danger btn-sm tr-pur">Supprimer</button></div>`;
        row.querySelector(".tr-res").onclick = async () => {
          await Store.restoreTrash(tr.id);
          await refreshData();
          openTrashModal();
          showToast("Restauré !");
        };
        row.querySelector(".tr-pur").onclick = async () => {
          await Store.purgeTrash(tr.id);
          await refreshData();
          openTrashModal();
        };
        box.appendChild(row);
      }
      $("#trash-modal").classList.remove("hidden");
    };
    $("#btn-open-trash").onclick = openTrashModal;
    $("#btn-close-trash").onclick = () => $("#trash-modal").classList.add("hidden");
    $("#trash-backdrop").onclick = () => $("#trash-modal").classList.add("hidden");
    $("#btn-empty-trash").onclick = async () => {
      await Store.emptyTrash();
      await refreshData();
      openTrashModal();
    };

    // Sauvegarde & Synchro
    $("#btn-open-backup").onclick = () => $("#backup-modal").classList.remove("hidden");
    $("#btn-close-backup").onclick = () => $("#backup-modal").classList.add("hidden");
    $("#backup-backdrop").onclick = () => $("#backup-modal").classList.add("hidden");
    $("#btn-export-zip").onclick = async () => {
      const blob = await Store.exportBackupZipBlob();
      downloadBlob(blob, "cahier-backup.zip");
      showToast("Archive .zip exportée.");
    };
    $("#btn-import-zip").onclick = () => $("#file-zip-input").click();
    $("#file-zip-input").onchange = async (e) => {
      const f = e.target.files[0];
      e.target.value = "";
      if (!f) return;
      const r = await Store.importBackupZipFile(f);
      await refreshData();
      showToast(`${r.imported} fichier(s) importé(s) !`);
    };
    $("#btn-git-snapshot").onclick = async () => {
      try {
        const res = await Store.gitSnapshot();
        showToast(res.message);
      } catch (err) {
        showToast(err.message);
      }
    };
    const runGhSync = async (direction) => {
      const owner = $("#gh-owner").value.trim();
      const repo = $("#gh-repo").value.trim();
      const branch = $("#gh-branch").value.trim() || "main";
      const token = $("#gh-token").value.trim();
      if (!owner || !repo || !token) return showToast("Renseignez pseudo, dépôt et token GitHub.");
      localStorage.setItem("cahier-gh-sync", JSON.stringify({ owner, repo, branch }));
      try {
        const r = await Store.syncWithGitHub({ owner, repo, branch, token, direction });
        await refreshData();
        showToast(r.message);
      } catch (err) {
        showToast(err.message);
      }
    };
    $("#btn-gh-pull").onclick = () => runGhSync("pull");
    $("#btn-gh-push").onclick = () => runGhSync("push");

    // Dessin
    initDrawingEvents();
    $("#btn-open-drawing").onclick = () => openDrawingModal();
    $("#btn-close-drawing").onclick = () => $("#drawing-modal").classList.add("hidden");
    $("#drawing-backdrop").onclick = () => $("#drawing-modal").classList.add("hidden");

    // Révisions SM-2
    $("#btn-open-revisions").onclick = () => {
      state.activeDeck = null;
      $("#revision-modal").classList.remove("hidden");
      renderRevisionModal();
    };
    $("#btn-close-revisions").onclick = () => $("#revision-modal").classList.add("hidden");
    $("#revision-backdrop").onclick = () => $("#revision-modal").classList.add("hidden");
    $$("#revision-modal [data-revtab]").forEach((b) => {
      b.onclick = () => {
        state.revTab = b.dataset.revtab;
        state.activeDeck = null;
        renderRevisionModal();
      };
    });

    // Prompt Gemini drawer
    const openDrawer = async (tab = "courses") => {
      $("#prompt-drawer").classList.remove("hidden");
      if (state.currentNote && state.selectedPickerIds.size === 0) state.selectedPickerIds.add(state.currentNote.id);
      syncPicker();
      $$(".drawer-tab").forEach((t) => t.classList.toggle("active", t.dataset.tab === tab));
      ["courses", "convert", "import"].forEach((k) => $(`#drawer-tab-${k}`).classList.toggle("hidden", k !== tab));
      if (tab === "convert") {
        const keepExact = $('input[name="convert-fidelity"]:checked').value === "exact";
        const resp = await Store.getConvertPrompt(state.settings.ai_level || "BUT / Licence", keepExact, $("#convert-extra").value);
        $("#convert-prompt-output").value = resp.prompt;
      }
    };
    $("#btn-topbar-prompt").onclick = () => openDrawer("courses");
    $("#btn-open-convert").onclick = () => openDrawer("convert");
    $("#btn-empty-convert").onclick = () => openDrawer("convert");
    $("#btn-explain-selection").onclick = () => {
      const ta = $("#note-content");
      state.selectedExcerpt = ta.value.slice(ta.selectionStart, ta.selectionEnd).trim();
      state.selectedExcerptSource = state.currentNote ? state.currentNote.title : "";
      openDrawer("courses");
    };
    $("#btn-close-drawer").onclick = () => $("#prompt-drawer").classList.add("hidden");
    $("#drawer-backdrop").onclick = () => $("#prompt-drawer").classList.add("hidden");
    $$(".drawer-tab").forEach((b) => (b.onclick = () => openDrawer(b.dataset.tab)));
    $("#picker-filter").oninput = syncPicker;
    $("#btn-picker-current").onclick = () => {
      state.selectedPickerIds.clear();
      if (state.currentNote) state.selectedPickerIds.add(state.currentNote.id);
      syncPicker();
    };
    $("#btn-picker-clear").onclick = () => {
      state.selectedPickerIds.clear();
      syncPicker();
    };
    $("#btn-clear-excerpt").onclick = () => {
      state.selectedExcerpt = "";
      updatePickerMeta();
    };
    $("#btn-generate-prompt").onclick = async () => {
      const actions = $$('input[name="ai-action"]:checked').map((c) => c.value);
      const resp = await Store.generatePrompt({
        note_ids: [...state.selectedPickerIds],
        selected_text: state.selectedExcerpt,
        selected_source_title: state.selectedExcerptSource,
        actions,
        custom_question: $("#ai-question").value,
        detail_level: $("#ai-detail").value,
        study_level: $("#ai-level").value,
        strict_course_only: $("#ai-strict-only").checked,
        flashcards_count: state.settings.default_flashcards_count || 8,
        qcm_count: state.settings.default_qcm_count || 6,
        base_prompt: resolveEffectiveBasePrompt(state.settings),
      });
      $("#generated-prompt").value = resp.prompt;
      $("#prompt-stats").textContent = `${resp.char_count} car. · ~${resp.estimated_tokens} tok.`;
    };
    $("#btn-copy-prompt").onclick = () => {
      navigator.clipboard.writeText($("#generated-prompt").value);
      showToast("Prompt copié !");
    };
    $("#btn-copy-convert-prompt").onclick = () => {
      navigator.clipboard.writeText($("#convert-prompt-output").value);
      showToast("Prompt de conversion copié !");
    };
    $("#btn-export-prompt-schemas-pdf").onclick = async () => {
      if (Store.mode !== "api") return showToast("Export PDF multi-cours disponible avec le serveur local ./run.sh.");
      const r = await fetch("./api/prompts/schemas-pdf", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ note_ids: [...state.selectedPickerIds], title: "Cours pour Gemini" }),
      });
      if (r.ok) downloadBlob(await r.blob(), "gemini-cours-avec-schemas.pdf");
    };
    $("#btn-save-converted-note").onclick = async () => {
      const created = await Store.createNote({
        title: $("#convert-note-title").value.trim() || "Cours importé",
        subject: $("#convert-note-subject").value || "Général",
        content: $("#convert-note-content").value,
        tags: ["gemini"],
        kind: "cours",
      });
      $("#prompt-drawer").classList.add("hidden");
      await refreshData();
      await openNote(created.id);
      showToast("Cours créé !");
    };
    const handleImport = async (mode) => {
      const raw = $("#import-raw").value.trim();
      if (!raw) return;
      try {
        const res = await Store.importGeminiResponse({
          raw_text: raw,
          title: $("#import-title").value,
          subject: $("#import-subject").value || "Général",
          source_note_ids: [...state.selectedPickerIds],
          mode,
          kind: "fiche",
        });
        $("#prompt-drawer").classList.add("hidden");
        await refreshData();
        if (res.imported_type === "note") await openNote(res.note.id);
        showToast("Importation réussie !");
      } catch (err) {
        showToast(err.message);
      }
    };
    $("#btn-import-revision").onclick = () => handleImport("auto_revision");
    $("#btn-import-note").onclick = () => handleImport("new_note");
    $("#btn-import-insert").onclick = () => {
      if (state.currentNote) {
        insertAtCursor("\n\n" + $("#import-raw").value + "\n");
        $("#prompt-drawer").classList.add("hidden");
      }
    };

    // Palette de commandes Ctrl+K
    const renderCmdList = (q = "") => {
      const box = $("#cmd-list");
      box.innerHTML = "";
      const ql = q.toLowerCase();
      const cmds = [
        { title: "Nouveau cours", shortcut: "Ctrl+N", run: () => openCreateModal() },
        { title: "Accueil", shortcut: "", run: () => showHome() },
        { title: "Atelier Prompt Gemini", shortcut: "", run: () => openDrawer("courses") },
        { title: "Révisions SM-2 & Stats", shortcut: "", run: () => $("#btn-open-revisions").click() },
        { title: "Paramètres (Gemini, Apparence, Pomodoro)", shortcut: "", run: openPrefsModal },
        { title: "Basculer Mode Focus", shortcut: "", run: () => $("#btn-focus-mode").click() },
        { title: "Changer de thème (Clair / Sombre / Couleur)", shortcut: "", run: () => {
          const ord = ["light", "dark", "color"];
          state.settings.theme = ord[(ord.indexOf(state.settings.theme) + 1) % 3];
          applySettingsToDom(state.settings);
          persistSettings();
        }},
        ...state.notes.map((n) => ({ title: `Ouvrir : ${n.subject} / ${n.title}`, shortcut: "", run: () => openNote(n.id) })),
      ];
      cmds.filter((c) => !ql || c.title.toLowerCase().includes(ql)).slice(0, 12).forEach((c) => {
        const row = document.createElement("div");
        row.className = "cmd-row";
        row.innerHTML = `<span>${esc(c.title)}</span><span style="color:var(--text-muted);font-size:11.5px">${esc(c.shortcut)}</span>`;
        row.onclick = () => {
          $("#cmd-modal").classList.add("hidden");
          c.run();
        };
        box.appendChild(row);
      });
    };
    $("#cmd-backdrop").onclick = () => $("#cmd-modal").classList.add("hidden");
    $("#cmd-input").oninput = (e) => renderCmdList(e.target.value);

    // Raccourcis clavier complets (parité Rust)
    document.addEventListener("keydown", (e) => {
      const mod = e.ctrlKey || e.metaKey;
      if (!mod) return;
      const k = e.key.toLowerCase();
      if (k === "k") {
        e.preventDefault();
        $("#cmd-modal").classList.remove("hidden");
        $("#cmd-input").value = "";
        renderCmdList();
        $("#cmd-input").focus();
      } else if (k === "n") {
        e.preventDefault();
        openCreateModal();
      } else if (k === "s") {
        e.preventDefault();
        saveCurrentNote().then(() => showToast("Cours enregistré."));
      } else if (k === "f" || k === "h") {
        e.preventDefault();
        $("#find-bar").classList.remove("hidden");
        $("#find-query").focus();
      } else if (k === "b" && document.activeElement === $("#note-content")) {
        e.preventDefault();
        wrapSelection("**", "**", "texte");
      } else if (k === "i" && document.activeElement === $("#note-content")) {
        e.preventDefault();
        wrapSelection("*", "*", "italique");
      } else if (k === "w" && state.currentNote && state.openTabIds.length) {
        e.preventDefault();
        const cur = state.currentNote.id;
        state.openTabIds = state.openTabIds.filter((x) => x !== cur);
        if (state.openTabIds.length) openNote(state.openTabIds[state.openTabIds.length - 1]);
        else showHome();
      } else if (k === "tab" && state.openTabIds.length > 1 && state.currentNote) {
        e.preventDefault();
        const idx = state.openTabIds.indexOf(state.currentNote.id);
        openNote(state.openTabIds[(idx + 1) % state.openTabIds.length]);
      }
    });
  }

  document.addEventListener("DOMContentLoaded", init);
})();
