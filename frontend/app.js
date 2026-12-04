(() => {
  const state = {
    subjects: [],
    notes: [],
    currentNote: null,
    selectedNoteIds: new Set(),
    selectedExcerpt: "",
    selectedExcerptSource: "",
    collapsedSubjects: new Set(),
    decks: [],
    saveTimer: null,
    searchTimer: null,
    convertTimer: null,
    viewMode: "edit",
  };

  const $ = (id) => document.getElementById(id);

  // Sidebar & Topbar
  const elSidebar = $("sidebar");
  const elBtnShowSidebar = $("btn-show-sidebar");
  const elTree = $("subjects-tree");
  const elSearchInput = $("search-input");
  const elSearchResults = $("search-results");
  const elCrumbSubject = $("crumb-subject");
  const elCrumbTitle = $("crumb-title");
  const elSaveStatus = $("save-status");
  const elViewSwitcher = $("view-switcher");
  const elExportWrap = $("export-wrap");
  const elExportMenu = $("export-menu");
  const elDeleteNoteBtn = $("btn-delete-note");
  const elRevisionsBadge = $("revisions-badge");

  // Page Canvas
  const elEmptyState = $("empty-state");
  const elPageScroll = $("page-scroll");
  const elPageContainer = $("page-container");
  const elNoteTitle = $("note-title");
  const elNoteSubject = $("note-subject");
  const elNoteKind = $("note-kind");
  const elNoteTags = $("note-tags");
  const elNoteContent = $("note-content");
  const elNotePreview = $("note-preview");
  const elEditorPanes = $("editor-panes");

  // Drawer (Prompt Gemini)
  const elDrawer = $("prompt-drawer");
  const elPickerFilter = $("picker-filter");
  const elPickerList = $("course-picker-list");
  const elPickerCount = $("picker-count");
  const elExcerptBanner = $("excerpt-banner");
  const elExcerptLabel = $("excerpt-label");
  const elGeneratedPrompt = $("generated-prompt");
  const elPromptStats = $("prompt-stats");

  // Convert PDF/DOCX Tab
  const elConvertExtra = $("convert-extra");
  const elConvertPromptOutput = $("convert-prompt-output");
  const elConvertStats = $("convert-stats");
  const elConvertNoteTitle = $("convert-note-title");
  const elConvertNoteSubject = $("convert-note-subject");
  const elConvertNoteContent = $("convert-note-content");

  // Import Tab
  const elImportSubject = $("import-subject");
  const elImportTitle = $("import-title");
  const elImportRaw = $("import-raw");

  // Modal & Toast
  const elModal = $("revisions-modal");
  const elModalTitle = $("modal-title");
  const elModalBody = $("revisions-body");
  const elToast = $("toast");

  // Grammar Checker
  const elGrammarLang = $("grammar-lang");
  const elGrammarPanel = $("grammar-panel");
  const elGrammarSummary = $("grammar-summary");
  const elGrammarList = $("grammar-list");
  const elGrammarApplyAll = $("btn-grammar-apply-all");

  // Drawing Modal
  const elDrawingModal = $("drawing-modal");
  const elDrawingModalTitle = $("drawing-modal-title");
  const elDrawCanvas = $("drawing-canvas");
  const elDrawWidth = $("draw-width");
  const elDrawWidthVal = $("draw-width-val");
  const elDrawWidthDot = $("draw-width-dot");
  const elDrawGrid = $("draw-grid");
  const elDrawCaption = $("draw-caption");
  const elBtnInsertDrawing = $("btn-insert-drawing");
  const elBtnDeleteDrawing = $("btn-delete-drawing");

  // Symbols Palette
  const elSymbolsPanel = $("symbols-panel");
  const elSymbolsGrid = $("symbols-grid");
  const elSymbolsSearch = $("symbols-search");

  // --- API ---
  async function api(path, options = {}) {
    const res = await fetch(path, {
      headers: { "Content-Type": "application/json" },
      ...options,
    });
    if (!res.ok) {
      let msg = `Erreur ${res.status}`;
      try {
        const data = await res.json();
        if (data.detail) msg = data.detail;
      } catch (_) {}
      throw new Error(msg);
    }
    return res.json();
  }

  let toastTimer = null;
  function showToast(message) {
    elToast.textContent = message;
    elToast.classList.remove("hidden");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => elToast.classList.add("hidden"), 2500);
  }

  function escapeHtml(str) {
    return String(str)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function getKindIcon(kind) {
    switch (kind) {
      case "cours":
        // Livre ouvert (Cours)
        return `<svg class="note-doc-icon kind-cours" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" title="Cours"><path d="M2 3h6a4 4 0 0 1 4 4v14a3 3 0 0 0-3-3H2z"/><path d="M22 3h-6a4 4 0 0 0-4 4v14a3 3 0 0 1 3-3h7z"/></svg>`;
      case "fiche":
        // Marque-page / synthèse (Fiche de révision)
        return `<svg class="note-doc-icon kind-fiche" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" title="Fiche de révision"><path d="M19 21l-7-5-7 5V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2z"/></svg>`;
      case "exercices":
        // Crayon (Exercices / TD)
        return `<svg class="note-doc-icon kind-exercices" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" title="Exercices / TD"><path d="M12 20h9"/><path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/></svg>`;
      default:
        // Feuille simple (Autre)
        return `<svg class="note-doc-icon kind-autre" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" title="Autre"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/></svg>`;
    }
  }

  // --- Theme ---
  function applyTheme(theme) {
    document.documentElement.setAttribute("data-theme", theme);
    localStorage.setItem("coursnote-theme", theme);
    const hljsLink = $("hljs-theme");
    if (hljsLink) {
      hljsLink.href =
        theme === "dark"
          ? "https://cdn.jsdelivr.net/npm/highlight.js@11.10.0/styles/github-dark.min.css"
          : "https://cdn.jsdelivr.net/npm/highlight.js@11.10.0/styles/github.min.css";
    }
  }

  // --- Data Loading ---
  async function refreshAll(selectNoteId = null) {
    const [subjects, notes, decks] = await Promise.all([
      api("/api/subjects"),
      api("/api/notes"),
      api("/api/revisions"),
    ]);
    state.subjects = subjects;
    state.notes = notes;
    state.decks = decks;
    elRevisionsBadge.textContent = String(decks.length);

    // Nettoyer les IDs supprimés de la sélection multi-cours
    const validIds = new Set(notes.map((n) => n.id));
    for (const id of Array.from(state.selectedNoteIds)) {
      if (!validIds.has(id)) state.selectedNoteIds.delete(id);
    }

    renderSubjectSelects();
    renderTree();
    renderCoursePicker();

    if (selectNoteId) {
      await openNote(selectNoteId);
    } else if (!state.currentNote && notes.length > 0) {
      await openNote(notes[0].id);
    } else if (state.currentNote && !validIds.has(state.currentNote.id)) {
      state.currentNote = null;
      showEmptyState();
    }
  }

  function renderSubjectSelects() {
    const names = state.subjects.map((s) => s.name);
    if (names.length === 0) names.push("Général");

    const fill = (selectEl, preferred) => {
      const prev = selectEl.value;
      selectEl.innerHTML = "";
      names.forEach((name) => {
        const opt = document.createElement("option");
        opt.value = name;
        opt.textContent = name;
        selectEl.appendChild(opt);
      });
      if (preferred && names.includes(preferred)) selectEl.value = preferred;
      else if (prev && names.includes(prev)) selectEl.value = prev;
    };

    const currentSub = state.currentNote?.subject || names[0];
    fill(elNoteSubject, currentSub);
    fill(elImportSubject, currentSub);
    fill(elConvertNoteSubject, currentSub);
  }

  function renderTree() {
    elTree.innerHTML = "";
    const bySubject = new Map();
    state.subjects.forEach((s) => bySubject.set(s.name, []));
    state.notes.forEach((n) => {
      if (!bySubject.has(n.subject)) bySubject.set(n.subject, []);
      bySubject.get(n.subject).push(n);
    });

    if (bySubject.size === 0) {
      elTree.innerHTML = '<div style="padding:8px;color:var(--text-faint);font-size:12.5px">Aucune matière</div>';
      return;
    }

    for (const [subject, notes] of bySubject.entries()) {
      const group = document.createElement("div");
      group.className = "subject-group" + (state.collapsedSubjects.has(subject) ? " closed" : "");

      const header = document.createElement("div");
      header.className = "subject-header";

      const left = document.createElement("div");
      left.className = "subject-header-left";
      left.innerHTML = `<span class="subject-caret">▾</span><span>${escapeHtml(subject)}</span>`;

      const addBtn = document.createElement("button");
      addBtn.className = "subject-add-btn";
      addBtn.title = `Nouvelle page dans ${subject}`;
      addBtn.textContent = "+";
      addBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        createNewNotePrompt(subject);
      });

      header.append(left, addBtn);
      header.addEventListener("click", () => {
        if (state.collapsedSubjects.has(subject)) state.collapsedSubjects.delete(subject);
        else state.collapsedSubjects.add(subject);
        group.classList.toggle("closed");
        scheduleSettingsSave();
      });

      const list = document.createElement("div");
      list.className = "subject-notes";

      notes.forEach((note) => {
        const row = document.createElement("div");
        row.className = "note-row" + (state.currentNote?.id === note.id ? " active" : "");
        row.innerHTML = `
          ${getKindIcon(note.kind)}
          <span class="note-row-title">${escapeHtml(note.title)}</span>
        `;
        row.addEventListener("click", () => openNote(note.id));
        list.appendChild(row);
      });

      group.append(header, list);
      elTree.appendChild(group);
    }
  }

  function showEmptyState() {
    elEmptyState.classList.remove("hidden");
    elPageScroll.classList.add("hidden");
    elViewSwitcher.classList.add("hidden");
    elExportWrap.classList.add("hidden");
    elDeleteNoteBtn.classList.add("hidden");
    elCrumbSubject.textContent = "Cahier";
    elCrumbTitle.textContent = "Aucune page";
    elSaveStatus.textContent = "";
  }

  async function openNote(noteId) {
    try {
      const note = await api(`/api/notes/${encodeURI(noteId)}`);
      state.currentNote = note;
      elEmptyState.classList.add("hidden");
      elPageScroll.classList.remove("hidden");
      elViewSwitcher.classList.remove("hidden");
      elExportWrap.classList.remove("hidden");
      elDeleteNoteBtn.classList.remove("hidden");

      elCrumbSubject.textContent = note.subject;
      elCrumbTitle.textContent = note.title;
      elNoteTitle.value = note.title;
      renderSubjectSelects();
      elNoteSubject.value = note.subject;
      elNoteKind.value = note.kind;
      elNoteTags.value = note.tags.join(", ");
      elNoteContent.value = note.content;
      elSaveStatus.textContent = "Enregistré";

      autoResizeTextarea();
      renderPreview();
      renderTree();
      renderCoursePicker();
      scheduleSettingsSave();
    } catch (err) {
      showToast(err.message);
    }
  }

  function autoResizeTextarea() {
    if (state.viewMode === "edit") {
      elNoteContent.style.height = "auto";
      elNoteContent.style.height = Math.max(420, elNoteContent.scrollHeight) + "px";
    } else {
      elNoteContent.style.height = "";
    }
  }

  // --- Markdown + LaTeX + Code Preview ---
  function renderPreview() {
    const raw = elNoteContent.value || "";
    if (typeof window.marked !== "undefined") {
      const mathBlocks = [];
      let protectedText = raw.replace(/\$\$[\s\S]+?\$\$/g, (match) => {
        const idx = mathBlocks.push(match) - 1;
        return `@@MATH_BLOCK_${idx}@@`;
      });
      protectedText = protectedText.replace(/(?<!\$)\$(?!\$)([^\n$]+?)\$(?!\$)/g, (match) => {
        const idx = mathBlocks.push(match) - 1;
        return `@@MATH_BLOCK_${idx}@@`;
      });

      let html = window.marked.parse(protectedText, { breaks: true, gfm: true });
      html = html.replace(/@@MATH_BLOCK_(\d+)@@/g, (_, idx) => mathBlocks[Number(idx)]);
      elNotePreview.innerHTML = html;

      if (typeof window.hljs !== "undefined") {
        elNotePreview.querySelectorAll("pre code").forEach((block) => {
          window.hljs.highlightElement(block);
        });
      }
      if (typeof window.renderMathInElement !== "undefined") {
        window.renderMathInElement(elNotePreview, {
          delimiters: [
            { left: "$$", right: "$$", display: true },
            { left: "$", right: "$", display: false },
          ],
          throwOnError: false,
        });
      }

      decorateSchemaImages();
    } else {
      elNotePreview.innerHTML = `<pre style="white-space:pre-wrap;font-family:inherit">${escapeHtml(raw)}</pre>`;
    }
  }

  let assetCacheBuster = Date.now();

  function decorateSchemaImages() {
    elNotePreview.querySelectorAll("img").forEach((img) => {
      const rawSrc = img.getAttribute("src") || "";
      const match = rawSrc.match(/^\/api\/assets\/([a-zA-Z0-9._-]+\.png)/);
      if (!match) return;
      const filename = match[1];
      const altText = img.getAttribute("alt") || "Schéma";

      // Force fresh image load after edits
      img.src = `/api/assets/${filename}?t=${assetCacheBuster}`;

      const wrapper = document.createElement("div");
      wrapper.className = "schema-figure";
      img.parentNode.insertBefore(wrapper, img);
      wrapper.appendChild(img);

      const bar = document.createElement("div");
      bar.className = "schema-actions";

      const btnEdit = document.createElement("button");
      btnEdit.className = "schema-action-btn";
      btnEdit.textContent = "Modifier";
      btnEdit.addEventListener("click", (e) => {
        e.preventDefault();
        e.stopPropagation();
        openDrawingModal({ filename, label: altText });
      });

      const btnDel = document.createElement("button");
      btnDel.className = "schema-action-btn danger";
      btnDel.textContent = "Supprimer";
      btnDel.addEventListener("click", (e) => {
        e.preventDefault();
        e.stopPropagation();
        deleteSchemaByFilename(filename);
      });

      bar.append(btnEdit, btnDel);
      wrapper.appendChild(bar);
    });
  }

  // --- Autosave ---
  function scheduleSave() {
    if (!state.currentNote) return;
    elSaveStatus.textContent = "Enregistrement…";
    clearTimeout(state.saveTimer);
    state.saveTimer = setTimeout(saveCurrentNote, 450);
  }

  async function saveCurrentNote() {
    if (!state.currentNote) return;
    const oldId = state.currentNote.id;
    const payload = {
      title: elNoteTitle.value.trim() || "Sans titre",
      subject: elNoteSubject.value || state.currentNote.subject,
      kind: elNoteKind.value,
      tags: elNoteTags.value
        .split(",")
        .map((t) => t.trim())
        .filter(Boolean),
      content: elNoteContent.value,
    };
    try {
      const updated = await api(`/api/notes/${encodeURI(oldId)}`, {
        method: "PUT",
        body: JSON.stringify(payload),
      });
      state.currentNote = updated;
      elCrumbSubject.textContent = updated.subject;
      elCrumbTitle.textContent = updated.title;
      if (oldId !== updated.id && state.selectedNoteIds.has(oldId)) {
        state.selectedNoteIds.delete(oldId);
        state.selectedNoteIds.add(updated.id);
      }
      elSaveStatus.textContent = "Enregistré";
      // Refresh sidebar silently without resetting cursor
      const [subjects, notes] = await Promise.all([api("/api/subjects"), api("/api/notes")]);
      state.subjects = subjects;
      state.notes = notes;
      renderTree();
      renderCoursePicker();
    } catch (err) {
      elSaveStatus.textContent = "Erreur";
      showToast(err.message);
    }
  }

  // --- Drawer Control ---
  function openDrawer(tabName = "courses") {
    elDrawer.classList.remove("hidden");
    switchDrawerTab(tabName);
    if (tabName === "courses") {
      if (state.selectedNoteIds.size === 0 && !state.selectedExcerpt && state.currentNote) {
        state.selectedNoteIds.add(state.currentNote.id);
      }
      renderCoursePicker();
    } else if (tabName === "convert") {
      loadConvertPrompt();
    }
  }

  function closeDrawer() {
    elDrawer.classList.add("hidden");
  }

  function switchDrawerTab(tabName) {
    document.querySelectorAll(".drawer-tab").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.tab === tabName);
    });
    $("drawer-tab-courses").classList.toggle("hidden", tabName !== "courses");
    $("drawer-tab-convert").classList.toggle("hidden", tabName !== "convert");
    $("drawer-tab-import").classList.toggle("hidden", tabName !== "import");
  }

  // --- Multi-Course Picker (inside Drawer) ---
  function renderCoursePicker() {
    const filter = (elPickerFilter.value || "").trim().toLowerCase();
    elPickerList.innerHTML = "";

    elExcerptBanner.classList.toggle("hidden", !state.selectedExcerpt);
    if (state.selectedExcerpt) {
      elExcerptLabel.textContent = `Extrait surligné (${state.selectedExcerpt.length} car.)`;
    }

    const bySubject = new Map();
    state.notes.forEach((n) => {
      if (
        filter &&
        !n.title.toLowerCase().includes(filter) &&
        !n.subject.toLowerCase().includes(filter)
      ) {
        return;
      }
      if (!bySubject.has(n.subject)) bySubject.set(n.subject, []);
      bySubject.get(n.subject).push(n);
    });

    if (bySubject.size === 0) {
      elPickerList.innerHTML = '<div style="padding:6px;font-size:12px;color:var(--text-muted)">Aucun cours trouvé.</div>';
    } else {
      for (const [subject, notes] of bySubject.entries()) {
        const block = document.createElement("div");

        const head = document.createElement("div");
        head.className = "picker-subject-head";
        const allChecked = notes.every((n) => state.selectedNoteIds.has(n.id));
        head.innerHTML = `<span>${escapeHtml(subject)}</span>`;

        const toggleBtn = document.createElement("button");
        toggleBtn.className = "link-btn";
        toggleBtn.textContent = allChecked ? "Aucun" : "Tout";
        toggleBtn.addEventListener("click", () => {
          notes.forEach((n) => {
            if (allChecked) state.selectedNoteIds.delete(n.id);
            else state.selectedNoteIds.add(n.id);
          });
          renderCoursePicker();
        });
        head.appendChild(toggleBtn);
        block.appendChild(head);

        notes.forEach((note) => {
          const label = document.createElement("label");
          label.className = "picker-note-item";
          const cb = document.createElement("input");
          cb.type = "checkbox";
          cb.checked = state.selectedNoteIds.has(note.id);
          cb.addEventListener("change", () => {
            if (cb.checked) state.selectedNoteIds.add(note.id);
            else state.selectedNoteIds.delete(note.id);
            updatePickerCount();
          });
          const span = document.createElement("span");
          span.textContent = note.title;
          label.append(cb, span);
          block.appendChild(label);
        });

        elPickerList.appendChild(block);
      }
    }

    updatePickerCount();
  }

  function updatePickerCount() {
    const count = state.selectedNoteIds.size;
    elPickerCount.textContent = count <= 1 ? `${count} cours sélectionné` : `${count} cours sélectionnés`;
  }

  // --- Prompt Generation (Multi-course) ---
  async function generatePrompt() {
    const actions = Array.from(document.querySelectorAll('input[name="ai-action"]:checked')).map(
      (el) => el.value
    );
    const noteIds = Array.from(state.selectedNoteIds);
    if (noteIds.length === 0 && !state.selectedExcerpt && !$("ai-question").value.trim()) {
      showToast("Sélectionnez au moins un cours ou posez une question.");
      return;
    }

    try {
      const res = await api("/api/prompts/generate", {
        method: "POST",
        body: JSON.stringify({
          note_ids: noteIds,
          selected_text: state.selectedExcerpt,
          selected_source_title: state.selectedExcerptSource,
          actions,
          custom_question: $("ai-question").value,
          detail_level: $("ai-detail").value,
          study_level: $("ai-level").value.trim() || "BUT / Licence",
          strict_course_only: $("ai-strict-only").checked,
        }),
      });
      elGeneratedPrompt.value = res.prompt;
      elPromptStats.textContent = `${res.char_count} car. · ~${res.estimated_tokens} tok.`;
    } catch (err) {
      showToast(err.message);
    }
  }

  // --- Convert PDF / DOCX Prompt ---
  async function loadConvertPrompt() {
    const fidelity = document.querySelector('input[name="convert-fidelity"]:checked')?.value || "exact";
    const keepExact = fidelity === "exact";
    const extra = elConvertExtra.value.trim();
    const level = $("ai-level").value.trim() || "BUT / Licence";

    try {
      const params = new URLSearchParams({
        study_level: level,
        keep_exact: String(keepExact),
        extra,
      });
      const res = await api(`/api/prompts/convert-document?${params.toString()}`);
      elConvertPromptOutput.value = res.prompt;
      elConvertStats.textContent = `${res.char_count} car. · ~${res.estimated_tokens} tok.`;
    } catch (err) {
      showToast(err.message);
    }
  }

  async function copyText(text, successMsg) {
    try {
      await navigator.clipboard.writeText(text);
      showToast(successMsg);
    } catch (_) {
      const tmp = document.createElement("textarea");
      tmp.value = text;
      document.body.appendChild(tmp);
      tmp.select();
      document.execCommand("copy");
      tmp.remove();
      showToast(successMsg);
    }
  }

  // --- Import Gemini Response ---
  async function handleImport(mode) {
    const raw = elImportRaw.value.trim();
    if (!raw) {
      showToast("Collez d'abord la réponse de Gemini.");
      return;
    }
    const sourceIds =
      state.selectedNoteIds.size > 0
        ? Array.from(state.selectedNoteIds)
        : state.currentNote
          ? [state.currentNote.id]
          : [];

    try {
      const res = await api("/api/revisions/import", {
        method: "POST",
        body: JSON.stringify({
          raw_text: raw,
          title: elImportTitle.value.trim(),
          subject: elImportSubject.value || state.currentNote?.subject || "Général",
          source_note_ids: sourceIds,
          mode,
          kind: "fiche",
        }),
      });
      elImportRaw.value = "";
      elImportTitle.value = "";
      closeDrawer();
      if (res.imported_type === "note") {
        showToast("Fiche enregistrée dans vos pages.");
        await refreshAll(res.note.id);
      } else {
        showToast(`${res.decks.length} deck(s) importé(s).`);
        await refreshAll(state.currentNote?.id);
        openRevisionsModal(res.decks[0]);
      }
    } catch (err) {
      showToast(err.message);
    }
  }

  // --- Revisions Modal (Flashcards & QCM) ---
  function openRevisionsModal(autoPlayDeck = null) {
    elModal.classList.remove("hidden");
    if (autoPlayDeck) {
      if (autoPlayDeck.deck_type === "flashcards") renderFlashcardPlayer(autoPlayDeck);
      else renderQuizPlayer(autoPlayDeck);
    } else {
      renderDecksList();
    }
  }

  function closeRevisionsModal() {
    elModal.classList.add("hidden");
  }

  function renderDecksList() {
    elModalTitle.textContent = "Révisions (Flashcards & QCM)";
    elModalBody.innerHTML = "";

    if (state.decks.length === 0) {
      elModalBody.innerHTML =
        '<p class="helper-text">Aucun deck enregistré. Générez un prompt avec <b>Flashcards</b> ou <b>QCM</b>, puis collez la réponse de Gemini dans l\'onglet <b>Importer réponse</b>.</p>';
      return;
    }

    state.decks.forEach((deck) => {
      const card = document.createElement("div");
      card.className = "deck-card";
      const label = deck.deck_type === "flashcards" ? "Flashcards" : "QCM";
      card.innerHTML = `
        <div>
          <h3>${escapeHtml(deck.title)}</h3>
          <span>${label} · ${escapeHtml(deck.subject)} · ${deck.items.length} élément(s)</span>
        </div>
      `;
      const actions = document.createElement("div");
      actions.className = "deck-card-actions";

      const btnPlay = document.createElement("button");
      btnPlay.className = "btn btn-primary btn-sm";
      btnPlay.textContent = "Réviser";
      btnPlay.addEventListener("click", () => {
        if (deck.deck_type === "flashcards") renderFlashcardPlayer(deck);
        else renderQuizPlayer(deck);
      });

      const btnDel = document.createElement("button");
      btnDel.className = "icon-btn danger";
      btnDel.title = "Supprimer";
      btnDel.textContent = "✕";
      btnDel.addEventListener("click", async () => {
        await api(`/api/revisions/${deck.id}`, { method: "DELETE" });
        await refreshAll(state.currentNote?.id);
        renderDecksList();
      });

      actions.append(btnPlay, btnDel);
      card.appendChild(actions);
      elModalBody.appendChild(card);
    });
  }

  function renderFlashcardPlayer(deck) {
    let idx = 0;
    let flipped = false;
    let known = 0;

    const draw = () => {
      elModalTitle.textContent = `${deck.title} (${Math.min(idx + 1, deck.items.length)}/${deck.items.length})`;
      elModalBody.innerHTML = "";

      if (idx >= deck.items.length) {
        elModalBody.innerHTML = `
          <div class="flashcard-stage">
            <div class="flashcard-face-label">Terminé</div>
            <div class="flashcard-text">Score : ${known} / ${deck.items.length} cartes maîtrisées</div>
          </div>
          <div class="player-nav">
            <button id="fc-back" class="btn btn-outline">← Tous les decks</button>
            <button id="fc-restart" class="btn btn-primary">Recommencer</button>
          </div>
        `;
        $("fc-back").addEventListener("click", renderDecksList);
        $("fc-restart").addEventListener("click", () => {
          idx = 0;
          flipped = false;
          known = 0;
          draw();
        });
        return;
      }

      const item = deck.items[idx];
      const stage = document.createElement("div");
      stage.className = "flashcard-stage";
      stage.innerHTML = `
        <div class="flashcard-face-label">${flipped ? "Réponse (cliquer pour retourner)" : "Question (cliquer pour voir la réponse)"}</div>
        <div class="flashcard-text">${escapeHtml(flipped ? item.back : item.front)}</div>
      `;
      stage.addEventListener("click", () => {
        flipped = !flipped;
        draw();
      });

      const nav = document.createElement("div");
      nav.className = "player-nav";
      nav.innerHTML = `
        <button id="fc-list" class="btn btn-outline">← Retour</button>
        <div style="display:flex;gap:8px">
          <button id="fc-review" class="btn btn-outline">À revoir</button>
          <button id="fc-known" class="btn btn-primary">Je sais</button>
        </div>
      `;

      elModalBody.append(stage, nav);
      $("fc-list").addEventListener("click", renderDecksList);
      $("fc-review").addEventListener("click", () => {
        idx++;
        flipped = false;
        draw();
      });
      $("fc-known").addEventListener("click", () => {
        known++;
        idx++;
        flipped = false;
        draw();
      });
    };

    draw();
  }

  function renderQuizPlayer(deck) {
    let idx = 0;
    let score = 0;
    let answered = false;

    const draw = () => {
      elModalTitle.textContent = `${deck.title} (${Math.min(idx + 1, deck.items.length)}/${deck.items.length})`;
      elModalBody.innerHTML = "";

      if (idx >= deck.items.length) {
        elModalBody.innerHTML = `
          <div class="flashcard-stage">
            <div class="flashcard-face-label">QCM terminé</div>
            <div class="flashcard-text">Score final : ${score} / ${deck.items.length}</div>
          </div>
          <div class="player-nav">
            <button id="qz-back" class="btn btn-outline">← Tous les decks</button>
            <button id="qz-restart" class="btn btn-primary">Refaire le QCM</button>
          </div>
        `;
        $("qz-back").addEventListener("click", renderDecksList);
        $("qz-restart").addEventListener("click", () => {
          idx = 0;
          score = 0;
          answered = false;
          draw();
        });
        return;
      }

      const item = deck.items[idx];
      const qEl = document.createElement("h3");
      qEl.style.margin = "0";
      qEl.textContent = item.question;

      const choicesWrap = document.createElement("div");
      choicesWrap.className = "quiz-choices";

      const expEl = document.createElement("div");
      expEl.className = "quiz-explanation hidden";

      item.choices.forEach((choice, cIdx) => {
        const btn = document.createElement("button");
        btn.className = "quiz-choice";
        btn.textContent = `${String.fromCharCode(65 + cIdx)}. ${choice}`;
        btn.addEventListener("click", () => {
          if (answered) return;
          answered = true;
          choicesWrap.querySelectorAll("button").forEach((b, bIdx) => {
            b.disabled = true;
            if (bIdx === item.answer_index) b.classList.add("correct");
            else if (bIdx === cIdx) b.classList.add("wrong");
          });
          if (cIdx === item.answer_index) score++;
          if (item.explanation) {
            expEl.textContent = item.explanation;
            expEl.classList.remove("hidden");
          }
          $("qz-next").disabled = false;
        });
        choicesWrap.appendChild(btn);
      });

      const nav = document.createElement("div");
      nav.className = "player-nav";
      nav.innerHTML = `
        <button id="qz-list" class="btn btn-outline">← Retour</button>
        <button id="qz-next" class="btn btn-primary" disabled>Suivant →</button>
      `;

      elModalBody.append(qEl, choicesWrap, expEl, nav);
      $("qz-list").addEventListener("click", renderDecksList);
      $("qz-next").addEventListener("click", () => {
        idx++;
        answered = false;
        draw();
      });
    };

    draw();
  }

  // --- Grammar Checker (FR / EN) ---
  let grammarMatches = [];
  let grammarBaseOffset = 0;

  function applyGrammarLanguage(lang) {
    elGrammarLang.value = lang;
    elNoteContent.setAttribute("lang", lang === "en" ? "en" : "fr");
    localStorage.setItem("coursnote-grammar-lang", lang);
  }

  function renderGrammarPanel(langLabel) {
    elGrammarList.innerHTML = "";
    const actionable = grammarMatches.filter((m) => m.replacements && m.replacements.length > 0);
    elGrammarApplyAll.classList.toggle("hidden", actionable.length === 0);

    if (grammarMatches.length === 0) {
      elGrammarSummary.textContent = `Correction (${langLabel}) — Aucune faute détectée`;
      elGrammarList.innerHTML =
        '<div class="helper-text">Votre texte est propre (les blocs de code et formules LaTeX ont été ignorés).</div>';
      return;
    }

    elGrammarSummary.textContent = `Correction (${langLabel}) — ${grammarMatches.length} suggestion(s)`;

    grammarMatches.forEach((m, index) => {
      const card = document.createElement("div");
      card.className = "grammar-item";

      const top = document.createElement("div");
      top.className = "grammar-item-top";
      top.innerHTML = `
        <span class="grammar-wrong">${escapeHtml(m.original || "…")}</span>
        <span class="grammar-msg">${escapeHtml(m.short_message || m.message)}</span>
      `;
      card.appendChild(top);

      if (m.replacements && m.replacements.length > 0) {
        const sugRow = document.createElement("div");
        sugRow.className = "grammar-suggestions";
        m.replacements.forEach((rep) => {
          const btn = document.createElement("button");
          btn.className = "grammar-chip";
          btn.textContent = rep;
          btn.addEventListener("click", () => applySingleGrammarFix(index, rep, langLabel));
          sugRow.appendChild(btn);
        });
        card.appendChild(sugRow);
      }

      elGrammarList.appendChild(card);
    });
  }

  function applySingleGrammarFix(matchIndex, replacement, langLabel) {
    const m = grammarMatches[matchIndex];
    if (!m) return;
    const start = grammarBaseOffset + m.offset;
    const end = start + m.length;
    const currentText = elNoteContent.value;
    elNoteContent.value = currentText.slice(0, start) + replacement + currentText.slice(end);

    const delta = replacement.length - m.length;
    grammarMatches.splice(matchIndex, 1);
    grammarMatches.forEach((other) => {
      if (other.offset > m.offset) other.offset += delta;
    });

    autoResizeTextarea();
    renderPreview();
    scheduleSave();
    renderGrammarPanel(langLabel);
  }

  function applyAllGrammarFixes() {
    const langLabel = elGrammarLang.value === "en" ? "Anglais" : "Français";
    const sorted = [...grammarMatches]
      .filter((m) => m.replacements && m.replacements.length > 0)
      .sort((a, b) => b.offset - a.offset);

    let text = elNoteContent.value;
    sorted.forEach((m) => {
      const start = grammarBaseOffset + m.offset;
      const end = start + m.length;
      text = text.slice(0, start) + m.replacements[0] + text.slice(end);
    });

    elNoteContent.value = text;
    grammarMatches = [];
    autoResizeTextarea();
    renderPreview();
    scheduleSave();
    renderGrammarPanel(langLabel);
    showToast("Toutes les corrections ont été appliquées.");
  }

  async function runGrammarCheck() {
    if (!state.currentNote) return;
    const lang = elGrammarLang.value === "en" ? "en" : "fr";
    const langLabel = lang === "en" ? "Anglais" : "Français";
    const selStart = elNoteContent.selectionStart;
    const selEnd = elNoteContent.selectionEnd;
    const hasSelection = selEnd > selStart;
    const textToCheck = hasSelection ? elNoteContent.value.slice(selStart, selEnd) : elNoteContent.value;
    grammarBaseOffset = hasSelection ? selStart : 0;

    if (!textToCheck.trim()) {
      showToast("La page est vide.");
      return;
    }

    const btnCheck = $("btn-check-grammar");
    btnCheck.disabled = true;
    btnCheck.textContent = "Analyse…";
    elGrammarPanel.classList.remove("hidden");
    elGrammarSummary.textContent = `Analyse grammaticale (${langLabel}) en cours…`;
    elGrammarList.innerHTML = "";
    elGrammarApplyAll.classList.add("hidden");

    try {
      const res = await api("/api/grammar/check", {
        method: "POST",
        body: JSON.stringify({ text: textToCheck, language: lang }),
      });

      if (res.offline) {
        elGrammarSummary.textContent = `Correction (${langLabel}) — Service hors-ligne`;
        elGrammarList.innerHTML = `
          <div class="helper-text">
            Impossible de joindre le vérificateur en ligne. Le correcteur intégré du navigateur reste actif, ou vous pouvez générer un prompt de correction pour Gemini.
          </div>
          <div>
            <button id="btn-grammar-gemini-fallback" class="btn btn-outline btn-sm">Générer un prompt de correction Gemini</button>
          </div>
        `;
        $("btn-grammar-gemini-fallback").addEventListener("click", () => {
          $("ai-question").value =
            lang === "en"
              ? "Proofread and fix all English grammar, spelling, and phrasing mistakes in this course while keeping Markdown, code, and LaTeX intact."
              : "Corrige toutes les fautes d'orthographe, de grammaire et de syntaxe en français dans ce cours en conservant intact le Markdown, le code et le LaTeX.";
          document.querySelectorAll('input[name="ai-action"]').forEach((cb) => {
            cb.checked = cb.value === "question";
          });
          openDrawer("courses");
          generatePrompt();
        });
        return;
      }

      grammarMatches = res.matches || [];
      renderGrammarPanel(langLabel);
    } catch (err) {
      elGrammarSummary.textContent = "Erreur lors de l'analyse";
      elGrammarList.innerHTML = `<div class="helper-text">${escapeHtml(err.message)}</div>`;
    } finally {
      btnCheck.disabled = false;
      btnCheck.textContent = "Corriger";
    }
  }

  // --- Hand-Drawn Diagram Editor (Canvas) ---
  const drawState = {
    tool: "pen",
    color: "#2f2f2f",
    width: 4,
    drawing: false,
    startX: 0,
    startY: 0,
    snapshot: null,
    history: [],
    historyIdx: -1,
    editingFilename: null,
    // Selection & move state
    selection: null, // { x, y, w, h, baseSnapshot, patchCanvas, dragging, dragStartX, dragStartY, origX, origY }
    selecting: false,
  };

  const drawCtx = elDrawCanvas.getContext("2d");

  function drawBackgroundRegion(ctx, rx, ry, rw, rh, showGrid) {
    ctx.save();
    ctx.beginPath();
    ctx.rect(rx, ry, rw, rh);
    ctx.clip();
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(rx, ry, rw, rh);
    if (showGrid) {
      ctx.strokeStyle = "#ecebe8";
      ctx.lineWidth = 1;
      const step = 24;
      const startX = Math.floor(rx / step) * step;
      const startY = Math.floor(ry / step) * step;
      for (let x = startX; x <= rx + rw + step; x += step) {
        if (x <= 0) continue;
        ctx.beginPath();
        ctx.moveTo(x + 0.5, ry);
        ctx.lineTo(x + 0.5, ry + rh);
        ctx.stroke();
      }
      for (let y = startY; y <= ry + rh + step; y += step) {
        if (y <= 0) continue;
        ctx.beginPath();
        ctx.moveTo(rx, y + 0.5);
        ctx.lineTo(rx + rw, y + 0.5);
        ctx.stroke();
      }
    }
    ctx.restore();
  }

  function drawBackground(ctx, showGrid) {
    drawBackgroundRegion(ctx, 0, 0, elDrawCanvas.width, elDrawCanvas.height, showGrid);
  }

  function commitSelection(pushHist = true) {
    if (!drawState.selection) return;
    const sel = drawState.selection;
    drawCtx.putImageData(sel.baseSnapshot, 0, 0);
    drawCtx.drawImage(sel.patchCanvas, sel.x, sel.y);
    drawState.selection = null;
    if (pushHist) pushDrawHistory();
  }

  function deleteActiveSelection() {
    if (!drawState.selection) return;
    const sel = drawState.selection;
    drawCtx.putImageData(sel.baseSnapshot, 0, 0);
    drawState.selection = null;
    pushDrawHistory();
    showToast("Zone sélectionnée supprimée.");
  }

  function renderSelectionOverlay() {
    if (!drawState.selection) return;
    const sel = drawState.selection;
    drawCtx.putImageData(sel.baseSnapshot, 0, 0);
    drawCtx.drawImage(sel.patchCanvas, sel.x, sel.y);
    drawCtx.save();
    drawCtx.strokeStyle = "#2383e2";
    drawCtx.lineWidth = 1.5;
    drawCtx.setLineDash([5, 4]);
    drawCtx.strokeRect(sel.x + 0.5, sel.y + 0.5, sel.w, sel.h);
    drawCtx.restore();
  }

  function liftSelectionRegion(x, y, w, h) {
    const rx = Math.max(0, Math.round(x));
    const ry = Math.max(0, Math.round(y));
    const rw = Math.min(elDrawCanvas.width - rx, Math.round(w));
    const rh = Math.min(elDrawCanvas.height - ry, Math.round(h));
    if (rw < 8 || rh < 8) return;

    const patchCanvas = document.createElement("canvas");
    patchCanvas.width = rw;
    patchCanvas.height = rh;
    const pCtx = patchCanvas.getContext("2d");
    const regionData = drawCtx.getImageData(rx, ry, rw, rh);
    const data = regionData.data;

    // Rendre le fond blanc et la grille (#ecebe8) transparents pour un déplacement propre
    for (let i = 0; i < data.length; i += 4) {
      const r = data[i];
      const g = data[i + 1];
      const b = data[i + 2];
      const isWhite = r > 248 && g > 248 && b > 248;
      const isGrid = Math.abs(r - 236) <= 4 && Math.abs(g - 235) <= 4 && Math.abs(b - 232) <= 4;
      if (isWhite || isGrid) {
        data[i + 3] = 0;
      }
    }
    pCtx.putImageData(regionData, 0, 0);

    // Effacer proprement la zone d'origine (avec la grille si active)
    drawBackgroundRegion(drawCtx, rx, ry, rw, rh, elDrawGrid.checked);
    const baseSnapshot = drawCtx.getImageData(0, 0, elDrawCanvas.width, elDrawCanvas.height);

    drawState.selection = {
      x: rx,
      y: ry,
      w: rw,
      h: rh,
      baseSnapshot,
      patchCanvas,
      dragging: false,
      dragStartX: 0,
      dragStartY: 0,
      origX: rx,
      origY: ry,
    };
    renderSelectionOverlay();
  }

  function pushDrawHistory() {
    drawState.history = drawState.history.slice(0, drawState.historyIdx + 1);
    drawState.history.push(drawCtx.getImageData(0, 0, elDrawCanvas.width, elDrawCanvas.height));
    if (drawState.history.length > 35) drawState.history.shift();
    drawState.historyIdx = drawState.history.length - 1;
  }

  function resetDrawingCanvas() {
    drawState.selection = null;
    drawState.selecting = false;
    drawBackground(drawCtx, elDrawGrid.checked);
    drawState.history = [];
    drawState.historyIdx = -1;
    pushDrawHistory();
  }

  function openDrawingModal(editInfo = null) {
    if (!state.currentNote) {
      showToast("Ouvrez d'abord une page pour y insérer un schéma.");
      return;
    }
    elDrawingModal.classList.remove("hidden");

    if (editInfo && editInfo.filename) {
      drawState.editingFilename = editInfo.filename;
      elDrawingModalTitle.textContent = "Modifier le schéma";
      elBtnInsertDrawing.textContent = "Mettre à jour";
      elBtnDeleteDrawing.classList.remove("hidden");
      elDrawCaption.value = editInfo.label || "Schéma";

      // Charger l'image existante sur le canvas
      drawBackground(drawCtx, false);
      const img = new Image();
      img.onload = () => {
        drawCtx.drawImage(img, 0, 0, elDrawCanvas.width, elDrawCanvas.height);
        drawState.history = [];
        drawState.historyIdx = -1;
        pushDrawHistory();
      };
      img.src = `/api/assets/${editInfo.filename}?t=${Date.now()}`;
    } else {
      drawState.editingFilename = null;
      elDrawingModalTitle.textContent = "Dessiner un schéma";
      elBtnInsertDrawing.textContent = "Insérer dans la page";
      elBtnDeleteDrawing.classList.add("hidden");
      elDrawCaption.value = "";
      resetDrawingCanvas();
    }
  }

  function closeDrawingModal() {
    commitSelection(false);
    elDrawingModal.classList.add("hidden");
    drawState.editingFilename = null;
  }

  function getCanvasPos(e) {
    const rect = elDrawCanvas.getBoundingClientRect();
    const scaleX = elDrawCanvas.width / rect.width;
    const scaleY = elDrawCanvas.height / rect.height;
    return {
      x: (e.clientX - rect.left) * scaleX,
      y: (e.clientY - rect.top) * scaleY,
    };
  }

  function drawArrowHead(ctx, fromX, fromY, toX, toY, size) {
    const angle = Math.atan2(toY - fromY, toX - fromX);
    const headLen = Math.max(10, size * 3.5);
    ctx.beginPath();
    ctx.moveTo(toX, toY);
    ctx.lineTo(toX - headLen * Math.cos(angle - Math.PI / 6), toY - headLen * Math.sin(angle - Math.PI / 6));
    ctx.moveTo(toX, toY);
    ctx.lineTo(toX - headLen * Math.cos(angle + Math.PI / 6), toY - headLen * Math.sin(angle + Math.PI / 6));
    ctx.stroke();
  }

  elDrawCanvas.addEventListener("pointerdown", (e) => {
    const pos = getCanvasPos(e);

    // Outil Sélection & déplacement
    if (drawState.tool === "select") {
      if (drawState.selection) {
        const sel = drawState.selection;
        const inside =
          pos.x >= sel.x && pos.x <= sel.x + sel.w && pos.y >= sel.y && pos.y <= sel.y + sel.h;
        if (inside) {
          sel.dragging = true;
          sel.dragStartX = pos.x;
          sel.dragStartY = pos.y;
          sel.origX = sel.x;
          sel.origY = sel.y;
          elDrawCanvas.setPointerCapture(e.pointerId);
          return;
        }
        commitSelection(true);
      }
      drawState.selecting = true;
      drawState.startX = pos.x;
      drawState.startY = pos.y;
      drawState.snapshot = drawCtx.getImageData(0, 0, elDrawCanvas.width, elDrawCanvas.height);
      elDrawCanvas.setPointerCapture(e.pointerId);
      return;
    }

    // Si une sélection était active et qu'on dessine avec un autre outil, on la valide d'abord
    if (drawState.selection) commitSelection(true);

    if (drawState.tool === "text") {
      const label = prompt("Texte à placer sur le schéma :");
      if (label && label.trim()) {
        drawCtx.save();
        drawCtx.fillStyle = drawState.color;
        drawCtx.font = `600 ${14 + drawState.width * 1.5}px ui-sans-serif, system-ui, sans-serif`;
        drawCtx.fillText(label.trim(), pos.x, pos.y);
        drawCtx.restore();
        pushDrawHistory();
      }
      return;
    }

    drawState.drawing = true;
    drawState.startX = pos.x;
    drawState.startY = pos.y;
    elDrawCanvas.setPointerCapture(e.pointerId);

    drawCtx.lineCap = "round";
    drawCtx.lineJoin = "round";
    drawCtx.strokeStyle = drawState.tool === "eraser" ? "#ffffff" : drawState.color;
    drawCtx.lineWidth = drawState.tool === "eraser" ? Math.max(8, drawState.width * 3) : drawState.width;

    if (drawState.tool === "pen" || drawState.tool === "eraser") {
      drawCtx.beginPath();
      drawCtx.moveTo(pos.x, pos.y);
    } else {
      drawState.snapshot = drawCtx.getImageData(0, 0, elDrawCanvas.width, elDrawCanvas.height);
    }
  });

  elDrawCanvas.addEventListener("pointermove", (e) => {
    const pos = getCanvasPos(e);

    if (drawState.tool === "select") {
      if (drawState.selection && drawState.selection.dragging) {
        const sel = drawState.selection;
        sel.x = sel.origX + (pos.x - sel.dragStartX);
        sel.y = sel.origY + (pos.y - sel.dragStartY);
        renderSelectionOverlay();
        return;
      }
      if (drawState.selecting && drawState.snapshot) {
        drawCtx.putImageData(drawState.snapshot, 0, 0);
        const rx = Math.min(drawState.startX, pos.x);
        const ry = Math.min(drawState.startY, pos.y);
        const rw = Math.abs(pos.x - drawState.startX);
        const rh = Math.abs(pos.y - drawState.startY);
        drawCtx.save();
        drawCtx.strokeStyle = "#2383e2";
        drawCtx.fillStyle = "rgba(35, 131, 226, 0.08)";
        drawCtx.lineWidth = 1.5;
        drawCtx.setLineDash([5, 4]);
        drawCtx.fillRect(rx, ry, rw, rh);
        drawCtx.strokeRect(rx + 0.5, ry + 0.5, rw, rh);
        drawCtx.restore();
      }
      return;
    }

    if (!drawState.drawing) return;

    if (drawState.tool === "pen" || drawState.tool === "eraser") {
      drawCtx.lineTo(pos.x, pos.y);
      drawCtx.stroke();
      return;
    }

    if (drawState.snapshot) {
      drawCtx.putImageData(drawState.snapshot, 0, 0);
    }

    drawCtx.beginPath();
    if (drawState.tool === "line" || drawState.tool === "arrow") {
      drawCtx.moveTo(drawState.startX, drawState.startY);
      drawCtx.lineTo(pos.x, pos.y);
      drawCtx.stroke();
      if (drawState.tool === "arrow") {
        drawArrowHead(drawCtx, drawState.startX, drawState.startY, pos.x, pos.y, drawState.width);
      }
    } else if (drawState.tool === "rect") {
      drawCtx.strokeRect(
        drawState.startX,
        drawState.startY,
        pos.x - drawState.startX,
        pos.y - drawState.startY
      );
    } else if (drawState.tool === "ellipse") {
      const cx = (drawState.startX + pos.x) / 2;
      const cy = (drawState.startY + pos.y) / 2;
      const rx = Math.abs(pos.x - drawState.startX) / 2;
      const ry = Math.abs(pos.y - drawState.startY) / 2;
      drawCtx.ellipse(cx, cy, rx, ry, 0, 0, Math.PI * 2);
      drawCtx.stroke();
    }
  });

  function finishStroke(e) {
    if (drawState.tool === "select") {
      if (drawState.selection && drawState.selection.dragging) {
        drawState.selection.dragging = false;
        return;
      }
      if (drawState.selecting && drawState.snapshot) {
        drawState.selecting = false;
        drawCtx.putImageData(drawState.snapshot, 0, 0);
        drawState.snapshot = null;
        if (e) {
          const pos = getCanvasPos(e);
          const rx = Math.min(drawState.startX, pos.x);
          const ry = Math.min(drawState.startY, pos.y);
          const rw = Math.abs(pos.x - drawState.startX);
          const rh = Math.abs(pos.y - drawState.startY);
          liftSelectionRegion(rx, ry, rw, rh);
        }
      }
      return;
    }

    if (!drawState.drawing) return;
    drawState.drawing = false;
    drawState.snapshot = null;
    pushDrawHistory();
  }

  elDrawCanvas.addEventListener("pointerup", finishStroke);
  elDrawCanvas.addEventListener("pointercancel", finishStroke);

  function undoDraw() {
    if (drawState.selection) {
      commitSelection(false);
    }
    if (drawState.historyIdx > 0) {
      drawState.historyIdx--;
      drawCtx.putImageData(drawState.history[drawState.historyIdx], 0, 0);
    }
  }

  function redoDraw() {
    if (drawState.selection) {
      commitSelection(false);
    }
    if (drawState.historyIdx < drawState.history.length - 1) {
      drawState.historyIdx++;
      drawCtx.putImageData(drawState.history[drawState.historyIdx], 0, 0);
    }
  }

  async function deleteSchemaByFilename(filename) {
    if (!confirm("Supprimer définitivement ce schéma du cours et du stockage local ?")) return;
    try {
      await api(`/api/assets/${encodeURIComponent(filename)}`, { method: "DELETE" });
    } catch (_) {
      // Si le fichier n'existait déjà plus sur disque, on nettoie quand même le Markdown
    }

    const escaped = filename.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const regex = new RegExp(`\\n?!\\[[^\\]]*\\]\\(/api/assets/${escaped}(?:\\?[^)]*)?\\)\\n?`, "g");
    elNoteContent.value = elNoteContent.value.replace(regex, "\n").replace(/\n{3,}/g, "\n\n").trimEnd() + "\n";

    closeDrawingModal();
    autoResizeTextarea();
    renderPreview();
    await saveCurrentNote();
    showToast("Schéma supprimé définitivement.");
  }

  async function saveAndInsertDrawing() {
    if (drawState.selection) commitSelection(true);
    const dataUrl = elDrawCanvas.toDataURL("image/png");
    const label = elDrawCaption.value.trim() || "Schéma";
    try {
      if (drawState.editingFilename) {
        const filename = drawState.editingFilename;
        const res = await api(`/api/assets/drawings/${encodeURIComponent(filename)}`, {
          method: "PUT",
          body: JSON.stringify({ data_url: dataUrl, label }),
        });
        const escaped = filename.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
        const regex = new RegExp(`!\\[[^\\]]*\\]\\(/api/assets/${escaped}(?:\\?[^)]*)?\\)`, "g");
        elNoteContent.value = elNoteContent.value.replace(regex, res.markdown);
        assetCacheBuster = Date.now();
        closeDrawingModal();
        autoResizeTextarea();
        renderPreview();
        await saveCurrentNote();
        showToast("Schéma mis à jour !");
        return;
      }

      const res = await api("/api/assets/drawings", {
        method: "POST",
        body: JSON.stringify({ data_url: dataUrl, label }),
      });
      assetCacheBuster = Date.now();
      const ta = elNoteContent;
      const pos = ta.selectionStart ?? ta.value.length;
      const snippet = `\n${res.markdown}\n`;
      ta.setRangeText(snippet, pos, pos, "end");
      closeDrawingModal();
      if (state.viewMode === "edit") {
        document.querySelector('.seg-btn[data-view="split"]')?.click();
      } else {
        autoResizeTextarea();
        renderPreview();
      }
      await saveCurrentNote();
      showToast("Schéma inséré dans la page !");
    } catch (err) {
      showToast(err.message);
    }
  }

  // --- Symbols Palette (Maths / Logique / Informatique) ---
  const SYMBOL_CATALOG = {
    logique: [
      { sym: "∀", latex: "\\forall", name: "pour tout quantificateur universel" },
      { sym: "∃", latex: "\\exists", name: "il existe quantificateur existentiel" },
      { sym: "∄", latex: "\\nexists", name: "il n'existe pas" },
      { sym: "¬", latex: "\\neg", name: "non negation logique" },
      { sym: "∧", latex: "\\land", name: "et logique conjonction and" },
      { sym: "∨", latex: "\\lor", name: "ou logique disjonction or" },
      { sym: "⊕", latex: "\\oplus", name: "ou exclusif xor" },
      { sym: "⇒", latex: "\\Rightarrow", name: "implique implication" },
      { sym: "⇔", latex: "\\Leftrightarrow", name: "equivalent si et seulement si iff" },
      { sym: "⊢", latex: "\\vdash", name: "deduction syntaxique prouve" },
      { sym: "⊨", latex: "\\models", name: "satisfaction semantique modele" },
      { sym: "⊤", latex: "\\top", name: "vrai tautologie top" },
      { sym: "⊥", latex: "\\bot", name: "faux contradiction bottom orthogonal" },
      { sym: "≡", latex: "\\equiv", name: "equivalent congru" },
      { sym: "∴", latex: "\\therefore", name: "donc par consequent" },
      { sym: "∵", latex: "\\because", name: "car parce que" },
    ],
    ensembles: [
      { sym: "∈", latex: "\\in", name: "appartient element" },
      { sym: "∉", latex: "\\notin", name: "n'appartient pas" },
      { sym: "⊂", latex: "\\subset", name: "inclus strictement sous-ensemble" },
      { sym: "⊆", latex: "\\subseteq", name: "inclus ou egal" },
      { sym: "⊄", latex: "\\not\\subset", name: "non inclus" },
      { sym: "∪", latex: "\\cup", name: "union" },
      { sym: "∩", latex: "\\cap", name: "intersection" },
      { sym: "∅", latex: "\\emptyset", name: "ensemble vide" },
      { sym: "∖", latex: "\\setminus", name: "difference prive de" },
      { sym: "×", latex: "\\times", name: "produit cartesien multiplication" },
      { sym: "ℕ", latex: "\\mathbb{N}", name: "entiers naturels N" },
      { sym: "ℤ", latex: "\\mathbb{Z}", name: "entiers relatifs Z" },
      { sym: "ℚ", latex: "\\mathbb{Q}", name: "rationnels Q" },
      { sym: "ℝ", latex: "\\mathbb{R}", name: "reels R" },
      { sym: "ℂ", latex: "\\mathbb{C}", name: "complexes C" },
      { sym: "≤", latex: "\\leq", name: "inferieur ou egal" },
      { sym: "≥", latex: "\\geq", name: "superieur ou egal" },
      { sym: "≠", latex: "\\neq", name: "different non egal" },
      { sym: "≈", latex: "\\approx", name: "environ egal approximation" },
      { sym: "∝", latex: "\\propto", name: "proportionnel" },
    ],
    maths: [
      { sym: "∑", latex: "\\sum_{i=1}^{n}", name: "somme sigma" },
      { sym: "∏", latex: "\\prod_{i=1}^{n}", name: "produit pi" },
      { sym: "∫", latex: "\\int_{a}^{b}", name: "integrale" },
      { sym: "∂", latex: "\\partial", name: "derivee partielle" },
      { sym: "∇", latex: "\\nabla", name: "gradient nabla" },
      { sym: "√", latex: "\\sqrt{x}", name: "racine carree sqrt" },
      { sym: "∞", latex: "\\infty", name: "infini" },
      { sym: "±", latex: "\\pm", name: "plus ou moins" },
      { sym: "·", latex: "\\cdot", name: "point multiplication produit scalaire" },
      { sym: "÷", latex: "\\div", name: "division" },
      { sym: "a/b", latex: "\\frac{a}{b}", name: "fraction" },
      { sym: "lim", latex: "\\lim_{n \\to \\infty}", name: "limite" },
      { sym: "→", latex: "\\to", name: "tend vers fleche droite" },
      { sym: "↦", latex: "\\mapsto", name: "associe fonction mapsto" },
      { sym: "°", latex: "^\\circ", name: "degre" },
      { sym: "′", latex: "'", name: "prime derivee" },
    ],
    grec: [
      { sym: "α", latex: "\\alpha", name: "alpha" },
      { sym: "β", latex: "\\beta", name: "beta" },
      { sym: "γ", latex: "\\gamma", name: "gamma" },
      { sym: "δ", latex: "\\delta", name: "delta minuscule" },
      { sym: "ε", latex: "\\varepsilon", name: "epsilon mot vide" },
      { sym: "ζ", latex: "\\zeta", name: "zeta" },
      { sym: "η", latex: "\\eta", name: "eta" },
      { sym: "θ", latex: "\\theta", name: "theta minuscule" },
      { sym: "λ", latex: "\\lambda", name: "lambda fonction anonyme" },
      { sym: "μ", latex: "\\mu", name: "mu micro" },
      { sym: "π", latex: "\\pi", name: "pi projection" },
      { sym: "ρ", latex: "\\rho", name: "rho renommage" },
      { sym: "σ", latex: "\\sigma", name: "sigma selection ecart-type" },
      { sym: "τ", latex: "\\tau", name: "tau" },
      { sym: "φ", latex: "\\varphi", name: "phi" },
      { sym: "ψ", latex: "\\psi", name: "psi" },
      { sym: "ω", latex: "\\omega", name: "omega minuscule" },
      { sym: "Γ", latex: "\\Gamma", name: "Gamma majuscule" },
      { sym: "Δ", latex: "\\Delta", name: "Delta variation discriminant" },
      { sym: "Θ", latex: "\\Theta", name: "Theta complexite" },
      { sym: "Λ", latex: "\\Lambda", name: "Lambda majuscule" },
      { sym: "Σ", latex: "\\Sigma", name: "Sigma alphabet somme" },
      { sym: "Φ", latex: "\\Phi", name: "Phi majuscule" },
      { sym: "Ω", latex: "\\Omega", name: "Omega complexite ohm" },
    ],
    info: [
      { sym: "O(n)", latex: "O(n)", name: "grand O complexite asymptotique" },
      { sym: "O(log n)", latex: "O(\\log n)", name: "complexite logarithmique" },
      { sym: "O(n log n)", latex: "O(n \\log n)", name: "complexite quasi-lineaire tri" },
      { sym: "Θ(n)", latex: "\\Theta(n)", name: "theta borne exacte complexite" },
      { sym: "Ω(n)", latex: "\\Omega(n)", name: "omega borne inferieure complexite" },
      { sym: "←", latex: "\\leftarrow", name: "affectation assignation fleche gauche" },
      { sym: "→", latex: "\\rightarrow", name: "transition pointeur fleche droite" },
      { sym: "↔", latex: "\\leftrightarrow", name: "double fleche bidirectionnel" },
      { sym: "≪", latex: "\\ll", name: "decalage gauche tres inferieur bitshift" },
      { sym: "≫", latex: "\\gg", name: "decalage droite tres superieur bitshift" },
      { sym: "⌊x⌋", latex: "\\lfloor x \\rfloor", name: "partie entiere inferieure floor" },
      { sym: "⌈x⌉", latex: "\\lceil x \\rceil", name: "partie entiere superieure ceil" },
      { sym: "⋈", latex: "\\bowtie", name: "jointure naturelle sql algebre relationnelle join" },
      { sym: "⟕", latex: "\\mathbin{\\text{⟕}}", name: "jointure gauche left join sql" },
      { sym: "⟖", latex: "\\mathbin{\\text{⟖}}", name: "jointure droite right join sql" },
      { sym: "Σ*", latex: "\\Sigma^*", name: "etoile de kleene langage formel automate" },
      { sym: "∘", latex: "\\circ", name: "composition de fonctions" },
      { sym: "∥", latex: "\\parallel", name: "parallele concurrence" },
      { sym: "≠", latex: "\\neq", name: "different" },
      { sym: "¬", latex: "\\neg", name: "non binaire not" },
    ],
  };

  let activeSymbolCat = "logique";
  let activeSymbolMode = "unicode";

  function renderSymbolsGrid() {
    const query = (elSymbolsSearch.value || "").trim().toLowerCase();
    let items = [];
    if (query) {
      const seen = new Set();
      Object.values(SYMBOL_CATALOG).forEach((list) => {
        list.forEach((item) => {
          const hay = `${item.sym} ${item.latex} ${item.name}`.toLowerCase();
          const key = `${item.sym}|${item.latex}`;
          if (hay.includes(query) && !seen.has(key)) {
            seen.add(key);
            items.push(item);
          }
        });
      });
    } else {
      items = SYMBOL_CATALOG[activeSymbolCat] || [];
    }

    elSymbolsGrid.innerHTML = "";
    if (items.length === 0) {
      elSymbolsGrid.innerHTML = '<span class="helper-text">Aucun symbole trouvé.</span>';
      return;
    }

    items.forEach((item) => {
      const btn = document.createElement("button");
      btn.className = "sym-btn";
      btn.textContent = item.sym;
      btn.title = `${item.name} — ${activeSymbolMode === "latex" ? item.latex : item.sym}`;
      btn.addEventListener("click", () => insertSymbol(item));
      elSymbolsGrid.appendChild(btn);
    });
  }

  function isInsideInlineMath(text, pos) {
    const before = text.slice(0, pos);
    const lineStart = before.lastIndexOf("\n") + 1;
    const lineBefore = before.slice(lineStart);
    const singleDollars = (lineBefore.match(/(?<!\$)\$(?!\$)/g) || []).length;
    return singleDollars % 2 === 1;
  }

  function insertSymbol(item) {
    const ta = elNoteContent;
    const start = ta.selectionStart ?? ta.value.length;
    const end = ta.selectionEnd ?? start;
    let toInsert = item.sym;
    if (activeSymbolMode === "latex") {
      toInsert = isInsideInlineMath(ta.value, start) ? item.latex : `$${item.latex}$`;
    }
    ta.setRangeText(toInsert, start, end, "end");
    ta.focus();
    autoResizeTextarea();
    renderPreview();
    scheduleSave();
  }

  function updateStrokeIndicator() {
    const size = Number(elDrawWidth.value) || 4;
    drawState.width = size;
    elDrawWidthVal.textContent = `${size}px`;
    const dotSize = Math.max(4, Math.min(18, size));
    elDrawWidthDot.style.width = `${dotSize}px`;
    elDrawWidthDot.style.height = `${dotSize}px`;
    elDrawWidthDot.style.background = drawState.color;
  }

  // --- Formatting helpers ---
  function insertMarkdown(type) {
    const ta = elNoteContent;
    const start = ta.selectionStart;
    const end = ta.selectionEnd;
    const selected = ta.value.slice(start, end);
    let replacement = selected;
    if (type === "h2") replacement = `\n## ${selected || "Titre de section"}\n`;
    else if (type === "h3") replacement = `\n### ${selected || "Sous-titre"}\n`;
    else if (type === "bold") replacement = `**${selected || "texte"}**`;
    else if (type === "quote") replacement = `\n> ${selected || "Définition ou remarque"}\n`;
    else if (type === "code") replacement = `\n\`\`\`python\n${selected || "# code"}\n\`\`\`\n`;
    else if (type === "math-inline") replacement = `$${selected || "x^2 + y^2 = z^2"}$`;
    else if (type === "math-block") replacement = `\n$$\n${selected || "\\sum_{i=1}^{n} i = \\frac{n(n+1)}{2}"}\n$$\n`;

    ta.setRangeText(replacement, start, end, "end");
    ta.focus();
    autoResizeTextarea();
    renderPreview();
    scheduleSave();
  }

  // --- Create Note / Subject ---
  async function createNewNotePrompt(preselectedSubject = null) {
    const defaultSubject = preselectedSubject || state.currentNote?.subject || state.subjects[0]?.name || "Général";
    const title = prompt("Titre de la nouvelle page :", "Nouveau cours");
    if (!title || !title.trim()) return;
    const subject = preselectedSubject || prompt("Matière :", defaultSubject);
    if (!subject || !subject.trim()) return;

    const note = await api("/api/notes", {
      method: "POST",
      body: JSON.stringify({
        title: title.trim(),
        subject: subject.trim(),
        content: "",
        kind: "cours",
      }),
    });
    await refreshAll(note.id);
    showToast("Page créée.");
  }

  // --- Persistent Settings (Backend data/settings.json) ---
  let settingsTimer = null;
  let settingsLoaded = false;

  function collectSettings() {
    return {
      theme: document.documentElement.getAttribute("data-theme") === "dark" ? "dark" : "light",
      view_mode: state.viewMode,
      sidebar_collapsed: elSidebar.classList.contains("collapsed"),
      collapsed_subjects: Array.from(state.collapsedSubjects),
      last_note_id: state.currentNote ? state.currentNote.id : null,
      grammar_lang: elGrammarLang.value === "en" ? "en" : "fr",
      symbol_mode: activeSymbolMode === "latex" ? "latex" : "unicode",
      symbol_cat: activeSymbolCat,
      ai_detail: $("ai-detail").value || "standard",
      ai_level: $("ai-level").value.trim() || "BUT / Licence",
      ai_strict_only: $("ai-strict-only").checked,
      convert_fidelity: document.querySelector('input[name="convert-fidelity"]:checked')?.value === "clean" ? "clean" : "exact",
      draw_color: drawState.color,
      draw_width: Number(elDrawWidth.value) || 4,
      draw_grid: elDrawGrid.checked,
    };
  }

  function scheduleSettingsSave() {
    if (!settingsLoaded) return;
    clearTimeout(settingsTimer);
    settingsTimer = setTimeout(async () => {
      try {
        await api("/api/settings", {
          method: "PUT",
          body: JSON.stringify(collectSettings()),
        });
      } catch (_) {}
    }, 250);
  }

  function applyViewMode(mode) {
    state.viewMode = mode;
    document.querySelectorAll(".seg-btn[data-view]").forEach((b) => {
      b.classList.toggle("active", b.dataset.view === mode);
    });
    elEditorPanes.className = `editor-panes mode-${mode}`;
    elPageContainer.classList.toggle("wide", mode === "split");
    autoResizeTextarea();
    if (mode !== "edit") renderPreview();
  }

  async function loadPersistedSettingsAndInit() {
    let s = {};
    try {
      s = await api("/api/settings");
    } catch (_) {}

    applyTheme(s.theme || localStorage.getItem("coursnote-theme") || "light");
    applyGrammarLanguage(s.grammar_lang || localStorage.getItem("coursnote-grammar-lang") || "fr");
    applyViewMode(s.view_mode || "edit");

    if (s.sidebar_collapsed) {
      elSidebar.classList.add("collapsed");
      elBtnShowSidebar.classList.remove("hidden");
    }
    if (Array.isArray(s.collapsed_subjects)) {
      state.collapsedSubjects = new Set(s.collapsed_subjects);
    }

    if (s.symbol_mode === "latex" || s.symbol_mode === "unicode") {
      activeSymbolMode = s.symbol_mode;
      document.querySelectorAll(".sym-mode-btn").forEach((b) => {
        b.classList.toggle("active", b.dataset.mode === activeSymbolMode);
      });
    }
    if (s.symbol_cat && SYMBOL_CATALOG[s.symbol_cat]) {
      activeSymbolCat = s.symbol_cat;
      document.querySelectorAll(".sym-tab").forEach((t) => {
        t.classList.toggle("active", t.dataset.cat === activeSymbolCat);
      });
    }

    if (s.ai_detail) $("ai-detail").value = s.ai_detail;
    if (s.ai_level) $("ai-level").value = s.ai_level;
    if (typeof s.ai_strict_only === "boolean") $("ai-strict-only").checked = s.ai_strict_only;
    if (s.convert_fidelity) {
      const radio = document.querySelector(`input[name="convert-fidelity"][value="${s.convert_fidelity}"]`);
      if (radio) radio.checked = true;
    }

    if (s.draw_color) {
      drawState.color = s.draw_color;
      document.querySelectorAll(".swatch").forEach((b) => {
        b.classList.toggle("active", b.dataset.color === s.draw_color);
      });
    }
    if (s.draw_width) elDrawWidth.value = String(s.draw_width);
    if (typeof s.draw_grid === "boolean") elDrawGrid.checked = s.draw_grid;
    updateStrokeIndicator();

    await refreshAll(s.last_note_id || null);
    settingsLoaded = true;
  }

  // --- Export Actions ---
  async function handleExport(fmt) {
    elExportMenu.classList.add("hidden");
    if (!state.currentNote) return;

    // Sauvegarder les modifications en cours avant d'exporter
    if (state.saveTimer) {
      clearTimeout(state.saveTimer);
      await saveCurrentNote();
    }

    if (fmt === "print") {
      renderPreview();
      window.print();
      return;
    }

    const url = `/api/export/${encodeURI(state.currentNote.id)}?fmt=${encodeURIComponent(fmt)}`;
    const link = document.createElement("a");
    link.href = url;
    link.download = "";
    document.body.appendChild(link);
    link.click();
    link.remove();
    showToast(`Export ${fmt.toUpperCase()} lancé.`);
  }

  // --- Events ---
  $("btn-theme").addEventListener("click", () => {
    const current = document.documentElement.getAttribute("data-theme") || "light";
    applyTheme(current === "light" ? "dark" : "light");
    scheduleSettingsSave();
  });

  $("btn-toggle-sidebar").addEventListener("click", () => {
    elSidebar.classList.add("collapsed");
    elBtnShowSidebar.classList.remove("hidden");
    scheduleSettingsSave();
  });

  elBtnShowSidebar.addEventListener("click", () => {
    elSidebar.classList.remove("collapsed");
    elBtnShowSidebar.classList.add("hidden");
    scheduleSettingsSave();
  });

  // Export menu
  $("btn-export-menu").addEventListener("click", (e) => {
    e.stopPropagation();
    elExportMenu.classList.toggle("hidden");
  });
  document.querySelectorAll(".export-item").forEach((btn) => {
    btn.addEventListener("click", () => handleExport(btn.dataset.export));
  });
  document.addEventListener("click", (e) => {
    if (!elExportWrap.contains(e.target)) {
      elExportMenu.classList.add("hidden");
    }
  });

  $("btn-reindex").addEventListener("click", async () => {
    const res = await api("/api/reindex", { method: "POST" });
    await refreshAll(state.currentNote?.id);
    showToast(`${res.indexed} page(s) synchronisée(s).`);
  });

  $("btn-new-note").addEventListener("click", () => createNewNotePrompt());
  $("btn-empty-new-note").addEventListener("click", () => createNewNotePrompt());

  $("btn-new-subject").addEventListener("click", async () => {
    const name = prompt("Nom de la matière (ex: Algorithmique, Réseaux, Maths) :");
    if (!name || !name.trim()) return;
    await api("/api/subjects", { method: "POST", body: JSON.stringify({ name: name.trim() }) });
    await refreshAll(state.currentNote?.id);
    showToast(`Matière « ${name.trim()} » créée.`);
  });

  elDeleteNoteBtn.addEventListener("click", async () => {
    if (!state.currentNote) return;
    if (!confirm(`Supprimer « ${state.currentNote.title} » ?`)) return;
    const id = state.currentNote.id;
    await api(`/api/notes/${encodeURI(id)}`, { method: "DELETE" });
    state.selectedNoteIds.delete(id);
    state.currentNote = null;
    await refreshAll();
    showToast("Page supprimée.");
  });

  // Editor inputs
  elNoteTitle.addEventListener("input", scheduleSave);
  elNoteSubject.addEventListener("change", saveCurrentNote);
  elNoteKind.addEventListener("change", saveCurrentNote);
  elNoteTags.addEventListener("input", scheduleSave);
  elNoteContent.addEventListener("input", () => {
    autoResizeTextarea();
    renderPreview();
    scheduleSave();
  });

  document.querySelectorAll(".fmt-btn[data-md]").forEach((btn) => {
    btn.addEventListener("click", () => insertMarkdown(btn.dataset.md));
  });

  document.querySelectorAll(".seg-btn[data-view]").forEach((btn) => {
    btn.addEventListener("click", () => {
      applyViewMode(btn.dataset.view);
      scheduleSettingsSave();
    });
  });

  $("btn-explain-selection").addEventListener("click", () => {
    const start = elNoteContent.selectionStart;
    const end = elNoteContent.selectionEnd;
    const selected = elNoteContent.value.slice(start, end).trim();
    if (!selected) {
      showToast("Surlignez d'abord un passage dans le cours.");
      return;
    }
    state.selectedExcerpt = selected;
    state.selectedExcerptSource = state.currentNote?.title || "Cours";
    document.querySelectorAll('input[name="ai-action"]').forEach((cb) => {
      cb.checked = cb.value === "explain";
    });
    openDrawer("courses");
    generatePrompt();
  });

  // Drawer triggers
  $("btn-topbar-prompt").addEventListener("click", () => openDrawer("courses"));
  $("btn-open-prompt-courses").addEventListener("click", () => openDrawer("courses"));
  $("btn-open-convert").addEventListener("click", () => openDrawer("convert"));
  $("btn-empty-convert").addEventListener("click", () => openDrawer("convert"));
  $("btn-close-drawer").addEventListener("click", closeDrawer);
  $("drawer-backdrop").addEventListener("click", closeDrawer);

  document.querySelectorAll(".drawer-tab").forEach((tab) => {
    tab.addEventListener("click", () => {
      switchDrawerTab(tab.dataset.tab);
      if (tab.dataset.tab === "convert") loadConvertPrompt();
    });
  });

  // Multi-course picker events
  elPickerFilter.addEventListener("input", renderCoursePicker);
  $("btn-picker-current").addEventListener("click", () => {
    state.selectedNoteIds.clear();
    if (state.currentNote) state.selectedNoteIds.add(state.currentNote.id);
    renderCoursePicker();
  });
  $("btn-picker-clear").addEventListener("click", () => {
    state.selectedNoteIds.clear();
    renderCoursePicker();
  });
  $("btn-clear-excerpt").addEventListener("click", () => {
    state.selectedExcerpt = "";
    state.selectedExcerptSource = "";
    renderCoursePicker();
  });

  $("btn-generate-prompt").addEventListener("click", generatePrompt);
  $("btn-copy-prompt").addEventListener("click", async () => {
    if (!elGeneratedPrompt.value.trim()) await generatePrompt();
    if (elGeneratedPrompt.value.trim()) {
      await copyText(elGeneratedPrompt.value, "Prompt copié pour Gemini.");
    }
  });

  // Convert PDF / DOCX tab events
  document.querySelectorAll('input[name="convert-fidelity"]').forEach((r) => {
    r.addEventListener("change", loadConvertPrompt);
  });
  elConvertExtra.addEventListener("input", () => {
    clearTimeout(state.convertTimer);
    state.convertTimer = setTimeout(loadConvertPrompt, 250);
  });
  $("btn-copy-convert-prompt").addEventListener("click", () => {
    copyText(elConvertPromptOutput.value, "Prompt de conversion copié !");
  });
  $("btn-save-converted-note").addEventListener("click", async () => {
    const content = elConvertNoteContent.value.trim();
    if (!content) {
      showToast("Collez d'abord le Markdown renvoyé par Gemini.");
      return;
    }
    const title = elConvertNoteTitle.value.trim() || "Cours converti";
    const subject = elConvertNoteSubject.value || "Général";
    try {
      const note = await api("/api/notes", {
        method: "POST",
        body: JSON.stringify({ title, subject, content, kind: "cours" }),
      });
      elConvertNoteTitle.value = "";
      elConvertNoteContent.value = "";
      closeDrawer();
      await refreshAll(note.id);
      showToast("Cours créé depuis le Markdown !");
    } catch (err) {
      showToast(err.message);
    }
  });

  // Import tab events
  $("btn-import-revision").addEventListener("click", () => handleImport("auto_revision"));
  $("btn-import-note").addEventListener("click", () => handleImport("new_note"));
  $("btn-import-insert").addEventListener("click", () => {
    const raw = elImportRaw.value.trim();
    if (!raw || !state.currentNote) {
      showToast("Ouvrez une page et collez la réponse d'abord.");
      return;
    }
    elNoteContent.value = `${elNoteContent.value.trimEnd()}\n\n---\n\n${raw}\n`;
    elImportRaw.value = "";
    closeDrawer();
    autoResizeTextarea();
    renderPreview();
    saveCurrentNote();
    showToast("Contenu inséré dans la page.");
  });

  // Search (FTS5)
  elSearchInput.addEventListener("input", () => {
    clearTimeout(state.searchTimer);
    const q = elSearchInput.value.trim();
    if (!q) {
      elSearchResults.classList.add("hidden");
      return;
    }
    state.searchTimer = setTimeout(async () => {
      try {
        const results = await api(`/api/search?q=${encodeURIComponent(q)}`);
        elSearchResults.innerHTML = "";
        if (results.length === 0) {
          elSearchResults.innerHTML = '<div class="search-item" style="color:var(--text-muted)">Aucun résultat</div>';
        } else {
          results.forEach((r) => {
            const div = document.createElement("div");
            div.className = "search-item";
            div.innerHTML = `
              <div class="search-item-title">${escapeHtml(r.title)}</div>
              <div class="search-item-meta">${escapeHtml(r.subject)}</div>
              <div class="search-item-snippet">${r.snippet}</div>
            `;
            div.addEventListener("click", () => {
              elSearchResults.classList.add("hidden");
              elSearchInput.value = "";
              openNote(r.id);
            });
            elSearchResults.appendChild(div);
          });
        }
        elSearchResults.classList.remove("hidden");
      } catch (_) {}
    }, 180);
  });

  // Revisions Modal
  $("btn-open-revisions").addEventListener("click", () => openRevisionsModal());
  $("btn-close-modal").addEventListener("click", closeRevisionsModal);
  $("modal-backdrop").addEventListener("click", closeRevisionsModal);

  // Grammar Checker Events
  elGrammarLang.addEventListener("change", () => {
    applyGrammarLanguage(elGrammarLang.value);
    scheduleSettingsSave();
  });
  $("btn-check-grammar").addEventListener("click", runGrammarCheck);
  $("btn-close-grammar").addEventListener("click", () => elGrammarPanel.classList.add("hidden"));
  elGrammarApplyAll.addEventListener("click", applyAllGrammarFixes);

  // Prompt & Convert settings persistence
  $("ai-detail").addEventListener("change", scheduleSettingsSave);
  $("ai-level").addEventListener("change", scheduleSettingsSave);
  $("ai-strict-only").addEventListener("change", scheduleSettingsSave);
  document.querySelectorAll('input[name="convert-fidelity"]').forEach((r) => {
    r.addEventListener("change", scheduleSettingsSave);
  });

  // Drawing Modal Events
  $("btn-open-drawing").addEventListener("click", () => openDrawingModal(null));
  $("btn-close-drawing").addEventListener("click", closeDrawingModal);
  $("btn-cancel-drawing").addEventListener("click", closeDrawingModal);
  $("drawing-backdrop").addEventListener("click", closeDrawingModal);
  $("btn-insert-drawing").addEventListener("click", saveAndInsertDrawing);
  elBtnDeleteDrawing.addEventListener("click", () => {
    if (drawState.editingFilename) deleteSchemaByFilename(drawState.editingFilename);
  });
  $("btn-draw-undo").addEventListener("click", undoDraw);
  $("btn-draw-redo").addEventListener("click", redoDraw);
  $("btn-draw-clear").addEventListener("click", resetDrawingCanvas);
  elDrawWidth.addEventListener("input", () => {
    updateStrokeIndicator();
    scheduleSettingsSave();
  });
  elDrawGrid.addEventListener("change", () => {
    scheduleSettingsSave();
    if (drawState.historyIdx === 0) resetDrawingCanvas();
    else showToast("La grille s'appliquera après « Effacer ».");
  });
  document.querySelectorAll(".draw-tool").forEach((btn) => {
    btn.addEventListener("click", () => {
      if (drawState.selection) commitSelection(true);
      document.querySelectorAll(".draw-tool").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      drawState.tool = btn.dataset.tool;
      elDrawCanvas.style.cursor = drawState.tool === "select" ? "default" : "crosshair";
    });
  });
  document.querySelectorAll(".swatch").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".swatch").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      drawState.color = btn.dataset.color;
      updateStrokeIndicator();
      scheduleSettingsSave();
    });
  });

  // Symbols Palette Events
  $("btn-open-symbols").addEventListener("click", () => {
    elSymbolsPanel.classList.toggle("hidden");
    if (!elSymbolsPanel.classList.contains("hidden")) {
      renderSymbolsGrid();
    }
  });
  $("btn-close-symbols").addEventListener("click", () => elSymbolsPanel.classList.add("hidden"));
  elSymbolsSearch.addEventListener("input", renderSymbolsGrid);
  document.querySelectorAll(".sym-tab").forEach((tab) => {
    btn_tab_click(tab);
  });
  function btn_tab_click(tab) {
    tab.addEventListener("click", () => {
      document.querySelectorAll(".sym-tab").forEach((t) => t.classList.remove("active"));
      tab.classList.add("active");
      activeSymbolCat = tab.dataset.cat;
      elSymbolsSearch.value = "";
      renderSymbolsGrid();
      scheduleSettingsSave();
    });
  }
  document.querySelectorAll(".sym-mode-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".sym-mode-btn").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      activeSymbolMode = btn.dataset.mode;
      renderSymbolsGrid();
      scheduleSettingsSave();
    });
  });

  updateStrokeIndicator();

  // Keyboard shortcuts
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      if (!elDrawingModal.classList.contains("hidden")) {
        if (drawState.selection) commitSelection(true);
        else closeDrawingModal();
      }
      if (!elDrawer.classList.contains("hidden")) closeDrawer();
      if (!elModal.classList.contains("hidden")) closeRevisionsModal();
    }
    if (!elDrawingModal.classList.contains("hidden") && drawState.selection) {
      if (e.key === "Delete" || e.key === "Backspace") {
        if (document.activeElement !== elDrawCaption) {
          e.preventDefault();
          deleteActiveSelection();
        }
      } else if (e.key === "Enter") {
        if (document.activeElement !== elDrawCaption) {
          e.preventDefault();
          commitSelection(true);
        }
      }
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z" && !elDrawingModal.classList.contains("hidden")) {
      e.preventDefault();
      if (e.shiftKey) redoDraw();
      else undoDraw();
    }
  });

  // Init
  loadPersistedSettingsAndInit();
})();
