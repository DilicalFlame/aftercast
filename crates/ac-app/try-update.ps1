# Installs this version, lets it update itself to a made-up newer one, and takes it away again.
# It changes the PATH, the start menu and the aftercast:// links of whoever runs it, so it only
# runs on GitHub's own computers (.github/workflows/installer.yml).
$ErrorActionPreference = "Stop"
if (-not $env:GITHUB_ACTIONS) { throw "Only on a computer that is thrown away afterwards" }
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$ship = "$root/target/ship"
$try = "$root/target/try"
$dir = "$env:LOCALAPPDATA/Aftercast"
$aftercastHome = "$HOME/aftercast"
New-Item -ItemType Directory -Force $try | Out-Null

function Check($what, $ok) { if ($ok) { "ok    $what" } else { throw "FAILED: $what" } }
function Wait-Until($what, $seconds, $is) {
    for ($i = 0; $i -lt $seconds; $i++) { if (& $is) { return "ok    $what" }; Start-Sleep 1 }
    throw "FAILED: $what, not after $seconds seconds"
}
function UserPath { [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment").GetValue("Path", "", "DoNotExpandEnvironmentNames") }
function Version { (Get-Item "$dir/aftercast-app.exe").VersionInfo.ProductVersion }

Push-Location "$root/app"; pnpm install --frozen-lockfile; Pop-Location
node "$root/app/node_modules/@tauri-apps/cli/tauri.js" signer generate --ci -f -p "" -w "$try/key" | Out-Null
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content "$try/key" -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
function Build($version) {
    $over = @{ plugins = @{ updater = @{
        pubkey = (Get-Content "$try/key.pub" -Raw).Trim()
        endpoints = @("http://127.0.0.1:8123/latest.json")
        dangerousInsecureTransportProtocol = $true
    } } }
    if ($version) { $over.version = $version }
    $over | ConvertTo-Json -Depth 5 | Set-Content "$try/over.json"
    & "$PSScriptRoot/ship.ps1" -config "$try/over.json" -notes "A test"
}
Build ""
$first = Get-Item "$ship/*-setup.exe"
$had = ($first.Name -split "_")[1]
Move-Item $first "$try/first-setup.exe"
Build "99.0.0"
$latest = Get-Content "$ship/latest.json" -Raw | ConvertFrom-Json
$latest.platforms."windows-x86_64".url = "http://127.0.0.1:8123/Aftercast_99.0.0_x64-setup.exe"
$latest | ConvertTo-Json -Depth 5 | Set-Content "$ship/latest.json"
$server = Start-Process python -ArgumentList "-m", "http.server", "8123", "--bind", "127.0.0.1", "--directory", "`"$ship`"" -PassThru -WindowStyle Hidden

"-- install"
Start-Process "$try/first-setup.exe" "/S" -Wait
Check "both programs" ((Test-Path "$dir/aftercast-app.exe") -and (Test-Path "$dir/aftercast.exe"))
Check "no terminal app unless asked for" (-not (Test-Path "$dir/aftercast-tui.exe"))
Start-Process "$try/first-setup.exe" "/S /TUI=1" -Wait
Check "the terminal app when asked for" (& "$dir/aftercast-tui.exe" --version)
Check "the version" ((Version) -eq $had)
Check "the path" ((UserPath) -split ";" -contains (Get-Item $dir).FullName)
Check "the links" ((Get-ItemProperty "HKCU:/Software/Classes/aftercast/shell/open/command")."(default)" -like "*aftercast-app.exe*")
& "$dir/aftercast.exe" init | Out-Null
Set-Content "$aftercastHome/mine.txt" "mine"
$config = Get-FileHash "$aftercastHome/aftercast.toml"

"-- update, with the command line still in use"
$info = [Diagnostics.ProcessStartInfo]::new("$dir/aftercast.exe", "mcp")
$info.RedirectStandardInput = $true; $info.RedirectStandardOutput = $true; $info.UseShellExecute = $false
$mcp = [Diagnostics.Process]::Start($info)
Start-Sleep 2
Check "mcp runs" (-not $mcp.HasExited)
# WebView2 leaves the environment variable aside in a program run as administrator, as here.
$key = "HKLM:/SOFTWARE/Policies/Microsoft/Edge/WebView2/AdditionalBrowserArguments"
New-Item $key -Force | Out-Null
Set-ItemProperty $key "aftercast-app.exe" "--remote-debugging-port=9223"
$app = Start-Process "$dir/aftercast-app.exe" -PassThru
node "$PSScriptRoot/try-update.mjs"
if ($LASTEXITCODE) { throw "FAILED: the page did not update it" }
Wait-Until "the old one ended" 30 { $app.HasExited }
Wait-Until "the new version" 90 { (Test-Path "$dir/aftercast-app.exe") -and (Version) -eq "99.0.0" }
Wait-Until "it opened again" 60 { Get-Process aftercast-app -ErrorAction Ignore }
Check "mcp went on" (-not $mcp.HasExited)
Check "the command line is there" (& "$dir/aftercast.exe" --version)
Check "the terminal app came along" ((Get-FileHash "$dir/aftercast-tui.exe").Hash -eq (Get-FileHash "$ship/aftercast-tui.exe").Hash)
Check "the home is as it was" ((Get-Content "$aftercastHome/mine.txt") -eq "mine" -and (Get-FileHash "$aftercastHome/aftercast.toml").Hash -eq $config.Hash)
$mcp.Kill(); $server.Kill()
Get-Process aftercast-app | Stop-Process -Force
Start-Sleep 2

"-- remove"
Start-Process "$ship/Aftercast_99.0.0_x64-setup.exe" "/S /TUI=0" -Wait
Check "the terminal app can be taken out" (-not (Test-Path "$dir/aftercast-tui.exe"))
Start-Process "$dir/uninstall.exe" "/S" -Wait
Wait-Until "the programs are gone" 30 { -not (Test-Path "$dir/aftercast-app.exe") -and -not (Test-Path "$dir/aftercast.exe") }
Wait-Until "the folder is gone" 30 { -not (Test-Path $dir) }
Check "the path is as it was" (-not ((UserPath) -like "*Aftercast*"))
Check "the links are gone" (-not (Test-Path "HKCU:/Software/Classes/aftercast"))
Check "the home is still there" (Test-Path "$aftercastHome/mine.txt")
"ALL GREEN"
