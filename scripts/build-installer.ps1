<#
.SYNOPSIS
  Builds the iSensei Windows installer (NSIS) with the packaged sidecar.

.DESCRIPTION
  1. Builds the Python sidecar as a one-folder executable (PyInstaller).
  2. Smoke-tests it over stdio (no network calls leave the machine).
  3. Copies it into src-tauri/binaries/ where the installer config expects it.
  4. Runs `tauri build` with src-tauri/tauri.installer.conf.json merged in.

  Needs: Node 22+, Rust (stable), uv. Run from anywhere:
    powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1

  Output: src-tauri\target\release\bundle\nsis\iSensei_<version>_x64-setup.exe
  The build is unsigned for v0.1 (see docs/packaging.md).
#>
[CmdletBinding()]
param(
  # Skip `npm ci` when node_modules is already up to date.
  [switch]$SkipNpmInstall,
  # Also store dummy keys during the smoke test to reach the cloud SDK code
  # (removed afterwards). For CI or a test VM, not a machine with real keys.
  [switch]$KeychainSmokeTest
)

$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..')

function Invoke-Step([string]$Name, [scriptblock]$Block) {
  Write-Host "==> $Name" -ForegroundColor Cyan
  & $Block
  if ($LASTEXITCODE -ne 0) { throw "$Name failed (exit $LASTEXITCODE)" }
}

$triple = (& rustc -vV | Select-String '^host: (.+)$').Matches[0].Groups[1].Value
if (-not $triple) { throw 'Could not read the Rust host triple from rustc -vV.' }

Push-Location (Join-Path $root 'sidecar')
try {
  Invoke-Step 'Install sidecar build tools' { uv sync --locked --group build }
  Invoke-Step 'Build sidecar (one folder)' {
    uv run pyinstaller packaging/isensei-sidecar.spec --noconfirm --clean --log-level WARN
  }
  $exe = Join-Path $PWD 'dist\isensei-sidecar\isensei-sidecar.exe'
  $smokeArgs = @('packaging/smoke_test.py', $exe)
  if ($KeychainSmokeTest) { $smokeArgs += '--keychain' }
  Invoke-Step 'Smoke-test sidecar' { uv run python @smokeArgs }
}
finally { Pop-Location }

$bin = Join-Path $root 'src-tauri\binaries'
if (Test-Path $bin) { Remove-Item $bin -Recurse -Force }
New-Item -ItemType Directory $bin | Out-Null
$dist = Join-Path $root 'sidecar\dist\isensei-sidecar'
Copy-Item (Join-Path $dist 'isensei-sidecar.exe') (Join-Path $bin "isensei-sidecar-$triple.exe")
Copy-Item (Join-Path $dist 'sidecar-runtime') (Join-Path $bin 'sidecar-runtime') -Recurse

Push-Location $root
try {
  if (-not $SkipNpmInstall) { Invoke-Step 'Install frontend packages' { npm ci } }
  Invoke-Step 'Build app and installer' {
    npx tauri build --config src-tauri/tauri.installer.conf.json
  }
}
finally { Pop-Location }

$setup = Get-ChildItem (Join-Path $root 'src-tauri\target\release\bundle\nsis') -Filter '*-setup.exe' |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1
Write-Host "Installer: $($setup.FullName) ($([math]::Round($setup.Length / 1MB, 1)) MB)" -ForegroundColor Green
