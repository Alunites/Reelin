#!/bin/bash
# Construit Reelin sur un Mac et range l'app dans ~/Applications/Reelin.app.
# Il faut les outils en ligne de commande d'Apple (`xcode-select --install`) et Rust (rustup).
set -e
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
if ! command -v cargo >/dev/null; then
  echo "Rust manque : installez-le avec https://rustup.rs puis relancez."; exit 1
fi
outils/preparer-cleis.sh
cargo build --release -p reelin-app
app="$HOME/Applications/Reelin.app"
rm -rf "$app"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/reelin "$app/Contents/MacOS/reelin"
cp packaging/macos/Reelin.icns "$app/Contents/Resources/Reelin.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Reelin</string>
  <key>CFBundleIdentifier</key><string>fr.alunites.reelin</string>
  <key>CFBundleExecutable</key><string>reelin</string>
  <key>CFBundleIconFile</key><string>Reelin</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
echo "Reelin est dans $app"
