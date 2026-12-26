# Builds the look of the installer (crates/ac-setup) for the bundler, which runs this just
# before it. 32-bit, as every NSIS installer is, and with nothing else needed beside it.
$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $true
rustup target add i686-pc-windows-msvc
$env:CARGO_TARGET_I686_PC_WINDOWS_MSVC_RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --locked -p ac-setup --target i686-pc-windows-msvc --manifest-path "$PSScriptRoot/../../Cargo.toml"
