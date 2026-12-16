#!/bin/bash
# Prépare la copie de Cleis utilisée par Reelin (D-08, D-31, D-55) : le commit figé ci-dessous.
# Les sortes `r.…` sont acceptées par le serveur Seamline et le coffre de Cleis depuis Cleis 0.4.6 :
# plus de correctif. Rien ne change dans le dépôt de Cleis.
set -e
COMMIT=b73396a1c769d7d7d3eb9bc41ef34bf9295ac622
root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/vendor/cleis"
if [ ! -d "$dir/.git" ]; then
  git clone -q https://github.com/matv-studio/Cleis.git "$dir"
fi
cd "$dir"
git fetch -q --depth 1 origin "$COMMIT" 2>/dev/null || true
git checkout -q -f "$COMMIT"
git clean -qfd
# Seamline : la copie de Cleis suit l'étiquette (ou le commit) que vise Reelin, pour qu'un seul
# Seamline soit compilé (S-03 de Seamline : ajouts seulement, Cleis le lit sans changement).
spec=$(sed -n 's/^seamline-net = { git = "https:\/\/github.com\/matv-studio\/Seamline", \(.*\) }$/\1/p' "$root/Cargo.toml")
if [ -n "$spec" ]; then
  sed -i.orig -E 's#(seamline-[a-z]+ = \{ git = "https://github.com/matv-studio/Seamline", )(tag|rev) = "[^"]*"#\1'"$spec"'#' Cargo.toml
  rm -f Cargo.toml.orig
fi
echo "Cleis $(git rev-parse --short HEAD) prêt (Seamline : ${spec:-celui de Cleis})."
