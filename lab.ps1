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
$F = '{d04e05a6-594b-4fb6-a80d-01af5eed7d1d}'; $M = '{d3993a3f-99c2-4402-b5ec-a92a0367664b}'; $D = '{C18E2F7E-933D-4965-B7D1-1EEF228D2AF3}'
function Mode($g, $a, $b) {
  Stop-Service Audiosrv -Force; Start-Sleep 1
  $k = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey("SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\{$g}\FxProperties", 'ReadWriteSubTree', 'SetValue, QueryValues')
  foreach ($n in $k.GetValueNames()) { $k.DeleteValue($n) }
  $k.SetValue("$F,$a", '{EACD2258-FCAC-4FF4-B36D-419E924A6D79}', 'String'); $k.SetValue("$F,$b", '{EC1CC9CE-FAED-4822-828A-82A81A6F018F}', 'String')
  foreach ($n in $a, $b) { if ($n -ge 5) { $k.SetValue("$M,$n", [string[]]@($D), 'MultiString') } }; $k.Close(); Start-Service Audiosrv; Start-Sleep 2
}
function Quick($title, $g, $far) {
  $p = Start-Process $listen -ArgumentList 'play', $g, 0, 1000, -20, 4 -PassThru -WindowStyle Hidden; Start-Sleep 1.2
  "== $title | loop $(& $listen loop $g 1) | far $(& $listen record $far 1) | $((tasklist /m EqualizerAPO.dll | Out-String).Trim() -replace '\s+', ' ')"; $p.WaitForExit()
}
Mode $hp 1 2
New-Item -ItemType Directory -Force $v\download | Out-Null; Copy-Item $t\cable.zip $v\download\cable.zip
& $v\vang-helper.exe surround 2 | Out-Default
$cab = Id 'CABLE Input*'
function Try-Play($title) { foreach ($n in 1..2) {
  "== $title"; $p = Start-Process $listen -ArgumentList 'play', $cab, 4, 1000, -20, 5 -PassThru -NoNewWindow; Start-Sleep 1.5
  "  cable loop $(& $listen loop $cab 1)"; "  headphones loop $(& $listen loop $hp 1)"; $p.WaitForExit(); "  play exit $($p.ExitCode)" } }
Set-Content "C:\Program Files\EqualizerAPO\config\Vang\vang.txt" '# none'
Try-Play 'no app, no filters'
New-Item -ItemType Directory -Force $env:APPDATA\Vang | Out-Null
"{`"onboarded`":true,`"on`":true,`"devices`":{`"$hp`":{`"name`":`"x`",`"on`":true,`"profile`":`"music`",`"tone`":`"Off`"}},`"surround`":true,`"surround_apps`":[],`"start_with_windows`":false,`"ask_new`":false,`"auto_download`":false,`"theme`":`"system`",`"last_version`":`"2.0.0`"}" | Set-Content $env:APPDATA\Vang\settings.json
$a = Start-Process $v\vang.exe -ArgumentList '--hidden' -PassThru; Start-Sleep 5
Get-Content "C:\Program Files\EqualizerAPO\config\Vang\vang.txt" | % { $_.Substring(0, [Math]::Min(150, $_.Length)) }
Try-Play 'with the app'
Get-Content $env:APPDATA\Vang\activity.log
Get-Content C:\Windows\ServiceProfiles\LocalService\AppData\Local\Temp\EqualizerAPO.log | ? { $_ -notmatch 'TRACE' } | select -First 20
exit 0
