# Version de Reelin construite au bureau (D-55, voie B du 15/12/2026) : Windows sur ce PC et,
# en même temps, Mac Apple silicon sur l'iMac (outils/local/mac-version.sh, par SSH). Les fichiers
# vont dans C:\MATV_LOCAL\_Interne\Reelin\ci\versions\vX.Y.Z avec SHA256SUMS ; le brouillon de
# version est créé ensuite depuis la session de Claude (compte qui écrit sur le dépôt).
# Lancement : outils/local/lancer-version.ps1 -Sha <sha complet> (fenêtres de suivi sur le PC et
# l'iMac, demande du 18/12/2026), ou powershell -File version.ps1 -Sha <sha complet> [-Mac imac-wifi].
# Étapes écrites « == HH:mm:ss <étape> » (lues par suivi.ps1) ; noms sans accent (journal en page
# de code de la console).
param(
    [Parameter(Mandatory = $true)][string]$Sha,
    [string]$Mac = 'imac-wifi'
)
$ErrorActionPreference = 'Continue'
$racine = 'C:\MATV_LOCAL\_Interne\Reelin\ci'
$depot = "$racine\depot"
$bash = 'C:\Program Files\Git\bin\bash.exe'
function Etape([string]$m) { Write-Output ("{0} {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }
function Pas([string]$m) { Write-Output ("== {0} {1}" -f (Get-Date -Format 'HH:mm:ss'), $m) }
$ici = Split-Path -Parent $MyInvocation.MyCommand.Path
$debut = Get-Date

Pas "copie"
if (-not (Test-Path "$depot\.git")) { git clone -q https://github.com/Alunites/Reelin.git $depot }
Set-Location $depot
git fetch -q --force origin
git checkout -q -f $Sha
if ($LASTEXITCODE -ne 0) { Etape "commit introuvable : $Sha"; exit 1 }
& $bash outils/preparer-cleis.sh
if ($LASTEXITCODE -ne 0) { Etape "copie de Cleis en échec"; exit 1 }
$v = ((Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value)
$court = (git rev-parse --short HEAD).Trim()
$sortie = "$racine\versions\v$v"
New-Item -ItemType Directory -Force $sortie | Out-Null
Get-ChildItem $sortie -File | Remove-Item -Force
Etape "version $v ($court)"

Etape "Mac sur $Mac, en même temps (fenêtre Terminal de l'iMac)"
# mac-live.sh : celui de ce dossier s'il y est (lancer-version.ps1 l'y copie), sinon celui du dépôt.
$live = if (Test-Path "$ici\mac-live.sh") { "$ici\mac-live.sh" } else { "$depot\outils\local\mac-live.sh" }
$job = Start-Job -ArgumentList $Mac, $Sha, $depot, $sortie, $v, $court, $live -ScriptBlock {
    param($Mac, $Sha, $depot, $sortie, $v, $court, $live)
    $journal = 'Documents/MATV_LOCAL/Reelin/version-en-direct.log'
    scp -q "$depot\outils\local\mac-version.sh" "${Mac}:/tmp/reelin-mac-version.sh"
    if (Test-Path $live) {
        scp -q $live "${Mac}:Documents/MATV_LOCAL/Reelin/mac-live.sh"
        ssh $Mac "bash ~/Documents/MATV_LOCAL/Reelin/mac-live.sh open ~/$journal 'Reelin $v' 1" 2>&1
        ssh -o ServerAliveInterval=30 -o ServerAliveCountMax=20 $Mac "zsh -c 'bash ~/Documents/MATV_LOCAL/Reelin/mac-live.sh run ~/$journal Mac bash /tmp/reelin-mac-version.sh $Sha && bash ~/Documents/MATV_LOCAL/Reelin/mac-live.sh finish ~/$journal 0'" 2>&1
    } else {
        ssh $Mac "zsh -c 'bash /tmp/reelin-mac-version.sh $Sha'" 2>&1
    }
    scp -q "${Mac}:Documents/MATV_LOCAL/Reelin/versions/v$v/Reelin-$v-$court-macos-apple-silicon.dmg" "$sortie\"
    if ($LASTEXITCODE -eq 0) { 'MAC-COPIE-OK' }
}

Pas "Windows"
$env:CARGO_INCREMENTAL = '0'
$env:CARGO_TERM_PROGRESS_WHEN = 'always'; $env:CARGO_TERM_PROGRESS_WIDTH = '100'
cargo build --release -p reelin-app 2>&1 | ForEach-Object { "$_" }
if ($LASTEXITCODE -ne 0) { Etape "build Windows en échec"; Stop-Job $job; exit 1 }
Copy-Item target\release\reelin.exe "$sortie\Reelin-$v-$court-windows-x64.exe"
Etape "Windows prêt"

Pas "Mac (iMac)"
$mac = Receive-Job $job -Wait -AutoRemoveJob
$mac | Out-File -Encoding utf8 "$sortie\..\mac-v$v.log"
if (-not ($mac -match 'MAC-COPIE-OK')) { Etape "Mac en échec (mac-v$v.log)"; exit 1 }
Etape "Mac prêt"

Pas "SHA256SUMS"
$attendus = @("Reelin-$v-$court-windows-x64.exe", "Reelin-$v-$court-macos-apple-silicon.dmg")
$lignes = foreach ($n in $attendus) {
    if (-not (Test-Path "$sortie\$n")) { Etape "manque : $n"; exit 1 }
    "{0}  {1}" -f (Get-FileHash -Algorithm SHA256 "$sortie\$n").Hash.ToLower(), $n
}
[IO.File]::WriteAllText("$sortie\SHA256SUMS", (($lignes -join "`n") + "`n"))
$autres = Get-ChildItem $sortie -File | Where-Object { $attendus -notcontains $_.Name -and $_.Name -ne 'SHA256SUMS' }
if ($autres) { Etape ("fichiers en trop : " + ($autres.Name -join ', ')); exit 1 }
Etape ("terminé en {0:N0} min" -f ((Get-Date) - $debut).TotalMinutes)
