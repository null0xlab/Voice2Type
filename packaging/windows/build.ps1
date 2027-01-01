param(
    [string]$MakeNsis = "makensis"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location $root
New-Item -ItemType Directory -Force -Path "$root\dist\windows" | Out-Null
cargo build --release
& $MakeNsis /V2 "$root\packaging\windows\voice2type.nsi"
if ($LASTEXITCODE -ne 0) { throw "NSIS failed with exit code $LASTEXITCODE" }
Get-ChildItem "$root\dist\windows\Voice2Type-Setup-*.exe" | ForEach-Object {
    "{0} ({1:N0} bytes)" -f $_.FullName, $_.Length
}
