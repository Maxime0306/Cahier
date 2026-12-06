#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_SRC="$ROOT_DIR/rust-app/target/release/cahier-rust"
ICON_SRC="$ROOT_DIR/rust-app/assets/cahier.svg"

if [[ ! -x "$BIN_SRC" ]]; then
  echo "Binaire introuvable : $BIN_SRC"
  echo "Compilez d'abord avec : cd rust-app && cargo build --release --bin cahier-rust"
  exit 1
fi

BIN_DIR="$HOME/.local/bin"
APP_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/scalable/apps"

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"
cp "$BIN_SRC" "$BIN_DIR/cahier"
chmod +x "$BIN_DIR/cahier"
cp "$ICON_SRC" "$ICON_DIR/cahier.svg"

PATH_LINE=""
if [[ -d "$ROOT_DIR/data" ]]; then
  PATH_LINE="Path=$ROOT_DIR"
fi

cat > "$APP_DIR/cahier.desktop" <<EOF
[Desktop Entry]
Name=Cahier
Comment=Notes de cours locales, Markdown, LaTeX, schémas et révisions SM-2
Exec=$BIN_DIR/cahier
$PATH_LINE
Icon=cahier
Terminal=false
Type=Application
Categories=Education;Office;Utility;
Keywords=notes;cours;markdown;latex;flashcards;
StartupNotify=true
EOF

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" || true
fi

echo "Cahier installé !"
echo "- Binaire : $BIN_DIR/cahier"
echo "- Lanceur : $APP_DIR/cahier.desktop"
echo "Vous pouvez maintenant lancer Cahier directement depuis votre menu d'applications."
