# Downloads the one part that is not in git: the Equalizer APO installer (checked against SourceForge's published MD5 and our SHA-256).
$ErrorActionPreference = 'Stop'
$f = Join-Path $PSScriptRoot 'sound\EqualizerAPO-x64-1.4.2.exe'
$sha = '7403be7427bbe1936a40dded082829b6e217fc4f5990fee5cba501f0ae055afa'
if (-not (Test-Path $f)) {
  # curl follows SourceForge's mirrors (Invoke-WebRequest can get a web page instead of the file)
  & curl.exe -fsSL --retry 5 --retry-delay 5 --retry-all-errors -o $f 'https://downloads.sourceforge.net/project/equalizerapo/1.4.2/EqualizerAPO-x64-1.4.2.exe'
  if ($LASTEXITCODE) { throw 'download failed' }
}
if ((Get-FileHash $f -Algorithm SHA256).Hash.ToLower() -ne $sha) { Remove-Item $f; throw 'The Equalizer APO installer does not match its checksum' }
'Equalizer APO installer: OK'
