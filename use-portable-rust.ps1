# Activates the portable Rust toolchain for this project without touching system PATH.
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$env:RUSTUP_HOME = Join-Path $Root ".toolchain\rustup"
$env:CARGO_HOME  = Join-Path $Root ".toolchain\cargo"
$env:PATH        = "$(Join-Path $Root '.toolchain\cargo\bin');$env:PATH"
Write-Host "Portable Rust activated:" -ForegroundColor Green
& rustc --version
& cargo --version
