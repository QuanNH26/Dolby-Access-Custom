<#
  Installs and uses Vellotone on a clean Windows machine the way a person would, and checks what really happens to the sound.
  For the GitHub runner (administrator, no permission prompts, no sound card): a virtual Hi-Fi cable plays the part of the headphones,
  its far end tells what they receive. It changes the PC's sound set-up: do not run it on your own PC.
#>
$ErrorActionPreference = 'Stop'
$app = Split-Path $PSScriptRoot; $root = Split-Path $app; $out = Join-Path $PSScriptRoot 'out'; $t = Join-Path $env:RUNNER_TEMP 'vellotone'
if (-not $env:GITHUB_ACTIONS) { throw 'Only for the GitHub runner' }
New-Item -ItemType Directory -Force $out, $t | Out-Null
$script:bad = 0
function Say($m) { Write-Host "`n== $m" -ForegroundColor Cyan }
function Check($what, $ok, $detail = '') { if ($ok) { Write-Host "  ok    $what $detail" } else { $script:bad++; Write-Host "  FAIL  $what $detail" -ForegroundColor Red } }
function WaitFor([scriptblock]$c, $secs = 20) { $e = (Get-Date).AddSeconds($secs); while ((Get-Date) -lt $e) { if (& $c) { return $true }; Start-Sleep -Milliseconds 300 }; return $false }
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Shot($name) {
  try {
    $b = [Windows.Forms.SystemInformation]::VirtualScreen; $i = New-Object Drawing.Bitmap $b.Width, $b.Height
    $g = [Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.X, $b.Y, 0, 0, $i.Size); $i.Save("$out\$name.png"); $g.Dispose(); $i.Dispose()
  } catch { Write-Host "  no picture ${name}: $_" }
}
$R = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render'
$N = '{a45c254e-df1c-4efd-8020-67d146a850e0},2'; $I = '{b3f8fa53-0004-438e-9003-51a46e139bfc},6'
function SetProp($guid, $name, $value) {
  $k = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey("SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render\$guid\Properties", 'ReadWriteSubTree', 'SetValue, QueryValues')
  $k.SetValue($name, $value, 'String'); $k.Close()
}
function Fx($guid) { $k = Get-Item "$R\{$guid}\FxProperties" -ErrorAction SilentlyContinue; if ($k) { ($k.GetValueNames() | Where-Object { $_ -like '{d04e05a6*' } | ForEach-Object { "$($_.Split(',')[1])=$($k.GetValue($_))" }) -join ' ' } }

Say 'Tools for the test'
Set-Location $app
cargo build --release -p vellotone-core --example listen; if ($LASTEXITCODE) { throw 'listen did not build' }
$listen = (Get-ChildItem "$app\target\release\examples\listen.exe").FullName
function Listen { & $listen @args }
Push-Location $t; npm init -y | Out-Null; npm install playwright-core@1 2>&1 | Select-Object -Last 1; Pop-Location

# the same app, but its updates come from this machine, signed with a key made for this run, and the test can reach its pages
tauri signer generate --ci --force -p '' -w "$t\test.key" | Out-Null
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content "$t\test.key" -Raw; $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ''
@{ plugins = @{ updater = @{ pubkey = (Get-Content "$t\test.key.pub" -Raw).Trim(); endpoints = @('http://127.0.0.1:8099/latest.json'); dangerousInsecureTransportProtocol = $true } } } | ConvertTo-Json -Depth 5 | Set-Content "$t\test.json"
$env:VELLOTONE_TEST_PORT = '9333'
Set-Location "$app\src-tauri"; tauri build --bundles nsis --config "$t\test.json"; if ($LASTEXITCODE) { throw 'test build failed' }; Set-Location $app
Copy-Item (Get-Item "$app\target\release\bundle\nsis\*-setup.exe" | Sort-Object LastWriteTime | Select-Object -Last 1) "$t\setup.exe"

