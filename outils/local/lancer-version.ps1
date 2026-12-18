# Reelin : lance une version au bureau hors de la session SSH, avec une fenêtre qui en suit la
# progression sur le bureau du PC (suivi.ps1, tâche planifiée interactive « Reelin, version » : la
# session SSH n'a pas de bureau) ; la partie Mac s'affiche dans une fenêtre Terminal de l'iMac
# (mac-live.sh). Demande du 18/12/2026 ; repris de detach.ps1 de Cleis.
# Ce dossier doit contenir version.ps1, suivi.ps1 et mac-live.sh (copiés par la session).
# Usage : lancer-version.ps1 -Sha <sha complet> [-Mac imac-wifi]
param([Parameter(Mandatory)] [string] $Sha, [string] $Mac = 'imac-wifi')
$ici = Split-Path -Parent $MyInvocation.MyCommand.Path
$racine = 'C:\MATV_LOCAL\_Interne\Reelin\ci'
New-Item -ItemType Directory -Force "$racine\versions" | Out-Null
$log = "$racine\versions\version-en-cours.log"
Remove-Item $log -ErrorAction SilentlyContinue
$cmd = "cmd /v:on /c powershell -NoProfile -ExecutionPolicy Bypass -File `"$ici\version.ps1`" -Sha $Sha -Mac $Mac > `"$log`" 2>&1 & echo fin !ERRORLEVEL! >> `"$log`""
$r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $cmd; CurrentDirectory = $racine }
"processus $($r.ProcessId) (code $($r.ReturnValue)) -> $log"
$action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument "-NoProfile -ExecutionPolicy Bypass -File `"$ici\suivi.ps1`" -Log `"$log`" -Title `"Reelin $($Sha.Substring(0, 7))`""
$qui = New-ScheduledTaskPrincipal -UserId $env:USERNAME -LogonType Interactive
$regles = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Hours 4) -MultipleInstances Parallel
Register-ScheduledTask -TaskName 'Reelin, version' -Action $action -Principal $qui -Settings $regles -Force | Out-Null
Start-ScheduledTask -TaskName 'Reelin, version'
"fenêtre de suivi ouverte sur le bureau du PC"
