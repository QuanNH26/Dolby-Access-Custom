<#
  Makes the key that signs Vellotone updates and stores its private half as the repository secret TAURI_SIGNING_PRIVATE_KEY.
  For the maintainer, once. The private half stays in %USERPROFILE%\.vellotone and in GitHub's secret store, nowhere else.
  Needs Node.js and the GitHub command line (gh). Running it again is harmless: an existing key is used again.
#>
$ErrorActionPreference = 'Stop'
$repo = 'QuanNH26/Vellotone'; $name = 'TAURI_SIGNING_PRIVATE_KEY'
$dir = Join-Path $env:USERPROFILE '.vellotone'; $key = Join-Path $dir 'updater.key'
try {
  $gh = (Get-Command gh.exe -ErrorAction SilentlyContinue).Source
  if (-not $gh) { $gh = Join-Path $env:ProgramFiles 'GitHub CLI\gh.exe' }
  if (-not (Test-Path $gh)) { throw 'The GitHub command line is missing: https://cli.github.com' }
  if (-not (Get-Command npx.cmd -ErrorAction SilentlyContinue)) { throw 'Node.js is missing: https://nodejs.org' }

  Write-Host '1/3  Signing in to GitHub'
  cmd /c "`"$gh`" auth token -h github.com >nul 2>nul"
  if ($LASTEXITCODE) { & $gh auth login -h github.com -p https --web; if ($LASTEXITCODE) { throw 'Not signed in to GitHub.' } }
  $secrets = & $gh secret list --repo $repo; if ($LASTEXITCODE) { throw "No access to the secrets of $repo with this GitHub account." }

  Write-Host '2/3  Making the key'
  if (Test-Path $key) { Write-Host "     using the one in $dir" }
  else {
    # another PC may have the key that installed copies trust: never replace it by accident
    if ($secrets -match "^$name\s") { throw "GitHub already has a key, made on another PC. Copy the .vellotone folder from that PC to $dir instead." }
    New-Item -ItemType Directory -Force $dir | Out-Null
    & npx.cmd --yes '@tauri-apps/cli@2.13.1' signer generate --ci -w $key | Out-Null
    if ($LASTEXITCODE -or -not (Test-Path $key) -or -not (Test-Path "$key.pub")) { throw 'The key could not be made.' }
  }

  Write-Host '3/3  Giving it to GitHub'
  cmd /c "`"$gh`" secret set $name --repo $repo < `"$key`""
  if ($LASTEXITCODE) { throw 'GitHub did not take the key.' }
  Copy-Item "$key.pub" (Join-Path $PSScriptRoot 'updater.key.pub') -Force
  Write-Host "`nDone. Keep a copy of the folder $dir somewhere safe (a USB stick, not the project folder)." -ForegroundColor Green
  Write-Host 'Without it, installed copies cannot be updated any more. updater.key.pub next to this script is public.'
} catch { Write-Host "`nStopped: $_" -ForegroundColor Red; exit 1 }