$sig = Get-Content (Get-Item "$app\target\release\bundle\nsis\*-setup.exe.sig" | Sort-Object LastWriteTime | Select-Object -Last 1) -Raw
Check 'the signature belongs to its key' (& "$app\same-key.ps1" $sig (Get-Content "$t\test.key.pub" -Raw))
Check 'and not to another one' (-not (& "$app\same-key.ps1" $sig (Get-Content "$app\src-tauri\tauri.conf.json" -Raw | ConvertFrom-Json).plugins.updater.pubkey))

Say 'Making the update key'
# a stand-in for GitHub's command line writes down what it is given
$fake = "$t\fake"; New-Item -ItemType Directory -Force "$fake\a home" | Out-Null
'using System; using System.IO; class G { static int Main(string[] a) { var d = AppDomain.CurrentDomain.BaseDirectory; File.AppendAllText(d + "calls.txt", string.Join(" ", a) + "\n"); if (a[1] == "set") File.WriteAllText(d + "secret.txt", Console.In.ReadToEnd()); return 0; } }' | Set-Content "$fake\gh.cs"
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo "/out:$fake\gh.exe" "$fake\gh.cs"
$was = $env:USERPROFILE, $env:PATH; $env:USERPROFILE = "$fake\a home"; $env:PATH = "$fake;$env:PATH"
foreach ($n in 1, 2) { powershell -NoProfile -ExecutionPolicy Bypass -File "$root\tools\make-update-key.ps1"; Check "run $n ends well" ($LASTEXITCODE -eq 0) }
$env:USERPROFILE, $env:PATH = $was
$made = Get-Content "$fake\a home\.vellotone\updater.key" -Raw
Check 'GitHub gets the private half' ($made -and (Get-Content "$fake\secret.txt" -Raw).Trim() -eq $made.Trim()) ((Get-Content "$fake\calls.txt") -join ' | ')
Check 'the public half lies next to the script' (Test-Path "$root\tools\updater.key.pub")

Say 'Headphones to test with'
Set-Service Audiosrv -StartupType Automatic; Start-Service AudioEndpointBuilder; Start-Service Audiosrv
curl.exe -fsSL --retry 4 -o $t\hifi.zip https://download.vb-audio.com/Download_CABLE/HiFiCableAsioBridgeSetup_v1007.zip; Expand-Archive $t\hifi.zip $t\hifi -Force
# drivers install without a question when their publisher is trusted (a person would click "Install")
curl.exe -fsSL --retry 4 -o $t\cable.zip https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack45.zip; Expand-Archive $t\cable.zip $t\cable -Force
$store = [Security.Cryptography.X509Certificates.X509Store]::new('TrustedPublisher', 'LocalMachine'); $store.Open('ReadWrite')
Get-ChildItem $t\cable, $t\hifi -Recurse -Include *.cat, *.sys | ForEach-Object { $c = (Get-AuthenticodeSignature $_.FullName).SignerCertificate; if ($c) { $store.Add($c) } }; $store.Close()
$h = Get-ChildItem $t\hifi -Recurse -Filter '*Setup*.exe' | Select-Object -First 1
$p = Start-Process $h.FullName -ArgumentList '-i', '-h' -PassThru -WorkingDirectory $h.DirectoryName; if (-not $p.WaitForExit(90000)) { $p.Kill() }
Check 'virtual cable is there' (WaitFor { Get-ChildItem $R -ErrorAction SilentlyContinue | Where-Object { (Get-ItemProperty "$($_.PSPath)\Properties").$I -like '*Hi-Fi*' } } 30)
$hp = (Get-ChildItem $R | Where-Object { (Get-ItemProperty "$($_.PSPath)\Properties").$I -like '*Hi-Fi*' } | Select-Object -First 1).PSChildName
$id = $hp; $hp = $id.Trim('{}').ToLower()
# the driver's installer can still be writing its own names, so look whether ours stay
$named = $false; foreach ($try in 1..5) {
  SetProp $id $N 'Headphones'; SetProp $id $I 'Test Headphones'; Restart-Service Audiosrv -Force; Start-Sleep 3
  $named = "$(Listen devices)" -like '*"name":"Test Headphones","kind":"headphones"*'; if ($named) { break }
}
"headphones: $hp"; Listen devices; Check 'it counts as headphones' $named
# this test (not the app) listens at the far end of the cable, which Windows counts as a microphone
foreach ($k in 'HKLM', 'HKCU') { foreach ($s in '', '\NonPackaged') { $c = "${k}:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone$s"; New-Item $c -Force -ErrorAction SilentlyContinue | Out-Null; Set-ItemProperty $c Value Allow } }
Get-ChildItem ($R -replace 'Render', 'Capture') | ForEach-Object { $q = Get-ItemProperty "$($_.PSPath)\Properties"; "recording device: $($q.$I) state $((Get-ItemProperty $_.PSPath).DeviceState)" }
$q = Start-Process $listen -ArgumentList 'play', $hp, 0, 1000, -20, 5 -PassThru -NoNewWindow; Start-Sleep 2
$far = Listen record Hi-Fi 1; Check 'the far end can be heard' ($LASTEXITCODE -eq 0 -and [double]("$far".Split(' ')[0]) -gt -60) "$far"
"loopback: $(Listen loop $hp 1)"; $q.WaitForExit()
$fxBefore = Fx $hp
schtasks /create /tn 'Dolby Access Custom Guard' /tr 'cmd /c rem' /sc onlogon /f | Out-Null      # left over from the app before

