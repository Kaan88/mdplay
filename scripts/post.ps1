# Test helper: drives the mdplay window of a given process by POSTING window messages to it
# (no cursor movement, no focus change, no synthetic input). Coordinates are client px.
#   .\scripts\post.ps1 -ProcessId 1234 -X 72 -Y 23             # click
#   .\scripts\post.ps1 -ProcessId 1234 -X 450 -Y 23 -Wheel 1   # wheel notch(es) at that point
#   .\scripts\post.ps1 -ProcessId 1234 -X 400 -Y 300 -Drag -DragX 640 -DragY 300   # drag with the left button down, in steps
#   .\scripts\post.ps1 -ProcessId 1234 -Close                  # WM_CLOSE
#   .\scripts\post.ps1 -ProcessId 1234 -Raw 0x215 -Wp 0 -Lp 1  # any message, verbatim (e.g. WM_CAPTURECHANGED)
param([Parameter(Mandatory)][int]$ProcessId, [int]$X, [int]$Y, [int]$Wheel = 0, [switch]$Close, [switch]$Key, [int]$Vk = 0, [int]$Raw = 0, [int]$Wp = 0, [int]$Lp = 0,
      [switch]$Drag, [int]$DragX = 0, [int]$DragY = 0)
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices; using System.Text;
public static class Post {
  delegate bool EnumProc(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr p);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
  public static IntPtr Find(uint pid) {
    IntPtr f = IntPtr.Zero;
    EnumWindows((h, p) => { uint q; GetWindowThreadProcessId(h, out q); if (q != pid) return true;
      var s = new StringBuilder(64); GetClassName(h, s, 64); if (s.ToString() == "mdplay_main_window") { f = h; return false; } return true; }, IntPtr.Zero);
    return f;
  }
  static IntPtr Lp(int x, int y) { return (IntPtr)(((y & 0xffff) << 16) | (x & 0xffff)); }
  public static void Move(IntPtr h, int x, int y) { PostMessage(h, 0x200, IntPtr.Zero, Lp(x, y)); }
  public static void Click(IntPtr h, int x, int y) {
    Move(h, x, y); System.Threading.Thread.Sleep(80);
    PostMessage(h, 0x201, (IntPtr)1, Lp(x, y)); System.Threading.Thread.Sleep(80);
    PostMessage(h, 0x202, IntPtr.Zero, Lp(x, y));
  }
  public static void Wheel(IntPtr h, int x, int y, int notches) {
    var p = new POINT { X = x, Y = y }; ClientToScreen(h, ref p);
    long wp = ((long)(notches * 120) & 0xffff) << 16;
    PostMessage(h, 0x20A, (IntPtr)wp, Lp(p.X, p.Y));
  }
  // Press at (x1,y1), move in steps with MK_LBUTTON held, release at (x2,y2): a drag, posted.
  public static void DragHold(IntPtr h, int x1, int y1, int x2, int y2) {
    Move(h, x1, y1); System.Threading.Thread.Sleep(80);
    PostMessage(h, 0x201, (IntPtr)1, Lp(x1, y1)); System.Threading.Thread.Sleep(120);
    const int steps = 10;
    for (int i = 1; i <= steps; i++) {
      PostMessage(h, 0x200, (IntPtr)1, Lp(x1 + (x2 - x1) * i / steps, y1 + (y2 - y1) * i / steps));
      System.Threading.Thread.Sleep(30);
    }
    System.Threading.Thread.Sleep(80);
    PostMessage(h, 0x202, IntPtr.Zero, Lp(x2, y2));
  }
  public static void Raw(IntPtr h, uint m, int w, int l) { PostMessage(h, m, (IntPtr)w, (IntPtr)l); }
  public static void Msg(IntPtr h, uint m, int w) { PostMessage(h, m, (IntPtr)w, IntPtr.Zero); }
}
"@
$h = [Post]::Find([uint32]$ProcessId)
if ($h -eq [IntPtr]::Zero) { throw "mdplay window not found for pid $ProcessId" }
if ($Raw -ne 0) { [Post]::Raw($h, [uint32]$Raw, $Wp, $Lp) }
elseif ($Close) { [Post]::Msg($h, 0x10, 0) }
elseif ($Key) { [Post]::Msg($h, 0x100, $Vk) }
elseif ($Wheel -ne 0) { [Post]::Wheel($h, $X, $Y, $Wheel) }
elseif ($Drag) { [Post]::DragHold($h, $X, $Y, $DragX, $DragY) }
else { [Post]::Click($h, $X, $Y) }
