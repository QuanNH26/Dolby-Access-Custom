$t = $env:RUNNER_TEMP; $R = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render'
gh run download 51818359888 -n Vang-Setup -D $t\setup
cd app; cargo build -q -p vang-core --example listen; $listen = "$pwd\target\debug\examples\listen.exe"; cd ..
Set-Service Audiosrv -StartupType Automatic; Start-Service AudioEndpointBuilder; Start-Service Audiosrv
curl.exe -fsSL --retry 4 -o $t\hifi.zip https://download.vb-audio.com/Download_CABLE/HiFiCableAsioBridgeSetup_v1007.zip; Expand-Archive $t\hifi.zip $t\hifi
curl.exe -fsSL --retry 4 -o $t\cable.zip https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack45.zip; Expand-Archive $t\cable.zip $t\cable
$store = [Security.Cryptography.X509Certificates.X509Store]::new('TrustedPublisher', 'LocalMachine'); $store.Open('ReadWrite')
Get-ChildItem $t\cable, $t\hifi -Recurse -Include *.cat, *.sys | % { $c = (Get-AuthenticodeSignature $_.FullName).SignerCertificate; if ($c) { $store.Add($c) } }; $store.Close()
$h = Get-ChildItem $t\hifi -Recurse -Filter '*Setup*.exe' | Select -First 1; $p = Start-Process $h.FullName -ArgumentList '-i', '-h' -PassThru -WorkingDirectory $h.DirectoryName; [void]$p.WaitForExit(60000); Start-Sleep 3
Start-Process (Get-Item $t\setup\*.exe | ? Name -notlike '*.sig').FullName -ArgumentList '/S' -Wait; $v = "$env:LOCALAPPDATA\Vang"; dir $v | ft Name, Length
function Id($like) { (Get-ChildItem $R | ? { $q = Get-ItemProperty "$($_.PSPath)\Properties"; "$($q.'{a45c254e-df1c-4efd-8020-67d146a850e0},2') $($q.'{b3f8fa53-0004-438e-9003-51a46e139bfc},6')" -like $like } | select -First 1).PSChildName.Trim('{}').ToLower() }
function Fx($g) { $k = Get-Item "$R\{$g}\FxProperties" -EA SilentlyContinue; if ($k) { $k.GetValueNames() | % { "    $_ = $($k.GetValue($_)) ($($k.GetValueKind($_)))" } } else { '    no fx' } }
function State($title, $g) {
  "== $title"
  $p = Start-Process $listen -ArgumentList 'play', $g, 0, 1000, -20, 4 -PassThru -NoNewWindow; Start-Sleep 1.5
  "  loop  $(& $listen loop $g 1)"; "  audiodg: $(Get-Process audiodg -EA SilentlyContinue | % { "$($_.Id) since $($_.StartTime.ToString('HH:mm:ss')) now $((Get-Date).ToString('HH:mm:ss'))" })"
  "  modules: $((tasklist /m EqualizerAPO.dll | Out-String).Trim() -replace '\s+', ' ')"
  $p.WaitForExit()
  foreach ($u in 'LocalService', 'NetworkService') { $f = "C:\Windows\ServiceProfiles\$u\AppData\Local\Temp\EqualizerAPO.log"; if (Test-Path $f) { "  log $u"; Get-Content $f -Tail 12 } }
  if (Test-Path C:\Windows\Temp\EqualizerAPO.log) { '  log win temp'; Get-Content C:\Windows\Temp\EqualizerAPO.log -Tail 12 }
}
$hp = Id '*Hi-Fi*'; "hp $hp"; Fx $hp; State 'before' $hp
& $v\vang-helper.exe setup $hp 1 | Out-Default; "helper exit $LASTEXITCODE"; Get-Content 'C:\Program Files\Vang\helper.json'
Fx $hp
reg query HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Audio; reg query 'HKCR\CLSID\{EACD2258-FCAC-4FF4-B36D-419E924A6D79}' /s; reg query 'HKCR\AudioEngine\AudioProcessingObjects\{EACD2258-FCAC-4FF4-B36D-419E924A6D79}' /s; reg query HKLM\SOFTWARE\EqualizerAPO /s
Set-ItemProperty HKLM:\SOFTWARE\EqualizerAPO EnableTrace 'true'
$cfg = 'C:\Program Files\EqualizerAPO\config'; Set-Content $cfg\Vang\vang.txt 'Preamp: -20 dB'
State 'after setup, -20 dB for all' $hp
Restart-Service Audiosrv -Force; Start-Sleep 2; State 'after another restart' $hp
Restart-Service AudioEndpointBuilder -Force; Start-Service Audiosrv; Start-Sleep 3; State 'after endpoint builder restart' $hp
New-Item -ItemType Directory -Force $v\download | Out-Null; Copy-Item $t\cable.zip $v\download\cable.zip
& $v\vang-helper.exe surround 2 | Out-Default; Get-Content 'C:\Program Files\Vang\helper.json'
$cab = Id 'CABLE Input*'; "cable $cab"; Fx $cab; State 'cable' $cab; State 'headphones again' $hp
Get-WinEvent -LogName 'Microsoft-Windows-Audio/Operational' -MaxEvents 25 -EA SilentlyContinue | % { "$($_.TimeCreated.ToString('HH:mm:ss')) $($_.Id) $($_.Message)" }
Get-WinEvent -FilterHashtable @{ LogName = 'Application'; Level = 1, 2, 3 } -MaxEvents 10 -EA SilentlyContinue | % { "$($_.TimeCreated.ToString('HH:mm:ss')) $($_.ProviderName) $($_.Message)" }
Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-CodeIntegrity/Operational' } -MaxEvents 10 -EA SilentlyContinue | % { "$($_.TimeCreated.ToString('HH:mm:ss')) CI $($_.Message)" }
exit 0