Say 'Setup, the way a person runs it'
$exe = "$env:LOCALAPPDATA\Vellotone\vellotone.exe"
$p = Start-Process "$t\setup.exe" -PassThru; Start-Sleep 5; Shot '01-setup'
$sh = New-Object -ComObject WScript.Shell
[void]$sh.AppActivate($p.Id); Start-Sleep -Milliseconds 400
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class Ui {
  delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32")] static extern bool EnumWindows(P p, IntPtr l); [DllImport("user32")] static extern bool EnumChildWindows(IntPtr w, P p, IntPtr l);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid); [DllImport("user32")] static extern IntPtr PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static bool Click(int pid, string text) { bool hit = false;
    EnumWindows((h, l) => { uint q; GetWindowThreadProcessId(h, out q); if (q == pid) EnumChildWindows(h, (c, m) => { var s = new StringBuilder(200); GetWindowText(c, s, 200); if (!hit && s.ToString() == text) { hit = true; PostMessage(c, 0xF5, IntPtr.Zero, IntPtr.Zero); } return true; }, IntPtr.Zero); return true; }, IntPtr.Zero); return hit; }
}
'@
Check 'Options button' ([Ui]::Click($p.Id, 'Options')); Start-Sleep 1; Shot '02-setup-options'
Check 'Install button' ([Ui]::Click($p.Id, 'Install'))
foreach ($n in 1..8) { Start-Sleep -Milliseconds 500; if ($n -in 2, 4) { Shot "03-setup-progress-$n" } }
Check 'setup finishes by itself' ($p.WaitForExit(90000)) "code $($p.ExitCode)"
Check 'the app opens after setup' (WaitFor { Get-Process vellotone -ErrorAction SilentlyContinue } 15)
Add-Type 'using System; using System.Runtime.InteropServices; public static class Win { [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t); [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h); public static bool Shows(string t) { var h = FindWindow(null, t); return h != IntPtr.Zero && IsWindowVisible(h); } }'
$t0 = Get-Date; Check 'its window shows' (WaitFor { [Win]::Shows('Vellotone') } 60) ("after {0:N1} s" -f ((Get-Date) - $t0).TotalSeconds)
Start-Sleep 1; Shot '04-first-open'
Check 'program is in the user folder' (Test-Path $exe)
"installed size: {0:N1} MB" -f ((Get-ChildItem "$env:LOCALAPPDATA\Vellotone" -Recurse | Measure-Object Length -Sum).Sum / 1MB)

