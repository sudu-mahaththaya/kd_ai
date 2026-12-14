#!/usr/bin/env bash
# kd_ai installer: builds kd_ai and installs it to ~/.local/bin (or $KD_AI_INSTALL_DIR),
# creates ~/.kd_ai/keys.env if missing, binds providers whose keys exist, and checks them.
set -euo pipefail

cd "$(dirname "$0")"
INSTALL_DIR="${KD_AI_INSTALL_DIR:-$HOME/.local/bin}"
DO_CHECK=1
DO_GUI=0
for arg in "$@"; do
  case "$arg" in
    --no-check) DO_CHECK=0 ;;
    --gui) DO_GUI=1 ;;
    --uninstall)
      rm -f "$INSTALL_DIR/kd_ai" "$INSTALL_DIR/kd_free_ai"
      echo "removed $INSTALL_DIR/kd_ai (keys in ~/.kd_ai/keys.env kept)"
      exit 0 ;;
    -h|--help) sed -n '2,7p' "$0"; exit 0 ;;
    *) echo "unknown option: $arg (try --help)" >&2; exit 2 ;;
  esac
done

for dep in cargo jq curl; do
  command -v "$dep" >/dev/null 2>&1 || { echo "error: '$dep' not found in PATH" >&2; exit 1; }
done

if [ -x target/release/kd_ai ] && [ ! -f Cargo.toml ]; then
  BIN=target/release/kd_ai
else
  echo "building kd_ai (release)..."
  cargo build --release
  BIN=target/release/kd_ai
fi

mkdir -p "$INSTALL_DIR" "$HOME/.kd_ai"
chmod 700 "$HOME/.kd_ai" || true
install -m 0755 "$BIN" "$INSTALL_DIR/kd_ai"
echo "installed: $INSTALL_DIR/kd_ai"

if [ ! -f "$HOME/.kd_ai/keys.env" ]; then
  cp keys.env.example "$HOME/.kd_ai/keys.env" 2>/dev/null || touch "$HOME/.kd_ai/keys.env"
  echo "created $HOME/.kd_ai/keys.env — paste your API keys there (one KEY=value per line)"
fi
chmod 600 "$HOME/.kd_ai/keys.env" || true

export PATH="$INSTALL_DIR:$PATH"
if grep -qE '^[A-Z_]+=..+' "$HOME/.kd_ai/keys.env" 2>/dev/null; then
  echo "binding providers with stored keys..."
  kd_ai setup || true
  if [ "$DO_CHECK" = 1 ]; then
    echo "checking providers..."
    kd_ai check || echo "warning: some providers failed — run 'kd_ai doctor' for details"
  fi
else
  echo "no API keys yet: edit ~/.kd_ai/keys.env, then run: kd_ai setup"
fi

if [ "$DO_GUI" = 1 ]; then
  echo "building kd Free AI GUI (egui)..."
  if (cd gui && cargo build --release); then
    install -m 0755 gui/target/release/kd_free_ai "$INSTALL_DIR/kd_free_ai"
    mkdir -p "$HOME/.local/share/applications"
    {
      echo "[Desktop Entry]"
      echo "Type=Application"
      echo "Name=kd Free AI"
      echo "Comment=Manage free AI provider keys, models and limits for OpenCode"
      echo "Exec=$INSTALL_DIR/kd_free_ai"
      echo "Terminal=false"
      echo "Categories=Development;Utility;"
    } > "$HOME/.local/share/applications/kd_free_ai.desktop"
    update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
    echo "installed GUI: $INSTALL_DIR/kd_free_ai (app menu: 'kd Free AI')"
  else
    echo "warning: GUI build failed (needs X11/Wayland + GL libraries)" >&2
  fi
fi

echo
echo "done. usage:"
echo "  kd_ai            # menu"
echo "  kd_ai use        # pick provider/model (arrow keys)"
echo "  kd_ai doctor     # diagnose"
echo "  kd_ai gui        # kd Free AI desktop app (with --gui)"
echo "note: start OpenCode with keys in its environment:"
echo "  set -a; source ~/.kd_ai/keys.env; set +a; opencode"
