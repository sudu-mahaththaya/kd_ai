#!/usr/bin/env bash
# kd_ai easy installer — builds kd_ai + the kd Free AI GUI, installs both
# to ~/.local/bin (or $KD_AI_INSTALL_DIR), creates ~/.kd_ai/keys.env if
# missing, binds free providers whose keys exist, syncs their models into
# OpenCode, and checks them. One command does everything:
#   ./install.sh            easy install: CLI + GUI + setup (recommended)
#   ./install.sh --no-gui   CLI only, no desktop app
#   ./install.sh --update   git pull + rebuild + reinstall
set -euo pipefail

cd "$(dirname "$0")"
INSTALL_DIR="${KD_AI_INSTALL_DIR:-$HOME/.local/bin}"
DO_CHECK=1
DO_GUI=1
DO_UPDATE=0
for arg in "$@"; do
  case "$arg" in
    --no-check) DO_CHECK=0 ;;
    --gui) DO_GUI=1 ;;
    --no-gui) DO_GUI=0 ;;
    --update) DO_UPDATE=1 ;;
    --uninstall)
      rm -f "$INSTALL_DIR/kd_ai" "$INSTALL_DIR/kd_free_ai"
      echo "removed $INSTALL_DIR/kd_ai (keys in ~/.kd_ai/keys.env kept)"
      exit 0 ;;
    -h|--help) sed -n '2,8p' "$0"; exit 0 ;;
    *) echo "unknown option: $arg (try --help)" >&2; exit 2 ;;
  esac
done

if [ "$DO_UPDATE" = 1 ] && command -v git >/dev/null 2>&1 && git -C . rev-parse --git-dir >/dev/null 2>&1; then
  if [ -n "$(git status --porcelain)" ]; then
    echo "error: working tree has uncommitted changes; commit or stash them before --update" >&2
    exit 1
  fi
  echo "updating from git..."
  git pull --ff-only || exit 1
fi
for dep in cargo jq curl; do
  if ! command -v "$dep" >/dev/null 2>&1; then
    echo "error: '$dep' not found in PATH" >&2
    case "$dep" in
      cargo) echo "  install Rust: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh" >&2 ;;
      jq) echo "  install jq:   sudo pacman -S jq   |   sudo apt install jq   |   brew install jq" >&2 ;;
      curl) echo "  install curl: sudo pacman -S curl |   sudo apt install curl |   brew install curl" >&2 ;;
    esac
    exit 1
  fi
done
if ! command -v opencode >/dev/null 2>&1; then
  echo "warning: 'opencode' not found in PATH — install it from https://opencode.ai"
  echo "         (kd_ai setup still writes the OpenCode config; models appear once opencode exists)"
fi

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

# install metadata (used by `kd_ai update`)
mkdir -p "$HOME/.kd_ai"
VER="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
GUI_JSON=false; [ -x "$INSTALL_DIR/kd_free_ai" ] && GUI_JSON=true
printf '{"repo_dir":"%s","version":"%s","gui":%s,"install_dir":"%s"}\n' "$PWD" "$VER" "$GUI_JSON" "$INSTALL_DIR" > "$HOME/.kd_ai/install.json"
chmod 600 "$HOME/.kd_ai/install.json" 2>/dev/null || true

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
  echo "no API keys yet — easy start:"
  echo "  1. kd_ai guide            # free signup links + steps per provider"
  echo "  2. paste keys into ~/.kd_ai/keys.env   (or open the GUI: kd_ai gui)"
  echo "  3. kd_ai easy             # binds providers + syncs models into OpenCode"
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
echo "✓ all done — you're ready:"
echo "  kd_ai            # dashboard menu (easy setup / pick model / add provider)"
echo "  kd_ai easy       # re-run easy setup anytime (bind + sync models + check)"
echo "  kd_ai gui        # desktop app (or launch 'kd Free AI' from the app menu)"
echo "  opencode         # start OpenCode, press /models, pick any free model"
echo "  kd_ai doctor     # if anything looks off, this tells you exactly what"
