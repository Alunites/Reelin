# Reelin : fenêtre qui suit en direct une version lancée par outils/local/lancer-version.ps1
# (demande du 18/12/2026 : voir la progression, en pourcentage). Reprise de Cleis
# (tools/local/watch.ps1). Lit le journal à mesure : ses lignes, la progression de l'ensemble
# (étapes « == HH:mm:ss <étape> », pesées par leur durée habituelle) et le compte de cargo
# (« Building [...] N/M »). Fermer la fenêtre n'arrête pas la version.
# Usage : suivi.ps1 -Log <fichier> [-Title <texte>]
param([Parameter(Mandatory)] [string] $Log, [string] $Title = 'Reelin, version')
$ErrorActionPreference = 'Continue'
$Host.UI.RawUI.WindowTitle = $Title
try { $Host.UI.RawUI.BufferSize = New-Object Management.Automation.Host.Size(160, 9999) } catch {}
# Part de chaque étape (minutes de la 0.7.1 du 18/12/2026 : Windows 7, Mac environ 20 de plus).
$weights = @{ 'copie' = 1; 'Windows' = 30; 'Mac (iMac)' = 65; 'SHA256SUMS' = 1 }
$total = 0; foreach ($v in $weights.Values) { $total += $v }
$done = 0.0; $step = 'démarrage'; $stepW = 0; $n = 0; $m = 0; $started = Get-Date
$plan = 0   # the run's own total, known once its first step is seen
function Weight([string] $s) { if ($weights.ContainsKey($s)) { $weights[$s] } else { 2 } }
# One status line kept at the bottom (Write-Progress stacks its blocks in Windows Terminal): every
# log line first clears it, then it is drawn again; the window title carries the percentage too.
$status = ''
function Clear-Status { if ($status) { Write-Host -NoNewline ("`r" + (' ' * $status.Length) + "`r") } }
function Show {
  $part = if ($m -gt 0) { [Math]::Min(1.0, $n / $m) } else { 0.0 }
  $all = if ($plan -gt 0) { [Math]::Min(99, [int](100 * ($done + $stepW * $part) / $plan)) } else { 0 }
  $spent = [int]((Get-Date) - $started).TotalMinutes
  $w = 30; $full = [int]($w * $all / 100)
  $bar = '[' + ('#' * $full) + ('.' * ($w - $full)) + ']'
  $cargo = if ($m -gt 0) { " | cargo $n/$m" } else { '' }
  $text = "$bar $all % | $step$cargo | $spent min"
  $max = [Math]::Max(20, $Host.UI.RawUI.WindowSize.Width - 1)
  if ($text.Length -gt $max) { $text = $text.Substring(0, $max) }
  Clear-Status
  Write-Host -NoNewline $text -ForegroundColor Green
  $script:status = $text
  $Host.UI.RawUI.WindowTitle = "$all % - $Title - $step"
}
function Say([string] $text, [string] $colour = 'Gray') { Clear-Status; $script:status = ''; Write-Host $text -ForegroundColor $colour }
while (-not (Test-Path $Log)) { Start-Sleep 1 }
$stream = [IO.File]::Open($Log, 'Open', 'Read', 'ReadWrite, Delete')
$reader = New-Object IO.StreamReader($stream, [Text.Encoding]::Default)
$end = $null
while ($true) {
  $line = $reader.ReadLine()
  if ($null -eq $line) { Show; if ($null -ne $end) { break }; Start-Sleep -Milliseconds 400; continue }
  foreach ($l in ($line -split "`r")) {
    if ($l -match 'Building \[[^\]]*\] (\d+)/(\d+)') { $n = [int]$Matches[1]; $m = [int]$Matches[2]; continue }
    if ($l -match '^== (\d\d:\d\d:\d\d) (.+)$') {
      $at = $Matches[1]; $name = $Matches[2]
      if ($plan -eq 0) {
        $plan = $total
        $started = [datetime]::ParseExact($at, 'HH:mm:ss', $null)
      }
      $done += $stepW; $step = $name; $stepW = Weight $name; $n = 0; $m = 0
      Say $l 'Cyan'; continue
    }
    if ($l -match '^== ') { $n = 0; $m = 0; Say $l 'DarkCyan'; continue }
    if ($l -match '^fin (\d+)') { $end = [int]$Matches[1]; continue }
    if ($l -match 'error|FAILED|failed:') { Say $l 'Red' } elseif ($l.Trim()) { Say $l }
  }
}
Clear-Status
$spent = [int]((Get-Date) - $started).TotalMinutes
if ($end -eq 0) { $Host.UI.RawUI.WindowTitle = "100 % - $Title - OK"; Write-Host "`n== terminé : OK (100 %, $spent min)" -ForegroundColor Green }
else { $Host.UI.RawUI.WindowTitle = "ÉCHEC - $Title"; Write-Host "`n== terminé : ÉCHEC (code $end, $spent min)" -ForegroundColor Red }
Read-Host 'Entrée pour fermer'
