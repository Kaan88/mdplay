# Measures a testbed with mdplay against the same testbed on Default UI: the time until the main
# window shows, the shim's ui_init and group lines, and CPU time and private bytes stopped, playing
# and paused, over a playlist of -Items items. Run it on a testbed of its own:
#
#   .\scripts\testbed.ps1 -Dest testbed-p7
#   .\scripts\install.ps1 -Target testbed-p7
#   .\scripts\test-wavs.ps1 -Count 24 -Albums 6 -Seconds 240 -Dir testbed-p7\tracks
#   .\scripts\vs-dui.ps1 -Dir testbed-p7 -Items 20000 [-Seconds 20] [-Starts 3] [-Runs 2]
# Add -CheckFirstFrame to verify paint and drop setup order on each mdplay start.
#
# Every foobar2000 process runs on a desktop of its own that is never shown, so no window reaches
# the screen and nothing takes focus (rule 7); /add, /play, /pause, /stop and /exit are started on
# that desktop too. With -Items above 0 the testbed's playlists are removed and a playlist of that
# many items is made again; -Items 0 keeps whatever is there. The Default UI side is a copy of
# -Dir made after that, without foo_ui_mdplay, deleted at the end. -Runs alternates the two sides,
# so a busy machine weighs on both alike. The window is looked for about every 16 ms (the timer's
# resolution), so a window time is good to about 16 ms. Windows PowerShell 5 (powershell.exe).
param([Parameter(Mandatory)][string]$Dir, [int]$Items = 20000, [int]$Seconds = 20, [int]$Starts = 3,
      [int]$Runs = 1, [switch]$CheckFirstFrame)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not [System.IO.Path]::IsPathRooted($Dir)) { $Dir = Join-Path $root $Dir }
$md = [System.IO.Path]::GetFullPath($Dir).TrimEnd([char]92, '/')
$rootFull = [System.IO.Path]::GetFullPath($root).TrimEnd([char]92, '/')
if (-not $md.StartsWith($rootFull + [char]92, [StringComparison]::OrdinalIgnoreCase)) { throw "$md is not inside the repository" }
if (-not (Test-Path (Join-Path $md ".mdplay-testbed"))) { throw "$md is not a testbed made by scripts\testbed.ps1" }
if (-not (Test-Path (Join-Path $md "profile\user-components-x64\foo_ui_mdplay"))) { throw "mdplay is not installed in $md (scripts\install.ps1 -Target ...)" }
$du = $md + "-dui"
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Hd {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct SI { public int cb; public string r; public string desk; public string title; public int x,y,w,h,cx,cy,fill,flags; public short show, r2; public IntPtr r3, i, o, e; }
  [StructLayout(LayoutKind.Sequential)] public struct PI { public IntPtr hp, ht; public int pid, tid; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)] public static extern IntPtr CreateDesktop(string name, IntPtr d, IntPtr m, int f, uint access, IntPtr sa);
  [DllImport("user32.dll")] public static extern bool CloseDesktop(IntPtr h);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool CreateProcess(string app, StringBuilder cmd, IntPtr pa, IntPtr ta, bool inh, int flags, IntPtr env, string dir, ref SI si, out PI pi);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr d, P f, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder b, int n);
  [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint cmd);
  // A main window: owned by no other window and not a dialog, so a dialog on a first start is not
  // taken for it.
  static bool IsMain(IntPtr h) { var b = new StringBuilder(256); GetClassName(h, b, 256);
    return GetWindow(h, 4) == IntPtr.Zero && b.ToString() != "#32770"; }
  public static int Start(string desk, string exe, string args, string dir) {
    var si = new SI(); si.cb = Marshal.SizeOf(si); si.desk = desk;
    PI pi; var cmd = new StringBuilder("\"" + exe + "\" " + args);
    if (!CreateProcess(null, cmd, IntPtr.Zero, IntPtr.Zero, false, 0, IntPtr.Zero, dir, ref si, out pi)) throw new Exception("CreateProcess " + Marshal.GetLastWin32Error());
    CloseHandle(pi.hp); CloseHandle(pi.ht); return pi.pid;
  }
  public static bool HasWindow(IntPtr d, int pid) { bool f = false;
    EnumDesktopWindows(d, (h, l) => { uint q; GetWindowThreadProcessId(h, out q); if (q == pid && IsWindowVisible(h) && IsMain(h)) { f = true; return false; } return true; }, IntPtr.Zero);
    return f; }
}
"@
$desk = "mdplay-measure-" + $PID
$hd = [Hd]::CreateDesktop($desk, [IntPtr]::Zero, [IntPtr]::Zero, 0, 0x10000000, [IntPtr]::Zero)
if ($hd -eq [IntPtr]::Zero) { throw "could not create a hidden desktop" }

function Run($dir, $cmdArgs, [switch]$Wait) {
  $id = [Hd]::Start($desk, (Join-Path $dir "foobar2000.exe"), $cmdArgs, $dir)
  if ($Wait) { try { (Get-Process -Id $id).WaitForExit(60000) | Out-Null } catch {} }
  $id
}
function Main($dir) { Get-Process foobar2000 -ErrorAction SilentlyContinue | Where-Object { $_.Path -ieq (Join-Path $dir "foobar2000.exe") } }
function Close($dir) {
  $ps = @(Main $dir)
  if ($ps.Count -eq 0) { return }
  Run $dir "/exit" | Out-Null
  foreach ($p in $ps) { if (-not $p.WaitForExit(15000)) { Stop-Process -Id $p.Id -Force; "force-closed $($p.Id)" } }
}
function Sample($p, $name) {
  $p.Refresh(); $c0 = $p.TotalProcessorTime.TotalMilliseconds; Start-Sleep $Seconds; $p.Refresh()
  "  {0,-8} {1,6:N0} ms CPU over {2} s   private {3,6:N1} MiB" -f $name, ($p.TotalProcessorTime.TotalMilliseconds - $c0), $Seconds, ($p.PrivateMemorySize64/1MB)
}

