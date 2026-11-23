# Test helper: gives the mdplay window of a given process a new size, as a resize by hand does
# (WM_SIZE arrives with the new client size). The window is not moved, not activated and not brought
# forward: an off-screen testbed stays off-screen and nothing takes the focus.
#   .\scripts\testbed-resize.ps1 -ProcessId 1234 -Width 1100 -Height 900
param(
  [Parameter(Mandatory)][int]$ProcessId,
  [Parameter(Mandatory)][int]$Width,
  [Parameter(Mandatory)][int]$Height
)
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Resize {
  delegate bool EnumProc(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr p);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  public static IntPtr Find(uint pid) {
    IntPtr f = IntPtr.Zero;
    EnumWindows((h, p) => { uint q; GetWindowThreadProcessId(h, out q); if (q != pid) return true;
      var s = new StringBuilder(64); GetClassName(h, s, 64); if (s.ToString() == "mdplay_main_window") { f = h; return false; } return true; }, IntPtr.Zero);
    return f;
  }
  public static bool Size(IntPtr h, int w, int hh) {
    const uint NOMOVE = 0x0002, NOZORDER = 0x0004, NOACTIVATE = 0x0010;
    return SetWindowPos(h, IntPtr.Zero, 0, 0, w, hh, NOMOVE | NOZORDER | NOACTIVATE);
  }
}
"@
$h = [Resize]::Find([uint32]$ProcessId)
if ($h -eq [IntPtr]::Zero) { throw "mdplay window not found for pid $ProcessId" }
if (-not [Resize]::Size($h, $Width, $Height)) { throw "SetWindowPos failed" }
Write-Output "resized the mdplay window to ${Width}x${Height}"
