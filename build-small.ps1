# Build the smallest possible release binary.
#
# This uses the nightly standard library with immediate-abort panics, which
# removes most of Rust's panic formatting machinery. It requires:
#
#   rustup toolchain install nightly
#   rustup component add rust-src --toolchain nightly
#
# The default `cargo build --release` still works on stable and produces a
# slightly larger binary. This script temporarily opts the manifest into the
# unstable panic strategy and always restores it afterwards.

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$manifest = Join-Path $root "Cargo.toml"
$original = Get-Content -LiteralPath $manifest -Raw

Push-Location $root
try {
    $patched = 'cargo-features = ["panic-immediate-abort"]' + "`n`n" +
        ($original -replace 'panic = "abort"', 'panic = "immediate-abort"')
    Set-Content -LiteralPath $manifest -Value $patched -NoNewline

    cargo +nightly build --release -Z build-std
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build failed"
    }

    $exe = Join-Path $root "target\release\rsfv.exe"
    $size = (Get-Item -LiteralPath $exe).Length
    Write-Host ("Built {0} ({1:N0} bytes)" -f $exe, $size)
}
finally {
    Set-Content -LiteralPath $manifest -Value $original -NoNewline
    Pop-Location
}
