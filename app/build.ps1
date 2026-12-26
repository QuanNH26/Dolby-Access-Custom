<#
  Builds dist\Vellotone-Setup-<version>.exe (and .sig, the signature that updates are checked with).

    powershell -ExecutionPolicy Bypass -File app\build.ps1

  Needs Rust and "npm install -g @tauri-apps/cli@2.13.1". Without the project's signing key ($env:SIGNING_KEY) a throwaway
  key signs the update file: the Setup is the same, but installed copies refuse that file as an update.
#>
$ErrorActionPreference = 'Stop'
$app = $PSScriptRoot; $root = Split-Path $app
function Run { param([scriptblock]$c) & $c; if ($LASTEXITCODE) { throw "failed: $c" } }
Set-Location $app
& "$app\get-parts.ps1"
$ver = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "(.+)"').Groups[1].Value

if ($env:SIGNING_KEY) { $env:TAURI_SIGNING_PRIVATE_KEY = $env:SIGNING_KEY }
else {
  $tmp = Join-Path ([IO.Path]::GetTempPath()) 'vellotone-throwaway.key'
  Run { tauri signer generate --ci --force -p '' -w $tmp | Out-Null }
  $env:TAURI_SIGNING_PRIVATE_KEY = Get-Content $tmp -Raw
}
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ''
# the plug-in is one of the parts the helper installs and checks, so it comes first
Run { cargo build --release -p vellotone-link }
Copy-Item "$app\target\release\vellotone_link.dll" "$app\sound\VellotoneLink.dll" -Force
Run { cargo build --release -p vellotone-helper }
Set-Location "$app\src-tauri"
Run { tauri build --bundles nsis }
$out = Join-Path $root 'dist'; New-Item -ItemType Directory -Force $out | Out-Null
$s = Get-Item "$app\target\release\bundle\nsis\*-setup.exe" | Sort-Object LastWriteTime | Select-Object -Last 1
if ($env:SIGNING_KEY) {
  $pub = (Get-Content "$app\src-tauri\tauri.conf.json" -Raw | ConvertFrom-Json).plugins.updater.pubkey
  if (-not (& "$app\same-key.ps1" (Get-Content "$s.sig" -Raw) $pub)) { throw 'The signing key does not belong to pubkey in tauri.conf.json: installed copies would refuse this update' }
}
Copy-Item $s "$out\Vellotone-Setup-$ver.exe" -Force
Copy-Item "$s.sig" "$out\Vellotone-Setup-$ver.exe.sig" -Force
Get-Item "$out\*" | Format-Table Name, Length
