$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)
$env:Path = "$env:USERPROFILE\.cargo\bin;" + $env:Path
if (-not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = "2" }

function Invoke-Gate {
    param(
        [string]$Label,
        [scriptblock]$Step
    )
    & $Step
    if ($LASTEXITCODE -ne 0) {
        throw "$Label failed with exit code $LASTEXITCODE"
    }
    Write-Output "$Label ok"
}

Invoke-Gate "cargo fmt" { cargo fmt --all -- --check }
Invoke-Gate "comment lint" { cargo xtask lint-comments }
Invoke-Gate "cargo clippy" { cargo clippy --workspace --all-targets -- -D warnings }
Invoke-Gate "cargo test" { cargo test --workspace }
if (Get-Command cargo-deny -ErrorAction SilentlyContinue) {
    Invoke-Gate "cargo deny" { cargo deny check }
} else {
    throw "cargo-deny is not installed; install cargo-deny or add it to PATH before running the gates"
}
