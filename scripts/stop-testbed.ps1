# Closes the testbed foobar2000 (only processes whose exe lives in the testbed dir): asks mdplay's
# window to close (which runs foobar2000's Exit), then force-kills as a last resort.
param([string]$Dir = "testbed")
$root = Split-Path -Parent $PSScriptRoot
if (-not [System.IO.Path]::IsPathRooted($Dir)) { $Dir = Join-Path $root $Dir }
if (-not (Test-Path (Join-Path $Dir ".mdplay-testbed"))) { throw "$Dir is not a testbed created by scripts/testbed.ps1 (no .mdplay-testbed marker)" }
$exe = Join-Path $Dir "foobar2000.exe"
$ps = Get-Process foobar2000 -ErrorAction SilentlyContinue | Where-Object { $_.Path -ieq $exe }
foreach ($p in $ps) {
    & (Join-Path $PSScriptRoot "post.ps1") -ProcessId $p.Id -Close 2>$null
    if (-not $p.WaitForExit(8000)) { Stop-Process -Id $p.Id -Force; Write-Host "force-killed $($p.Id)" } else { Write-Host "closed $($p.Id) cleanly" }
}
