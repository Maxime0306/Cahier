# Cahier

**Cahier** est une application locale de prise de notes de cours (Markdown, LaTeX, coloration syntaxique, schémas vectoriels/PNG, mémos vocaux, répétition espacée SM-2 façon Anki et Atelier Prompt Gemini) disponible en **deux versions strictement synchronisées** sur le même dossier `data/` :

- **Application native Rust (`rust-app/`, Slint)** : binaire autonome rapide pour Windows et Linux, sans navigateur ni serveur.
- **Application Web (`frontend/` + `backend/`, FastAPI)** : interface identique accessible en local (partageant exactement la même base de données `data/` que l'app Rust) **et** accessible depuis n'importe quelle machine via **GitHub Pages**.

---

## 1. Utiliser la version Web en ligne (depuis n'importe quelle machine)

Sans rien installer sur un PC Windows, macOS, Linux ou tablette :

> **Lien d'accès GitHub Pages :**
> `https://maxime0306.github.io/Cahier/`

### Comment ça marche ?
- **Autonome dans le navigateur (`IndexedDB`)** : lorsque vous ouvrez le lien GitHub Pages, l'application détecte automatiquement l'absence de serveur local et stocke vos cours, schémas, mémos vocaux et decks de révision directement dans votre navigateur.
- **Passer vos cours entre votre PC local et le Web en ligne** :
  - **Via archive `.zip`** : cliquez sur **Sauvegarde → Exporter .zip** (dans l'app Rust ou Web locale) puis **Importer .zip** sur la version en ligne (format 100 % identique à `data/`).
  - **Via dépôt GitHub privé** : dans **Sauvegarde → Synchronisation GitHub privée**, renseignez votre pseudo, un dépôt privé dédié à vos cours et un token personnel (PAT) — vos cours sont synchronisés directement depuis votre navigateur.

---

## 2. Télécharger l'application native Rust (Windows & Linux)

### Téléchargement direct (sans compiler)
Rendez-vous sur la page **[Releases GitHub](https://github.com/Maxime0306/Cahier/releases/latest)** et téléchargez l'archive de votre système :

| Système | Fichier à télécharger | Installation / Lancement |
| :--- | :--- | :--- |
| **Windows (64-bit)** | `Cahier-Windows-x86_64.zip` | Dézippez puis double-cliquez sur `Cahier.exe`. *(Au 1er lancement, SmartScreen peut s'afficher : cliquez sur **Informations complémentaires → Exécuter quand même**.)* |
| **Linux (x86_64)** | `Cahier-Linux-x86_64.tar.gz` | Décompressez puis lancez `./install.sh` (ajoute **Cahier** à votre menu d'applications) ou `./cahier`. |

### Compiler depuis les sources (développeurs)
Prérequis : [Rust (`cargo`)](https://rustup.rs/). Sous Linux (Arch / Debian / Ubuntu), installez les bibliothèques graphiques (`fontconfig`, `libxkbcommon`, `libxcb`, `gtk3`).

```bash
cd rust-app
cargo build --release --bin cahier-rust
```

Pour installer le raccourci dans le menu d'applications Linux (pointant vers le dossier `data/` du dépôt) :

```bash
./scripts/install-linux-desktop.sh
```

---

## 3. Lancer la version Web en local (même base de données que Rust)

En mode local, la version Web lit et écrit directement dans le **même dossier `data/`** (`notes/`, `assets/`, `trash/`, `index.db` SQLite WAL et `settings.json`) que l'application native Rust : toute modification dans l'une apparaît immédiatement dans l'autre.

### Linux / macOS
```bash
./run.sh
```
Puis ouvrez **http://127.0.0.1:8000** dans votre navigateur. *(Le script crée automatiquement `.venv` et installe `requirements.txt` au premier lancement.)*

### Windows (PowerShell)
```powershell
python -m venv .venv
.\.venv\Scripts\Activate.ps1
pip install -r requirements.txt
uvicorn backend.main:app --host 127.0.0.1 --port 8000
```
Puis ouvrez **http://127.0.0.1:8000**.

> **Astuce :** définissez la variable d'environnement `COURSNOTE_DATA_DIR=/chemin/vers/data` si vous souhaitez pointer vers un autre dossier de cours.

---

## 4. Fonctionnalités incluses (Rust & Web)

- **Design Apple HIG** : 3 thèmes macOS (**Clair**, **Sombre**, **Couleur**), mode **Dyslexie**, **Haut contraste**, taille de police et largeur de lecture personnalisables.
- **Éditeur & Aperçu Markdown avancé** : formules **LaTeX** (blocs `$$...$$` multilignes, matrices, systèmes), coloration syntaxique (`syntect` en Rust / `highlight.js` en Web), **tableaux**, **Callouts** (`[!NOTE]`, `[!IMPORTANT]`, `[!ATTENTION]`, `[!THÉORÈME]`), **cases à cocher interactives**, **liens `[[...]]` & rétroliens**, **tags cliquables**, **5 modèles (templates)**.
- **Schémas & Médias** : tableau de dessin intégré (PNG & SVG, zoom, gomme préservant la grille), collage/glisser-déposer d'images (`Ctrl+V`), **mémos vocaux** horodatés.
- **Productivité** : onglets multiples, favoris, recherche plein texte **SQLite FTS5** (`Ctrl+K`), rechercher/remplacer (`Ctrl+F` / `Ctrl+H`), mode Focus + **Pomodoro** (25/5 min), **corbeille locale 30 jours**.
- **Révisions & Atelier Gemini** : flashcards et QCM avec répétition espacée **SM-2**, statistiques de progression par matière, export **Anki** (`.apkg` & `.csv`), export **PDF / DOCX / HTML / MD / TXT** + **Polycopié** de matière complète, génération de prompts Gemini et conversion PDF/DOCX locale.

---

## 5. Administration GitHub (Pages & Releases)

- **Activer la version Web en ligne (GitHub Pages)** :
  Dans votre dépôt GitHub, allez dans **Settings → Pages → Build and deployment → Source** et sélectionnez **GitHub Actions**. Le workflow [`.github/workflows/pages.yml`](.github/workflows/pages.yml) déploiera automatiquement `frontend/` sur `https://maxime0306.github.io/Cahier/`.
  *(Note : sur GitHub Free, GitHub Pages nécessite que le dépôt soit public — ou utilisez la visibilité privée avec GitHub Pro.)*
- **Publier une nouvelle version Windows & Linux** :
  ```bash
  git tag v1.0.0
  git push origin v1.0.0
  ```
  Le workflow [`.github/workflows/release.yml`](.github/workflows/release.yml) compile et attache automatiquement `Cahier-Windows-x86_64.zip` et `Cahier-Linux-x86_64.tar.gz` dans **Releases**.
