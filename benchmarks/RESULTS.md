# Benchmark complet — Python/FastAPI/JS vs Rust + Slint

Jeu de données identique : **200 notes Markdown** réparties dans **10 matières** (accents français, formules LaTeX, blocs de code Python, schéma PNG embarqué). Chaque mesure correspond à la **médiane de 3 exécutions**. 

## 1. Performances d'exécution & Mémoire

| Métrique | Python (FastAPI + SQLite + JS) | Rust + Slint (`cahier_core`) | Gain (Rust vs Python) |
|---|---:|---:|---:|
| Démarrage + réindexation FTS5 (200 notes) | 145.47 ms | 14.52 ms | **10.0× plus rapide** |
| Recherche FTS5 (moyenne sur 100 req.) | 0.38 ms | 0.22 ms | **1.7× plus rapide** |
| Recherche FTS5 (p95 sur 100 req.) | 0.46 ms | 0.26 ms | **1.8× plus rapide** |
| Cycle CRUD complet (50 notes) | 155.73 ms | 48.72 ms | **3.2× plus rapide** |
| Génération Prompt multi-cours (100×10) | 1.58 ms | 0.33 ms | **4.8× plus rapide** |
| Export complet (PDF+DOCX+HTML+MD+TXT) | 64.51 ms | 0.84 ms | **76.8× plus rapide** |
| Mémoire Peak RSS (processus) | 106.18 Mo | 8.50 Mo | **12.5× moins de RAM** |

## 2. Empreinte disque & Déploiement

| Critère | Stack Python/JS (`.venv` + `backend` + `frontend`) | Stack Rust + Slint (`cahier-rust` release) |
|---|---:|---:|
| Taille totale déployable | **138.0 Mo** | **42.2 Mo** (binaire unique autonome) |
| Binaire CLI / cœur sans GUI (`cahier-bench`) | — | **6.5 Mo** |

## 3. Chaîne de compilation Rust (`mold` + `sccache`)

- **Linker** : `mold 3.0.0` via `clang` (`-C link-arg=-fuse-ld=mold` dans `rust-app/.cargo/config.toml`)
- **Cache de compilation** : `sccache 0.10.0` (`SCCACHE_SERVER_UDS=/tmp/sccache.sock`)
- **Build `--release` complet à froid (180+ crates incl. Slint 1.9 + SQLite bundled)** : `2m 57s`
- **Build `--release` incrémental après modification de `src/main.rs`** : `19.82s`
- **Tests unitaires `cahier_core`** : `10 passed` en `0.02s` (vs `9 passed` en `0.73s` sous `pytest`)

## 4. Tailles des exports générés (même note + schéma PNG)

| Format | Python (`fpdf2` / `python-docx`) | Rust (`cahier_core::exporter`) |
|---|---:|---:|
| `PDF` | 28117 octets | 1703 octets |
| `DOCX` | 37374 octets | 2961 octets |
| `HTML` | 2301 octets | 2301 octets |
| `MD` | 351 octets | 351 octets |
| `TXT` | 368 octets | 368 octets |
