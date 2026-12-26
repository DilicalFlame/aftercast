# Builds the installer into target/ship: the app, the aftercast command, and the terminal app for
# those who tick it. With TAURI_SIGNING_PRIVATE_KEY (docs/updates.md) it is signed, and
# latest.json, which tells installed copies about it, is made too.
param([string]$notes = "", [string]$config = "")
$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $true
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$ship = "$root/target/ship"
New-Item -ItemType Directory -Force $ship | Out-Null

Push-Location "$root/app"
pnpm install --frozen-lockfile
pnpm run build
Pop-Location

Push-Location $PSScriptRoot
try {
    cargo build --release --locked -p aftercast -p ac-tui
    Copy-Item "$root/target/release/aftercast.exe", "$root/target/release/aftercast-tui.exe" $ship
    $configs = @("--config", "ship.json")
    if (-not $env:TAURI_SIGNING_PRIVATE_KEY) {
        '{ "bundle": { "createUpdaterArtifacts": false } }' | Set-Content "$ship/unsigned.json"
        $configs += @("--config", "$ship/unsigned.json")
    }
    if ($config) { $configs += @("--config", $config) }
    node "$root/app/node_modules/@tauri-apps/cli/tauri.js" build --ci @configs
} finally { Pop-Location }

$setup = Get-ChildItem "$root/target/release/bundle/nsis/*-setup.exe" | Sort-Object LastWriteTime | Select-Object -Last 1
$version = ($setup.Name -split "_")[1]
Copy-Item $setup "$ship/$($setup.Name)"
if (-not $env:TAURI_SIGNING_PRIVATE_KEY) {
    "The installer: $ship/$($setup.Name)"
    return
}
@{
    version = $version
    notes = $notes
    pub_date = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = @{
        "windows-x86_64" = @{
            signature = (Get-Content "$setup.sig" -Raw).Trim()
            url = "https://github.com/DilicalFlame/aftercast/releases/download/v$version/$($setup.Name)"
        }
    }
} | ConvertTo-Json -Depth 5 | Set-Content "$ship/latest.json"
Get-ChildItem $ship
