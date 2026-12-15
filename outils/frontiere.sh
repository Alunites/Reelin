#!/usr/bin/env bash
# Frontière du moteur (décision D-57, A1) : `reelin-core` ne dépend d'aucune crate d'interface,
# de stockage, de réseau, de Cleis ni de Seamline, et compile pour WebAssembly.
# Usage : outils/frontiere.sh (depuis la racine du dépôt). Sort en erreur si la frontière est
# franchie.
set -euo pipefail
cd "$(dirname "$0")/.."

interdit='^(gpui|gpui-kit|gpui-component|cleis-|seamline-|rusqlite|libsqlite3|tokio|ureq|reqwest|hyper|russh|directories|chrono|calamine|rust_xlsxwriter|image|resvg|hayro)( |$)'

arbre=$( (cargo tree -p reelin-core -e normal --prefix none --format '{p}'; cargo tree -p reelin-docs -e normal --prefix none --format '{p}') | sort -u)
trouve=$(printf '%s\n' "$arbre" | grep -E "$interdit" || true)
if [ -n "$trouve" ]; then
  echo "Frontière franchie : reelin-core dépend de" >&2
  printf '  %s\n' $trouve >&2
  exit 1
fi
echo "Dépendances du moteur : $(printf '%s\n' "$arbre" | wc -l) crates, aucune interdite."

rustup target list --installed | grep -q '^wasm32-unknown-unknown$' \
  || rustup target add wasm32-unknown-unknown
cargo check -q -p reelin-core -p reelin-docs --target wasm32-unknown-unknown
echo "WebAssembly : reelin-core et reelin-docs compilent pour wasm32-unknown-unknown."