if (@(Main $md).Count -or @(Main $du).Count) { throw "a foobar2000 from $md or $du is running; close it first" }
# One log per testbed: runs of the same script on other testbeds at the same time must not mix
# their timing lines into this one's.
$log = Join-Path (Resolve-Path $Dir) "mdplay-vs-dui.log"
# The Default UI copy is deleted only when it is this script's: it carries a marker of its own,
# written when it is made.
function Remove-Copy {
  if (-not (Test-Path $du)) { return }
  if (-not (Test-Path (Join-Path $du ".vs-dui-copy"))) { throw "$du is not this script's copy; not deleting it" }
  Remove-Item -Recurse -Force $du
}
try {
  if ($Items -gt 0) {
    $wavs = @(Get-ChildItem (Join-Path $md "tracks") -Recurse -Filter *.wav | ForEach-Object FullName)
    if ($wavs.Count -eq 0) { throw "no tracks in $md\tracks (scripts\test-wavs.ps1 -Dir ...)" }
    $m3u = Join-Path $md "items.m3u8"
    Set-Content -Encoding UTF8 $m3u $(for ($i = 0; $i -lt $Items; $i++) { $wavs[$i % $wavs.Count] })
    # A fresh playlist of exactly -Items items: the testbed's playlists are removed first (the
    # testbed is this script's own), and the instance is closed only once mdplay's log has
    # grouped all of them, so foobar2000 has saved the whole playlist.
    $pls = Join-Path $md "profile\playlists-v2.0"
    if (Test-Path $pls) { Remove-Item -Recurse -Force $pls }
    $env:MDPLAY_LOG_TIMING = "1"; $env:MDPLAY_LOG_FILE = $log
    Remove-Item $log -ErrorAction SilentlyContinue
    Run $md "" | Out-Null; Start-Sleep 6
    Run $md "/add `"$m3u`"" -Wait | Out-Null
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while ($sw.Elapsed.TotalSeconds -lt 300 -and -not ((Test-Path $log) -and (Select-String -Path $log -Pattern "groups: $Items items" -Quiet))) { Start-Sleep 1 }
    if (-not (Select-String -Path $log -Pattern "groups: $Items items" -Quiet)) { throw "the playlist did not reach $Items items in 300 s" }
    "  made a playlist of $Items items in $([math]::Round($sw.Elapsed.TotalSeconds)) s"
    Start-Sleep 3
    Close $md
  }
  Remove-Copy
  New-Item -ItemType Directory $du | Out-Null
  Set-Content (Join-Path $du ".vs-dui-copy") "made by scripts\vs-dui.ps1 from $md; deleted at its end"
  Get-ChildItem $md -Force | Where-Object { $_.Name -ne "tracks" } | ForEach-Object { Copy-Item -Recurse $_.FullName (Join-Path $du $_.Name) }
  Remove-Item -Recurse -Force (Join-Path $du "profile\user-components-x64\foo_ui_mdplay")

  $env:MDPLAY_LOG_TIMING = "1"; $env:MDPLAY_LOG_FILE = $log
  for ($r = 1; $r -le $Runs; $r++) {
    foreach ($cfg in @(@{n="mdplay"; d=$md}, @{n="Default UI"; d=$du})) {
      "== $($cfg.n), run $r"
      for ($s = 1; $s -le $Starts; $s++) {
        Remove-Item $log -ErrorAction SilentlyContinue
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $id = Run $cfg.d ""
        while (-not [Hd]::HasWindow($hd, $id) -and $sw.ElapsedMilliseconds -lt 20000) { Start-Sleep -Milliseconds 5 }
        $t = $sw.ElapsedMilliseconds
        Start-Sleep 3
        if ($CheckFirstFrame -and $cfg.d -eq $md) { & "$root\tests\first-frame.ps1" -Log $log }
        $startupLines = 'ui_init|groups|startup phases|first frame|startup drop'
        $ui = if (Test-Path $log) { (Select-String -Path $log -Pattern $startupLines | ForEach-Object { $_.Line }) -join '; ' } else { "" }
        "  start $s : window after $t ms  $ui"
        if ($s -lt $Starts) { Start-Sleep 5; Close $cfg.d; continue }
        $p = Get-Process -Id $id
        Start-Sleep 8
        Sample $p "stopped"
        Run $cfg.d "/play" -Wait | Out-Null; Start-Sleep 3
        Sample $p "playing"
        Run $cfg.d "/pause" -Wait | Out-Null; Start-Sleep 2
        Sample $p "paused"
        Run $cfg.d "/stop" -Wait | Out-Null; Start-Sleep 2
        Close $cfg.d
        # What else mdplay logged over the start and the samples (the spectrum's stream, art jobs).
        if (Test-Path $log) { Select-String -Path $log -Pattern $startupLines -NotMatch | ForEach-Object { "  log: " + $_.Line } }
      }
    }
  }
} finally {
  # Each step on its own, so one that fails leaves none of the others undone.
  try { Close $md } catch { "close $md failed: $_" }
  try { Close $du } catch { "close $du failed: $_" }
  Remove-Item Env:\MDPLAY_LOG_TIMING, Env:\MDPLAY_LOG_FILE -ErrorAction SilentlyContinue
  try { Remove-Copy } catch { "$_" }
  try { [void][Hd]::CloseDesktop($hd) } catch {}
  "left running: " + @(Get-Process foobar2000 -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$md*" }).Count
}
