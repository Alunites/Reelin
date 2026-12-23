#!/bin/bash
# Construit Reelin pour ce Mac : target/versions/Reelin-<version>-<commit>-macos-<puce>.dmg, à
# ouvrir puis à glisser dans Applications. Ne touche pas à l'app déjà installée.
# Il faut les outils en ligne de commande d'Apple (`xcode-select --install`) et Rust (rustup).
set -e
cd "$(dirname "$0")/.."
command -v cargo >/dev/null || PATH="$HOME/.cargo/bin:$PATH"
command -v cargo >/dev/null || { echo "Rust manque : https://rustup.rs, puis relancer."; exit 1; }
outils/preparer-cleis.sh
export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --release -p reelin-app
v=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
case $(uname -m) in arm64) puce=apple-silicon ;; *) puce=intel ;; esac
image=target/versions/Reelin-$v-$(git rev-parse --short HEAD)-macos-$puce.dmg
mkdir -p target/versions
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
app="$tmp/Reelin.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/reelin "$app/Contents/MacOS/reelin"
cp packaging/macos/Reelin.icns "$app/Contents/Resources/Reelin.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Reelin</string>
  <key>CFBundleDisplayName</key><string>Reelin</string>
  <key>CFBundleIdentifier</key><string>fr.alunites.reelin</string>
  <key>CFBundleExecutable</key><string>reelin</string>
  <key>CFBundleIconFile</key><string>Reelin</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$v</string>
  <key>CFBundleVersion</key><string>$v</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --deep -s - "$app"
ln -s /Applications "$tmp/Applications"
hdiutil create -quiet -volname Reelin -srcfolder "$tmp" -ov -format UDZO "$image"
hdiutil verify -quiet "$image"
echo "Image prête : $image"
