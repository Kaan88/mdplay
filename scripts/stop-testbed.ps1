# Closes the testbed foobar2000 (only processes whose exe lives in the testbed dir): asks mdplay's
# window to close (which runs foobar2000's Exit), then force-kills as a last resort.
param([string]$Dir = "testbed")
$root = Split-Path -Parent $PSScriptRoot
if (-not [System.IO.Path]::IsPathRooted($Dir)) { $Dir = Join-Path $root $Dir }
$Dir = [System.IO.Path]::GetFullPath($Dir).TrimEnd([char]92, '/')
# Stopping needs no marker, but only ever a foobar2000 whose exe lives strictly inside this repo.
if (-not $Dir.StartsWith(([System.IO.Path]::GetFullPath($root).TrimEnd([char]92, '/')) + [char]92, [StringComparison]::OrdinalIgnoreCase)) { throw "$Dir is not inside the repository" }
$exe = Join-Path $Dir "foobar2000.exe"
$ps = Get-Process foobar2000 -ErrorAction SilentlyContinue | Where-Object { $_.Path -ieq $exe }
foreach ($p in $ps) {
    & (Join-Path $PSScriptRoot "post.ps1") -ProcessId $p.Id -Close 2>$null
    if (-not $p.WaitForExit(8000)) { Stop-Process -Id $p.Id -Force; Write-Host "force-killed $($p.Id)" } else { Write-Host "closed $($p.Id) cleanly" }
}
