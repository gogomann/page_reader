#!/bin/bash
# Baut klickbare Versionen von Page Reader:
#   macOS:   Page Reader.app + .dmg   (Apple Silicon)
#   Windows: Setup-EXE (NSIS) + portable EXE (x64)
# Ergebnis: release/<version>/mac  und  release/<version>/windows
# Ältere Builds derselben Version wandern nach release/_old/.

cd "$(dirname "$0")" || exit 1
PROJECT="$PWD"
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/opt/homebrew/opt/llvm/bin:/usr/local/bin:$PATH"
# makensis stürzt ohne UTF-8-Locale mit std::bad_alloc ab
export LANG="${LANG:-en_US.UTF-8}" LC_ALL="${LC_ALL:-en_US.UTF-8}"

pause() { [ -t 0 ] && read -r -p "Enter zum Schließen …"; }
fail() { echo; echo "FEHLER: $1"; pause; exit 1; }

VERSION=$(node -p "require('./package.json').version" 2>/dev/null) || fail "package.json nicht lesbar"
NAME="Page Reader"
OUT="$PROJECT/release/$VERSION"
WIN_TARGET="x86_64-pc-windows-msvc"

# --- Rust-Toolchain (rustup stable, ohne den Default zu ändern) ---------------
command -v rustup >/dev/null || fail "rustup nicht gefunden"
if ! rustup toolchain list 2>/dev/null | grep -q '^stable'; then
  echo "rustup stable wird installiert …"
  rustup toolchain install stable --profile minimal --target "$WIN_TARGET" || fail "rustup stable"
fi
rustup target list --installed --toolchain stable | grep -q "$WIN_TARGET" \
  || rustup target add --toolchain stable "$WIN_TARGET" || fail "Windows-Target"
export RUSTUP_TOOLCHAIN=stable
echo "Toolchain: $(cargo --version)"

# --- Node-Abhängigkeiten -------------------------------------------------------
if [ ! -x node_modules/.bin/tauri ] || [ package-lock.json -nt node_modules/.package-lock.json ]; then
  npm install || fail "npm install"
fi

# --- Vorherigen Build derselben Version beiseitelegen ---------------------------
if [ -d "$OUT" ]; then
  mkdir -p "$PROJECT/release/_old"
  mv "$OUT" "$PROJECT/release/_old/$VERSION-$(date +%Y%m%d-%H%M%S)"
fi
mkdir -p "$OUT/mac" "$OUT/windows"

# --- macOS ---------------------------------------------------------------------
echo; echo "== macOS-Build v$VERSION =="
npm run tauri build -- --bundles app --ci || fail "macOS-Build"
APP="src-tauri/target/release/bundle/macos/$NAME.app"
[ -d "$APP" ] || fail "$APP fehlt"
ditto "$APP" "$OUT/mac/$NAME.app"

STAGE=$(mktemp -d)
ditto "$APP" "$STAGE/$NAME.app"
ln -s /Applications "$STAGE/Programme"
hdiutil create -quiet -volname "$NAME $VERSION" -srcfolder "$STAGE" -ov -format UDZO \
  "$OUT/mac/${NAME}_${VERSION}_arm64.dmg" || fail "DMG"

# --- Windows -------------------------------------------------------------------
echo; echo "== Windows-Build v$VERSION =="
npm run build:windows || fail "Windows-Build"
WIN_REL="src-tauri/target/$WIN_TARGET/release"
SETUP="$WIN_REL/bundle/nsis/${NAME}_${VERSION}_x64-setup.exe"
[ -f "$SETUP" ] || fail "$SETUP fehlt"
cp "$SETUP" "$OUT/windows/"
cp "$WIN_REL/page-reader.exe" "$OUT/windows/${NAME}_${VERSION}_portable.exe"

cat > "$OUT/LIESMICH.txt" <<EOF
$NAME $VERSION

macOS (Apple Silicon)
  mac/$NAME.app                      -> Doppelklick startet die App
  mac/${NAME}_${VERSION}_arm64.dmg   -> zum Weitergeben; öffnen, App in "Programme" ziehen
  Auf fremden Macs beim ersten Start: Rechtsklick auf die App -> "Öffnen"
  (die App ist nicht von Apple notarisiert).

Windows 10/11 (64 Bit)
  windows/${NAME}_${VERSION}_x64-setup.exe  -> Doppelklick installiert, Startmenü-Eintrag
  windows/${NAME}_${VERSION}_portable.exe   -> Doppelklick startet ohne Installation
  SmartScreen-Warnung: "Weitere Informationen" -> "Trotzdem ausführen" (nicht signiert).
  Portable braucht die WebView2-Runtime (bei Windows 11 vorhanden, das Setup installiert sie bei Bedarf).
EOF

echo; echo "Fertig: $OUT"
ls -lh "$OUT/mac" "$OUT/windows"
open "$OUT" 2>/dev/null
pause
