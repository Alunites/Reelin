#!/bin/bash
# Version Mac (Apple silicon) de Reelin, construite sur l'iMac du bureau (Intel, compilation
# croisée) : app signée ad hoc et image disque, dans ~/Documents/MATV_LOCAL/Reelin/versions/vX.Y.Z.
# Lancé par outils/local/version.ps1 depuis le PC : zsh -c 'bash mac-version.sh <sha complet>'
# (zsh lit ~/.zshenv : cargo et les outils). L'iMac ne peut pas lancer le code ARM : l'image
# s'ouvre une première fois sur un Mac Apple silicon avant d'être publiée.
set -e
sha=$1
[ -n "$sha" ] || { echo "usage : mac-version.sh <sha>"; exit 2; }
base="$HOME/Documents/MATV_LOCAL/Reelin"
mkdir -p "$base"
[ -d "$base/reelin/.git" ] || git clone -q https://github.com/Alunites/Reelin.git "$base/reelin"
cd "$base/reelin"
git fetch -q --force origin
git checkout -q -f "$sha"
sh outils/preparer-cleis.sh
v=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
court=$(git rev-parse --short HEAD)
out="$base/versions/v$v"
rm -rf "$out"; mkdir -p "$out"
export MACOSX_DEPLOYMENT_TARGET=11.0 CARGO_INCREMENTAL=0
caffeinate -i cargo build --release -p reelin-app --target aarch64-apple-darwin
app="$out/Reelin.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/aarch64-apple-darwin/release/reelin "$app/Contents/MacOS/reelin"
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
lipo -archs "$app/Contents/MacOS/reelin"
mkdir "$out/dmg" && cp -R "$app" "$out/dmg/" && ln -s /Applications "$out/dmg/Applications"
dmg="$out/Reelin-$v-$court-macos-apple-silicon.dmg"
# hdiutil échoue parfois une fois par SSH (18/12/2026, 0.7.3) : un second essai.
hdiutil create -quiet -volname Reelin -srcfolder "$out/dmg" -ov -format UDZO "$dmg" \
  || { sleep 5; hdiutil create -quiet -volname Reelin -srcfolder "$out/dmg" -ov -format UDZO "$dmg"; }
hdiutil verify -quiet "$dmg"
rm -rf "$out/dmg"
echo "MAC-OK $dmg"
