# Starts the testbed foobar2000 for automated checks without disturbing the user: the mdplay window
# is created off-screen and never activated (MDPLAY_TEST_OFFSCREEN=1), nothing is focused.
# Prints the process id. Stop it with scripts\stop-testbed.ps1 (only ever touches the testbed).
param([string]$Dir = "testbed")
$root = Split-Path -Parent $PSScriptRoot
if (-not [System.IO.Path]::IsPathRooted($Dir)) { $Dir = Join-Path $root $Dir }
if (-not (Test-Path (Join-Path $Dir ".mdplay-testbed"))) { throw "$Dir is not a testbed created by scripts/testbed.ps1 (no .mdplay-testbed marker)" }
$exe = Join-Path $Dir "foobar2000.exe"
Remove-Item (Join-Path $Dir "profile\running") -Force -ErrorAction SilentlyContinue
$env:MDPLAY_TEST_OFFSCREEN = "1"
$p = Start-Process $exe -WindowStyle Hidden -PassThru
Remove-Item Env:\MDPLAY_TEST_OFFSCREEN
Start-Sleep 5
Write-Output $p.Id
