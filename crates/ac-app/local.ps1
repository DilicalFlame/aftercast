# Opens this code as a release build, beside the installed Aftercast (`pnpm local` in the top folder).
# Builds only what changed since the last time. Its own identifier keeps the two apart.
$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $true
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$out = Join-Path $root "target\release"
$exe = Join-Path $out "aftercast-app.exe"
$stamp = Join-Path $out "local.stamp" # as old as the code in the last build that worked

Push-Location $root
try {
    $built = if ((Test-Path $exe) -and (Test-Path $stamp)) { (Get-Item $stamp).LastWriteTime } else { [datetime]::MinValue }
    $changed = git ls-files -co --exclude-standard | Where-Object { $_ -notmatch '^(docs|ad|ppt)/|^(?!Cargo)[^/]+$' } |
        Get-Item -ErrorAction SilentlyContinue | Where-Object LastWriteTime -gt $built | Select-Object -First 1
    if ($changed) {
        # Windows keeps the file of a running program. The app is closed by hand only. A session
        # that goes on without it (aftercast.exe) is in the way only when that program changed too.
        if (Get-Process aftercast-app -ErrorAction SilentlyContinue | Where-Object { $_.Path -and (Split-Path $_.Path) -eq $out }) {
            Write-Host "The local Aftercast is open. Close it and run this again to get the new build."
            exit 1
        }
        $start = Get-Date
        pnpm --dir app run build
        $env:TAURI_CONFIG = '{"identifier":"dev.aftercast.local"}'
        # The time goes to building again soon, not to the last bit of speed.
        $env:CARGO_PROFILE_RELEASE_LTO = "false"
        $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "16"
        cargo build --release --locked -p aftercast -p ac-app
        New-Item -ItemType File -Force $stamp | Out-Null
        (Get-Item $stamp).LastWriteTime = $start
    }
    Start-Process $exe
} finally { Pop-Location }
