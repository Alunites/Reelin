#!/bin/bash
# Captures de l'app (coffre de démonstration, données fictives) sous un écran virtuel.
# Il faut : Xvfb, ImageMagick (`import`), mesa-vulkan-drivers. Sortie : target/captures/.
# ONLY="journee-dark" pour une seule ; THEMES="dark light" pour les deux thèmes.
set -e
# Sous WSL (WSLg), GPUI essaierait Wayland : l'écran virtuel X seulement.
unset WAYLAND_DISPLAY
root=$(cd "$(dirname "$0")/.." && pwd)
CARGO_INCREMENTAL=0 cargo build -q -p reelin-app --manifest-path "$root/Cargo.toml"
out="$root/target/captures"; mkdir -p "$out"
failed=()
shot() { # nom, arguments… (un second essai : sous WSL, la première image tarde parfois)
  local name=$1; shift
  if [ -n "$ONLY" ] && [[ " $ONLY " != *" $name "* ]]; then return; fi
  essai "$@" || essai "$@" || failed+=("$name")
}
essai() {
  xvfb-run -a -s "-screen 0 1440x900x24" bash -c "
      '$root/target/debug/reelin' --demo $* >/tmp/reelin-shot.log 2>&1 & pid=\$!
      drawn=0
      for i in \$(seq 1 80); do
        sleep 0.5
        kill -0 \$pid 2>/dev/null || exit 3
        import -window root /tmp/reelin-probe.png 2>/dev/null || continue
        sd=\$(convert /tmp/reelin-probe.png -format '%[fx:standard_deviation>0.02]' info: 2>/dev/null)
        if [ \"\$sd\" = 1 ]; then drawn=\$((drawn+1)); else drawn=0; fi
        [ \$drawn -ge 3 ] && break
      done
      [ \$drawn -ge 3 ] || { kill \$pid; exit 4; }
      sleep 1.5
      import -window root '$out/$name.png'
      kill \$pid"
}
for theme in ${THEMES:-dark}; do
  shot "journee-$theme" --tab journee --theme $theme
  shot "menu-entreprise-$theme" --tab journee --menu menu-entreprise --theme $theme
  shot "fiche-$theme" --tab prospection --menu fiche --theme $theme
  shot "prospection-$theme" --tab prospection --theme $theme
  shot "dossier-$theme" --tab dossiers --theme $theme
  shot "commandes-$theme" --tab dossiers --menu commandes --theme $theme
  shot "catalogue-$theme" --tab dossiers --menu catalogue --theme $theme
  shot "catalogue-fiche-$theme" --tab dossiers --menu catalogue-fiche --theme $theme
  shot "catalogue-garde-fous-$theme" --tab dossiers --menu catalogue-garde-fous --theme $theme
  shot "couts-$theme" --tab dossiers --menu couts --theme $theme
  shot "entreprises-$theme" --menu entreprises --theme $theme
  shot "exercice-$theme" --menu exercice --theme $theme
  shot "reglages-facturation-$theme" --menu reglages-facturation --theme $theme
  shot "achats-$theme" --tab dossiers --menu liste-achats --theme $theme
  shot "pilotage-$theme" --tab pilotage --theme $theme
  shot "nouveau-dossier-$theme" --tab dossiers --menu nouveau-dossier --theme $theme
  shot "nouveau-dossier-vide-$theme" --tab dossiers --menu nouveau-dossier-vide --theme $theme
  shot "dossier-cree-$theme" --tab prospection --menu dossier-cree --theme $theme
  shot "deux-dossiers-$theme" --tab dossiers --menu deux-dossiers --theme $theme
  shot "contacts-$theme" --tab contacts --theme $theme
  shot "circulation-$theme" --tab contacts --menu dossier-cree-contacts --theme $theme
  shot "ventes-$theme" --tab dossiers --menu liste-devis --theme $theme
  shot "devis-cree-$theme" --tab dossiers --menu devis-cree --theme $theme
  shot "devis-ouvert-$theme" --tab dossiers --menu devis-ouvert --theme $theme
  shot "devis-cote-$theme" --tab dossiers --menu devis-cote --theme $theme
  shot "devis-section-$theme" --tab dossiers --menu devis-section --theme $theme
  shot "devis-apercu-$theme" --tab dossiers --menu devis-apercu --theme $theme
  shot "devis-apercu2-$theme" --tab dossiers --menu devis-apercu2 --theme $theme
  shot "habillage-$theme" --menu habillage-page --theme $theme
  shot "devis-habille-$theme" --tab dossiers --menu habillage-essai --theme $theme
  shot "nouvelle-piste-$theme" --tab prospection --menu nouvelle-piste --theme $theme
  shot "coller-$theme" --tab prospection --menu coller --theme $theme
  shot "reglages-$theme" --tab journee --menu reglages --theme $theme
  shot "reglages-general-$theme" --tab journee --menu reglages-general --theme $theme
  shot "reglages-reinit-$theme" --tab journee --menu reglages-reinit --theme $theme
done
# Relance (comme une installation, sans --demo) : la facturation et les pistes doivent rester
# d'un lancement à l'autre. Dossier de données jetable.
if [ -z "$ONLY" ] || [[ " $ONLY " == *" relance "* ]]; then
  xdg=$(mktemp -d)
  for tab in journee ventes; do
    xvfb-run -a -s "-screen 0 1440x900x24" bash -c "
      XDG_DATA_HOME=$xdg/data XDG_CONFIG_HOME=$xdg/config '$root/target/debug/reelin' --tab $tab >/tmp/reelin-relance.log 2>&1 & pid=\$!
      sleep 25; import -window root '$out/relance-$tab.png'; kill \$pid; sleep 2" || failed+=("relance-$tab")
  done
  rm -rf "$xdg"
fi
if [ ${#failed[@]} -gt 0 ]; then echo "Échecs : ${failed[*]}"; exit 1; fi
echo "Captures dans $out"
