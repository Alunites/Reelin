#!/bin/bash
# Reelin : la partie iMac d'une version suivie en direct dans une fenêtre Terminal, avec son
# pourcentage (demande du 18/12/2026). Repris tel quel de Cleis (tools/local/mac-live.sh, même
# organisation). Copié à côté de la copie du dépôt sur l'iMac par outils/local/version.ps1.
#   mac-live.sh open LOG TITLE PARTS   empties LOG, opens Terminal on "watch" (PARTS: Mac steps)
#   mac-live.sh run LOG LABEL CMD...   runs CMD (in the current folder), its output into LOG too,
#                                      cargo's count on (Building [...] N/M); a failure ends LOG
#   mac-live.sh finish LOG CODE        ends LOG ("fin CODE")
#   mac-live.sh watch LOG TITLE PARTS  the window: LOG's lines, one status line kept at the bottom
set -u
mode=$1; log=$2
here=$(cd "$(dirname "$0")" && pwd)
case $mode in
open)
  : > "$log"
  win="$here/build-window.command"
  printf '#!/bin/bash\nexec %q watch %q %q %q\n' "$here/mac-live.sh" "$log" "$3" "$4" > "$win"
  chmod +x "$win" "$here/mac-live.sh"
  open -a Terminal "$win"
  ;;
run)
  label=$3; shift 3
  export CARGO_TERM_PROGRESS_WHEN=always CARGO_TERM_PROGRESS_WIDTH=100
  echo "== $(date +%H:%M:%S) $label" >> "$log"
  set -o pipefail
  # cargo redraws its count with \r: turned into lines, so both logs follow it line by line.
  "$@" 2>&1 | perl -pe 'BEGIN { $| = 1 } s/\r/\n/g' | tee -a "$log"
  code=$?
  if [ $code -ne 0 ]; then echo "fin $code" >> "$log"; fi
  exit $code
  ;;
finish)
  echo "fin $3" >> "$log"
  ;;
watch)
  title=$3; parts=$4
  done_parts=0; part=0; n=0; m=0; step='starting'; status=''; start=$SECONDS
  show() {
    local frac=0 all w=30 full bar text
    if [ "$m" -gt 0 ]; then frac=$((100 * n / m)); fi
    all=$(( (100 * done_parts + frac) / parts )); [ $all -gt 99 ] && all=99
    full=$((w * all / 100))
    bar=$(printf '%*s' $full '' | tr ' ' '#')$(printf '%*s' $((w - full)) '' | tr ' ' '.')
    text="[$bar] $all % | $step"; [ "$m" -gt 0 ] && text="$text | cargo $n/$m"
    text="$text | $(( (SECONDS - start) / 60 )) min"
    printf '\r\033[K\033[32m%s\033[0m' "$text"
    printf '\033]0;%s\007' "$all % - $title - $step"
  }
  say() { printf '\r\033[K%b%s\033[0m\n' "${2:-}" "$1"; }
  code=''; buf=''
  while [ -z "$code" ]; do
    # On a timeout read keeps what it got of an unfinished line: kept for the next read.
    if IFS= read -r -t 1 part_line; then line=$buf$part_line; buf=''; else buf=$buf$part_line; show; continue; fi
    if [[ $line =~ Building\ \[[^]]*\]\ ([0-9]+)/([0-9]+) ]]; then
      n=${BASH_REMATCH[1]}; m=${BASH_REMATCH[2]}
    elif [[ $line =~ ^==\ [0-9][0-9]:[0-9][0-9]:[0-9][0-9]\ (.*)$ ]]; then
      [ "$part" -gt 0 ] && done_parts=$((done_parts + 1))
      part=$((part + 1)); step=${BASH_REMATCH[1]}; n=0; m=0
      say "$line" '\033[36m'
    elif [[ $line =~ ^fin\ ([0-9]+) ]]; then
      code=${BASH_REMATCH[1]}
    elif [[ $line =~ error|FAILED|failed: ]]; then say "$line" '\033[31m'
    elif [ -n "$line" ]; then say "$line"
    fi
  done < <(tail -n +1 -F "$log" 2>/dev/null)
  mins=$(( (SECONDS - start) / 60 ))
  if [ "$code" = 0 ]; then
    printf '\033]0;%s\007' "100 % - $title - OK"; say "== terminé : OK (100 %, $mins min)" '\033[32m'
  else
    printf '\033]0;%s\007' "ÉCHEC - $title"; say "== terminé : ÉCHEC (code $code, $mins min)" '\033[31m'
  fi
  read -r -p 'Entrée pour fermer' < /dev/tty
  ;;
esac
