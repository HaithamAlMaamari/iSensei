<#
.SYNOPSIS
  Installs, reinstalls and uninstalls the built iSensei installer silently and
  checks each step. Used by CI and for a quick check on a test machine.

.DESCRIPTION
  1. Silent install (per user, no admin): app, sidecar and its runtime folder.
  2. Smoke-tests the installed sidecar over stdio.
  3. Plants a stray file in the sidecar runtime folder, reinstalls, and checks
     the folder was replaced whole (the stray file is gone).
     Before that, it marks the Installed apps entry with an older version and
     checks the reinstall writes this build's version back (an upgrade).
  4. Silent uninstall: the install folder is gone.

  Run after scripts\build-installer.ps1:
    powershell -ExecutionPolicy Bypass -File scripts\test-installer.ps1 [-Installer path\to\setup.exe]
  It never starts the app itself and never clicks or types anything.
#>
[CmdletBinding()]
param([string]$Installer)

$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..')

if (-not $Installer) {
  $Installer = (Get-ChildItem (Join-Path $root 'src-tauri\target\release\bundle\nsis') -Filter '*-setup.exe' |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName
}
if (-not (Test-Path $Installer)) { throw "Installer not found: $Installer" }
Write-Host "Installer: $Installer"

# Per-user install folder (bundle.windows.nsis.installMode = currentUser).
$dir = Join-Path $env:LOCALAPPDATA 'iSensei'

function Install-Silently {
  $p = Start-Process -FilePath $Installer -ArgumentList '/S' -Wait -PassThru
  if ($p.ExitCode -ne 0) { throw "Installer exited with $($p.ExitCode)" }
}

function Assert-Path([string]$Path, [string]$What) {
  if (-not (Test-Path $Path)) { throw "Missing after install: $What ($Path)" }
  Write-Host "  ok: $What"
}

Write-Host '==> Install' -ForegroundColor Cyan
Install-Silently
$app = Get-ChildItem $dir -Filter '*.exe' |
  Where-Object { $_.Name -notin @('isensei-sidecar.exe', 'uninstall.exe') } | Select-Object -First 1
if (-not $app) { throw "No app executable in $dir" }
Write-Host "  ok: app ($($app.Name))"
Assert-Path (Join-Path $dir 'isensei-sidecar.exe') 'sidecar'
Assert-Path (Join-Path $dir 'sidecar-runtime') 'sidecar runtime folder'
Assert-Path (Join-Path $dir 'uninstall.exe') 'uninstaller'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\iSensei'
$version = (Get-Content (Join-Path $root 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json).version
function Assert-ListedVersion([string]$When) {
  if (-not (Test-Path $key)) { throw "Not listed in Installed apps ($key)" }
  $listed = (Get-ItemProperty $key).DisplayVersion
  if ($listed -ne $version) { throw "Installed apps shows $listed $When, expected $version" }
  Write-Host "  ok: listed in Installed apps as $listed $When"
}
Assert-ListedVersion 'after install'

Write-Host '==> Installed sidecar answers' -ForegroundColor Cyan
Push-Location (Join-Path $root 'sidecar')
try {
  uv run python packaging/smoke_test.py (Join-Path $dir 'isensei-sidecar.exe')
  if ($LASTEXITCODE -ne 0) { throw 'Installed sidecar failed its smoke test' }
}
finally { Pop-Location }

Write-Host '==> Reinstall replaces the sidecar' -ForegroundColor Cyan
$stray = Join-Path $dir 'sidecar-runtime\stray-from-old-build.txt'
Set-Content -Path $stray -Value 'left by an older build'
Set-ItemProperty -Path $key -Name DisplayVersion -Value '0.0.1'
Install-Silently
Assert-ListedVersion 'after upgrade'
if (Test-Path $stray) { throw 'Reinstall left an old file in sidecar-runtime' }
Assert-Path (Join-Path $dir 'isensei-sidecar.exe') 'sidecar after reinstall'

Write-Host '==> Uninstall' -ForegroundColor Cyan
Start-Process -FilePath (Join-Path $dir 'uninstall.exe') -ArgumentList '/S' -Wait | Out-Null
# The uninstaller re-runs itself from %TEMP%, so wait for the folder to go.
$deadline = (Get-Date).AddSeconds(90)
while ((Test-Path (Join-Path $dir 'isensei-sidecar.exe')) -and (Get-Date) -lt $deadline) { Start-Sleep 2 }
foreach ($left in @('isensei-sidecar.exe', 'sidecar-runtime', $app.Name)) {
  if (Test-Path (Join-Path $dir $left)) { throw "Uninstall left $left behind" }
}
if (Test-Path $key) { throw 'Uninstall left the Installed apps entry' }
Write-Host 'Installer test passed' -ForegroundColor Green
