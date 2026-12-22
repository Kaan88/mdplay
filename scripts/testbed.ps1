# Creates testbed\ (git-ignored): a portable copy of the PROGRAM files of a foobar2000 install
# (everything except profile\) with a fresh, empty profile\ in which mdplay is the selected user
# interface module. The source install is only read.
#
# foo_ui_std.dll (Default UI) is KEPT: foobar2000 2.26 refuses to start without it ("one or more of
# the installed components have been damaged"), even when another UI module is selected. mdplay is
# "the only UI" in the sense that it is the only one *selected*: profile\config.sqlite is seeded
# (scripts\seed\config.sqlite) with mdplay's GUID as the active module, so no "New user interface
# module(s) found" dialog and no Quick Appearance Setup appear.
#
#   .\scripts\testbed.ps1                     # testbed\, mdplay selected
#   .\scripts\testbed.ps1 -NoSeed             # empty profile: first start shows the Default UI Quick Setup
#   .\scripts\testbed.ps1 -Dest testbed-std -NoSeed
#   .\scripts\testbed.ps1 -RemoveDefaultUI    # demonstrates the failure above (do not use)
param(
    [string]$Source = (Join-Path $env:USERPROFILE "Desktop\foobar2000"),
    [string]$Dest = "testbed",
    [switch]$NoSeed,
    [switch]$RemoveDefaultUI
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not [System.IO.Path]::IsPathRooted($Dest)) { $Dest = Join-Path $root $Dest }
$Dest = [System.IO.Path]::GetFullPath($Dest).TrimEnd([char]92, '/')
$rootFull = [System.IO.Path]::GetFullPath($root).TrimEnd([char]92, '/')
$srcFull = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Source).TrimEnd([char]92, '/')
function Test-Inside([string]$child, [string]$parent) { $child.StartsWith($parent + [char]92, [StringComparison]::OrdinalIgnoreCase) }
# The destination gets deleted and recreated, so it must be unmistakably a throw-away directory.
if (-not (Test-Inside $Dest $rootFull)) { throw "refusing: -Dest must be strictly inside the repository ($rootFull), got $Dest" }
if ($Dest -ieq $srcFull -or (Test-Inside $Dest $srcFull) -or (Test-Inside $srcFull $Dest)) { throw "refusing: -Dest ($Dest) overlaps the source install ($srcFull)" }
if (-not (Test-Path (Join-Path $Source "foobar2000.exe"))) { throw "no foobar2000.exe in $Source" }
$marker = Join-Path $Dest ".mdplay-testbed"

if (Test-Path $Dest) {
    if (-not (Test-Path $marker)) { throw "refusing to delete ${Dest}: it has no .mdplay-testbed marker (not created by this script)" }
    $running = Get-Process foobar2000 -ErrorAction SilentlyContinue | Where-Object { -not $_.Path -or $_.Path.StartsWith($Dest + [char]92, [StringComparison]::OrdinalIgnoreCase) }
    if ($running) { throw "a foobar2000 from $Dest (or one whose path cannot be read) is running (pid $($running.Id)); close it first" }
    Remove-Item -Recurse -Force $Dest
}
New-Item -ItemType Directory -Force $Dest | Out-Null
Set-Content -Path $marker -Value "created by scripts/testbed.ps1; safe to delete" -Encoding ascii
Write-Host "Copying program files from $Source -> $Dest (no profile)"
# foo_out_upnp.dll (foobar2000's bundled UPnP output) is left out: it searches the network over
# SSDP (UDP 1900) at start, which makes Windows Firewall prompt for every new testbed path. The
# testbed starts without it and mdplay does not use it.
& robocopy $Source $Dest /E /XD profile /XF foo_out_upnp.dll /NFL /NDL /NJH /NJS /NP | Out-Null
if ($LASTEXITCODE -ge 8) { throw "robocopy failed ($LASTEXITCODE)" }
# robocopy returns 1 to 7 for success, which a CI step would report as its own failure.
$global:LASTEXITCODE = 0

$profile = Join-Path $Dest "profile"
New-Item -ItemType Directory -Force $profile | Out-Null
Set-Content -Path (Join-Path $Dest "portable_mode_enabled") -Value "" -NoNewline
if (-not $NoSeed) {
    Copy-Item (Join-Path $PSScriptRoot "seed\config.sqlite") (Join-Path $profile "config.sqlite")
    Write-Host "Seeded profile\config.sqlite (mdplay selected)"
}
if ($RemoveDefaultUI) {
    Remove-Item (Join-Path $Dest "components\foo_ui_std.dll") -Force
    Write-Host "Removed foo_ui_std.dll - foobar2000 will not start"
}
Write-Host "Testbed ready: $Dest"

# A 60 s stereo test file, digital silence (amplitude 0) so automated runs are inaudible.
Add-Type -TypeDefinition @"
using System; using System.IO;
public static class SineWav {
  public static void Write(string path, int seconds, double amp) {
    int rate = 44100, n = rate * seconds;
    using (var w = new BinaryWriter(File.Create(path))) {
      w.Write(new char[]{'R','I','F','F'}); w.Write(36 + n * 4); w.Write(new char[]{'W','A','V','E','f','m','t',' '});
      w.Write(16); w.Write((short)1); w.Write((short)2); w.Write(rate); w.Write(rate * 4); w.Write((short)4); w.Write((short)16);
      w.Write(new char[]{'d','a','t','a'}); w.Write(n * 4);
      for (int i = 0; i < n; i++) {
        w.Write((short)(amp * Math.Sin(2 * Math.PI * 440 * i / rate)));
        w.Write((short)(amp * Math.Sin(2 * Math.PI * 660 * i / rate)));
      }
    }
  }
}
"@
[SineWav]::Write((Join-Path $Dest "test_silent.wav"), 60, 0)
Write-Host "Wrote test_silent.wav"
