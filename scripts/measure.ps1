# Measures a testbed foobar2000 running mdplay: CPU time over a window in each state, and memory.
# Off-screen, silent, posted messages only. Closes the instance it starts. Never touches anything
# outside testbed\ (the owner's foobar2000 is not involved).
#
#   .\scripts\measure.ps1 [-Seconds 45] [-Dir testbed]
#
# CPU is the process's total processor time (all threads) gained over -Seconds, as a percent of one
# core. The budget (docs/PLAN.md) is that stopped, paused and minimized cost nothing: compare the
# figures with an idle foobar2000 of the same build, where a few ms over the window is noise.
param([int]$Seconds = 45, [string]$Dir = "testbed")
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not [System.IO.Path]::IsPathRooted($Dir)) { $Dir = Join-Path $root $Dir }
$exe = Join-Path $Dir "foobar2000.exe"
$wav = Join-Path $Dir "test_silent.wav"

$id = [int](& (Join-Path $PSScriptRoot "start-testbed.ps1") -Dir $Dir)
try {
    $p = Get-Process -Id $id -ErrorAction Stop
    # The /play, /pause and /stop below go to whichever instance owns this profile. Only continue if
    # the process we started is alive and is the testbed's own exe (so it did not hand over to
    # another foobar2000 and exit).
    if ($p.HasExited -or $p.Path -ine $exe) { throw "the testbed instance is not running as itself; sending nothing" }
    Start-Sleep 5   # startup settles
    $rows = @()
    function Measure-State([string]$name) {
        $p.Refresh(); $c0 = $p.TotalProcessorTime.TotalMilliseconds
        Start-Sleep $Seconds
        $p.Refresh(); $c1 = $p.TotalProcessorTime.TotalMilliseconds
        $script:rows += [pscustomobject]@{
            State = $name
            CpuMs = [math]::Round($c1 - $c0)
            CpuPercent = [math]::Round(($c1 - $c0) / ($Seconds * 1000) * 100, 2)
            PrivateMiB = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
        }
    }
    Measure-State "stopped"
    & $exe /play $wav; Start-Sleep 3
    Measure-State "playing"
    & $exe /pause; Start-Sleep 2
    Measure-State "paused"
    & $exe /play $wav; Start-Sleep 2   # resume
    & (Join-Path $PSScriptRoot "post.ps1") -ProcessId $id -Raw 0x112 -Wp 0xF020   # SC_MINIMIZE
    Start-Sleep 2
    Measure-State "playing, minimized"
    & $exe /stop; Start-Sleep 2
    Measure-State "stopped, minimized"
    $rows | Format-Table -AutoSize | Out-String | Write-Host
} finally {
    & (Join-Path $PSScriptRoot "stop-testbed.ps1") -Dir $Dir
}
