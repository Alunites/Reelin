#!/usr/bin/env python3
"""Traductions du socle : phrases sans français, et traductions que plus rien n'emploie.

Une traduction sans emploi peut être celle d'un message d'un serveur plus ancien : à regarder avant
de la retirer.
"""
import glob, json, os, re

FR = "crates/reelin-socle/i18n/fr.json"
CHAINE = r'"((?:[^"\\]|\\.)*)"'

fr = json.load(open(FR, encoding="utf-8"))
sources = {
    p: open(p, encoding="utf-8").read()
    # Le moteur de Cleis et le serveur (Seamline) envoient des messages que `tr_dynamic` traduit.
    for d in ("crates", "vendor", os.path.expanduser("~/.cargo/git/checkouts"))
    for p in glob.glob(f"{d}/**/*.rs", recursive=True)
}

def lire(s):
    """La chaîne Rust telle que le programme la voit."""
    s = re.sub(r"\\\n\s*", "", s)
    s = re.sub(r"\\u\{([0-9a-fA-F]+)\}", lambda m: chr(int(m[1], 16)), s)
    return s.replace('\\"', '"').replace("\\n", "\n").replace("\\t", "\t").replace("\\\\", "\\")

manquent = {}
for p, t in sources.items():
    if "reelin-socle/src" not in p:
        continue
    for m in re.finditer(r"\b(?:tr|tr_owned|trf!|plural)\(\s*" + CHAINE, t):
        cles = [lire(m[1])]
        if m[0].startswith("plural"):
            cles = []
        for c in cles:
            if c not in fr and re.search(r"[A-Za-z]{2}", c):
                manquent.setdefault(c, p)
    for m in re.finditer(r"plural\(\s*[^\"]+?,\s*" + CHAINE + r"\s*,\s*" + CHAINE, t):
        for c in (lire(m[1]), lire(m[2])):
            if c not in fr and re.search(r"[A-Za-z]{2}", c):
                manquent.setdefault(c, p)

chaines = {lire(m[1]) for t in sources.values() for m in re.finditer(CHAINE, t, re.S)}
inutiles = [c for c in fr if c not in chaines]

print(f"{len(fr)} traductions, {len(manquent)} phrases sans français, {len(inutiles)} sans emploi")
for c, p in sorted(manquent.items(), key=lambda x: x[1]):
    print(f"  manque  {p.split('/')[-1]:22} {c!r}")
for c in inutiles:
    print(f"  inutile {c!r}")
