#!/bin/bash
# Startet die aktuelle Version (tauri dev) im Vordergrund. Beenden mit Ctrl+C.

cd "$(dirname "$0")" || exit 1
PROJECT="$PWD"
PORT=1420
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"

# rustup ohne installierte Toolchain -> Homebrew-Rust bevorzugen
if command -v rustup >/dev/null && ! rustup toolchain list 2>/dev/null | grep -qv "no installed toolchains"; then
  for dir in /opt/homebrew/opt/rust/bin /usr/local/opt/rust/bin; do
    [ -x "$dir/cargo" ] && { export PATH="$dir:$PATH"; break; }
  done
fi
cargo --version >/dev/null 2>&1 || { echo "Kein funktionierendes cargo gefunden."; read -r -p "Enter zum Schließen …"; exit 1; }

kill_leftovers() {
  local pids
  pids=$(lsof -ti tcp:$PORT -sTCP:LISTEN 2>/dev/null)
  [ -n "$pids" ] && kill -TERM $pids 2>/dev/null
  pkill -TERM -f "$PROJECT/src-tauri/target/debug/" 2>/dev/null
  sleep 1
  pids=$(lsof -ti tcp:$PORT -sTCP:LISTEN 2>/dev/null)
  [ -n "$pids" ] && kill -KILL $pids 2>/dev/null
  pkill -KILL -f "$PROJECT/src-tauri/target/debug/" 2>/dev/null
}

cleanup() {
  trap - INT TERM EXIT
  echo
  echo "Page Reader wird beendet …"
  pkill -TERM -P $$ 2>/dev/null
  kill_leftovers
  echo "Beendet."
  exit 0
}

# Alte Instanzen (z. B. aus dem Hintergrund-Starter) beenden, sonst ist Port $PORT belegt
if lsof -ti tcp:$PORT -sTCP:LISTEN >/dev/null 2>&1 || pgrep -f "$PROJECT/src-tauri/target/debug/" >/dev/null; then
  echo "Laufende Instanz gefunden – wird beendet …"
  kill_leftovers
fi

# Abhängigkeiten installieren, falls fehlend oder package-lock.json neuer
if [ ! -x node_modules/.bin/tauri ] || [ package-lock.json -nt node_modules/.package-lock.json ]; then
  echo "npm install …"
  npm install || { echo "npm install fehlgeschlagen."; read -r -p "Enter zum Schließen …"; exit 1; }
fi

trap cleanup INT TERM EXIT

VERSION=$(node -p "require('./package.json').version" 2>/dev/null)
echo "Page Reader v$VERSION startet (tauri dev, $(cargo --version)). Beenden mit Ctrl+C."
echo
npm run tauri dev
