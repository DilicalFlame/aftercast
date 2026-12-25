# Builds the installer with both programs in it, and latest.json, which tells installed copies
# about it, into target/ship. Needs TAURI_SIGNING_PRIVATE_KEY (docs/updates.md).
param([string]$notes = "", [string]$config = "")
$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $true
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$ship = "$root/target/ship"
New-Item -ItemType Directory -Force $ship | Out-Null

Push-Location "$root/app"
npm ci
npm run build
Pop-Location

Push-Location $PSScriptRoot
try {
    cargo build --release --locked -p aftercast
    Copy-Item "$root/target/release/aftercast.exe" $ship
    $configs = @("--config", "ship.json")
    if ($config) { $configs += @("--config", $config) }
    node "$root/app/node_modules/@tauri-apps/cli/tauri.js" build --ci @configs
} finally { Pop-Location }

$setup = Get-ChildItem "$root/target/release/bundle/nsis/*-setup.exe" | Sort-Object LastWriteTime | Select-Object -Last 1
$version = ($setup.Name -split "_")[1]
Copy-Item $setup "$ship/$($setup.Name)"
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
