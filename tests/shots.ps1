# Renders mdplay's interface states to PNG with no window and no foobar2000, into the folder given
# (default ui-rs\target\shots), then checks every shot named in ui-rs\src\ui\shots.rs exists, is a
# PNG and is not empty. There is no pixel comparison: fonts differ between machines.
#
#   .\tests\shots.ps1 [-Out ui-rs\target\shots]
param([string]$Out = "ui-rs\target\shots")
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not [System.IO.Path]::IsPathRooted($Out)) { $Out = Join-Path $root $Out }
$src = Join-Path $root "ui-rs\src\ui\shots.rs"
$text = [regex]::Match((Get-Content $src -Raw), '(?s)const NAMES[^=]*=\s*\[(.*?)\];').Groups[1].Value
$names = [regex]::Matches($text, '"([^"]+)"') | ForEach-Object { $_.Groups[1].Value }
if (-not $names) { throw "found no names in $src" }

if (Test-Path $Out) { Get-ChildItem $Out -Filter *.png | Remove-Item -Force }
New-Item -ItemType Directory -Force $Out | Out-Null
$env:MDPLAY_SHOTS_DIR = $Out
Push-Location (Join-Path $root "ui-rs")
try {
    cargo test --release shots -- --nocapture
    if ($LASTEXITCODE -ne 0) { throw "the shot runner failed" }
} finally { Pop-Location; Remove-Item Env:\MDPLAY_SHOTS_DIR -ErrorAction SilentlyContinue }

$bad = @()
foreach ($n in $names) {
    $f = Join-Path $Out "$n.png"
    if (-not (Test-Path $f)) { $bad += "$n.png missing"; continue }
    $b = [System.IO.File]::ReadAllBytes($f)
    if ($b.Length -lt 1000 -or $b[0] -ne 0x89 -or $b[1] -ne 0x50 -or $b[2] -ne 0x4E -or $b[3] -ne 0x47) { $bad += "$n.png is empty or not a PNG" }
}
if ($bad) { throw ($bad -join "; ") }
Write-Host "$($names.Count) shots in $Out"