Say 'No way to listen'
# Security tools count every WASAPI recording as microphone use, also when it only reads a playback device back. All of them need
# IAudioCaptureClient, so its id must not be in any program that ships. (The test's own listener has it: that shows the search works.)
$iid = -join ([byte[]](0x64,0xBD,0xAD,0xC8,0x1E,0xE7,0xA0,0x48,0xA4,0xDE,0x18,0x5C,0x39,0x5C,0xD3,0x17) | ForEach-Object { [char]$_ })
function Has($file, $text) { [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($file)).IndexOf($text, [StringComparison]::OrdinalIgnoreCase) -ge 0 }
$ours = @($exe, "$env:LOCALAPPDATA\Vellotone\vellotone-helper.exe", "$env:LOCALAPPDATA\Vellotone\sound\VellotoneLink.dll")
Check 'the search finds the test''s listener' (Has $listen $iid)
foreach ($f in $ours) { Check "$(Split-Path $f -Leaf) cannot record" (-not (Has $f $iid)); Check "$(Split-Path $f -Leaf) needs no Visual C++ runtime" (-not (Has $f 'vcruntime140')) }

Say 'Using it'
New-Item HKLM:\SOFTWARE\EqualizerAPO -Force | Out-Null; Set-ItemProperty HKLM:\SOFTWARE\EqualizerAPO EnableTrace 'true'      # the sound engine writes down what it does
# started again by the test, so that the test can look into its window
& $exe --quit; [void](WaitFor { -not (Get-Process vellotone -ErrorAction SilentlyContinue) } 10)
Check '--quit closes the app' (-not (Get-Process vellotone -ErrorAction SilentlyContinue))
# the page's own processes end a little later; the look-in below needs new ones
[void](WaitFor { -not (Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object CommandLine -like '*quannh26.vellotone*') } 20)
Start-Process $exe
$env:NODE_PATH = "$t\node_modules"; $env:HP = $hp; $env:LISTEN = $listen; $env:OUT = $out; $env:NEXT_SETUP = "$t\setup.exe"; $env:TEST_KEY = "$t\test.key"; $env:T = $t
node "$PSScriptRoot\windows.cjs"; $script:bad += $LASTEXITCODE
Shot '20-end'
# by file name: this test's own listener is recorded too, and its folder can carry the app's name
$mic = @(Get-ChildItem 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone' -Recurse -ErrorAction SilentlyContinue | ForEach-Object PSChildName)
"microphone use on this PC: $($mic -join ', ')"
Check 'nothing recorded as microphone use' (-not ($mic -match '(^|#)vellotone[^#]*$'))
Check 'the older app''s task is off' ((Get-ScheduledTask 'Dolby Access Custom Guard').State -eq 'Disabled')
"effects while on: $(Fx $hp)"
$run = Get-Process vellotone -ErrorAction SilentlyContinue; if ($run) { "memory in the tray: {0:N0} MB" -f ($run[0].PrivateMemorySize64 / 1MB) }
Copy-Item "$env:APPDATA\Vellotone\activity.log", 'C:\Program Files\Vellotone\helper.json', "$env:APPDATA\Vellotone\settings.json", 'C:\Program Files\EqualizerAPO\config\Vellotone\vellotone.txt' $out -ErrorAction SilentlyContinue

Say 'Uninstall'
$p = Start-Process "$env:LOCALAPPDATA\Vellotone\uninstall.exe" -ArgumentList '/S' -PassThru; [void]$p.WaitForExit(90000)
Check 'program is gone' (WaitFor { -not (Test-Path $exe) } 90)
Check 'the plug-in is gone' (-not (Test-Path 'C:\Program Files\EqualizerAPO\config\VST\VellotoneLink.dll'))
Check 'helper folder is gone' (WaitFor { -not (Test-Path 'C:\Program Files\Vellotone') } 30)
Check 'the device has its own effects back' ((Fx $hp) -eq $fxBefore) "[$(Fx $hp)] before [$fxBefore]"
Check 'the sound engine is gone' (-not (Test-Path 'C:\Program Files\EqualizerAPO\EqualizerAPO.dll'))
Check 'no task is left' (-not (Get-ScheduledTask 'Vellotone device helper' -ErrorAction SilentlyContinue))
Check 'the older app''s task is back on' ((Get-ScheduledTask 'Dolby Access Custom Guard').State -ne 'Disabled')
Check 'no start entry is left' (-not (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').Vellotone)
Check 'Windows Audio runs' ((Get-Service Audiosrv).Status -eq 'Running')
Write-Host "`n$script:bad problem(s)"; exit [Math]::Min($script:bad, 1)
