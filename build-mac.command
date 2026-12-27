#!/bin/bash
# Builds, tests and packages Cairn for Apple Silicon. Run it on the Mac with:
#   bash build-mac.command
cd "$(dirname "$0")" || exit 1
LOG="$PWD/verifica-mac.log"
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"

fail() { echo "ESITO: ERRORE ($1)"; exit 1; }
step() { echo; echo "== $1"; }

main() {
  date
  step "controllo del Mac"
  [ "$(uname -m)" = "arm64" ] || fail "serve un Mac Apple Silicon (M1 o successivo)"
  sw_vers -productVersion
  [ "$(sw_vers -productVersion | cut -d. -f1)" -ge 26 ] || fail "serve macOS 26 o successivo"
  command -v swift >/dev/null || fail "manca Xcode 26: installalo dall'App Store e aprilo una volta"
  command -v cargo >/dev/null || fail "manca Rust: installalo da https://rustup.rs"
  swift --version
  cargo --version

  # One version for the app and its engine: it decides when an old engine is replaced.
  VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)"
  [ -n "$VERSION" ] || fail "versione non trovata in Cargo.toml"
  echo "Cairn $VERSION"

  step "test del motore"
  # The end-to-end tests start the real programs: build them first.
  cargo build --locked --workspace --exclude cairn-desktop || fail "compilazione per i test"
  cargo test --locked --workspace --exclude cairn-desktop || fail "test"
  step "motore (release)"
  cargo build --locked --release -p cairn-daemon -p cairn-cli -p cairn-shim || fail "compilazione del motore"
  step "app SwiftUI (release)"
  swift build -c release --package-path apps/macos || fail "compilazione dell'app"

  step "pacchetto Cairn.app"
  APP="$PWD/apps/macos/build/Cairn.app"
  rm -rf "$APP"
  mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" || fail "cartelle"
  BIN="$(swift build -c release --package-path apps/macos --show-bin-path)"
  cp "$BIN/CairnApp" target/release/cairnd target/release/cairn target/release/cairn-shim \
    "$APP/Contents/MacOS/" || fail "copia dei programmi"
  cp apps/desktop/src-tauri/icons/icon.icns "$APP/Contents/Resources/icon.icns" || fail "icona"
  cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Cairn</string>
  <key>CFBundleIdentifier</key><string>dev.cairn.mac</string>
  <key>CFBundleExecutable</key><string>CairnApp</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>26.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
  # A local signature: enough to run it on this Mac, not to hand it to others.
  codesign --force --deep --sign - "$APP" || fail "firma"

  step "immagine DMG"
  STAGE="$PWD/apps/macos/build/dmg"
  rm -rf "$STAGE"
  mkdir -p "$STAGE" && cp -R "$APP" "$STAGE/" && ln -s /Applications "$STAGE/Applications" || fail "cartella del DMG"
  hdiutil create -volname Cairn -srcfolder "$STAGE" -ov -format UDZO apps/macos/build/Cairn.dmg || fail "DMG"
  rm -rf "$STAGE"

  echo
  echo "ESITO: OK"
  echo "App: $APP"
  echo "DMG: $PWD/apps/macos/build/Cairn.dmg"
}

main 2>&1 | tee "$LOG"
grep -q "^ESITO: OK" "$LOG" && open apps/macos/build
