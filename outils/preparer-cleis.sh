#!/bin/bash
# Prépare la copie de Cleis utilisée par Reelin (D-08, D-31) : le commit figé ci-dessous, plus
# `outils/cleis-r.patch` (les sortes `r.…` acceptées par le serveur et le coffre). Rien ne change
# dans le dépôt de Cleis.
set -e
COMMIT=33642af1d0117104fb1bc739da94215527ad02d8
root=$(cd "$(dirname "$0")/.." && pwd)
dir="$root/vendor/cleis"
if [ ! -d "$dir/.git" ]; then
  git clone -q https://github.com/matv-studio/Cleis.git "$dir"
fi
cd "$dir"
git fetch -q origin "$COMMIT" 2>/dev/null || true
git checkout -q -f "$COMMIT"
git apply "$root/outils/cleis-r.patch"
echo "Cleis $COMMIT prêt, avec le correctif de Reelin."
