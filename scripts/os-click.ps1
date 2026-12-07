param(
  [Parameter(Mandatory = $true)][int]$ProcessId,
  [Parameter(Mandatory = $true)][double]$CssX,
  [Parameter(Mandatory = $true)][double]$CssY,
  [double]$Dpr = 2.0,
  [switch]$HoverOnly, [switch]$Double
)

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public class Clicker {
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr p);
  delegate bool EnumProc(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr h);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT p);
  [DllImport("user32.dll")] static extern void mouse_event(uint f, uint dx, uint dy, uint d, IntPtr e);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }

  public static IntPtr FindMain(int pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, p) => {
      uint wpid; GetWindowThreadProcessId(h, out wpid);
      if (wpid == (uint)pid) {
        var cls = new StringBuilder(256); GetClassName(h, cls, 256);
        if (cls.ToString() == "Tauri Window") { found = h; return false; }
      }
      return true;
    }, IntPtr.Zero);
    return found;
  }

  public static string Run(int pid, double cssX, double cssY, double dpr, bool hover, bool doubleClick) {
    SetProcessDpiAwarenessContext(new IntPtr(-4));
    IntPtr h = FindMain(pid);
    if (h == IntPtr.Zero) return "{\"ok\":false,\"err\":\"no Tauri Window\"}";
    SetWindowPos(h, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0040);
    SetWindowPos(h, new IntPtr(-2), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0040);
    SetForegroundWindow(h);
    System.Threading.Thread.Sleep(250);
    POINT o = new POINT(); o.X = 0; o.Y = 0;
    ClientToScreen(h, ref o);
    int sx = (int)Math.Round(o.X + cssX * dpr);
    int sy = (int)Math.Round(o.Y + cssY * dpr);
    POINT prev; GetCursorPos(out prev);
    POINT pt = new POINT(); pt.X = sx; pt.Y = sy;
    IntPtr hit = WindowFromPoint(pt);
    IntPtr hitRoot = GetAncestor(hit, 2);
    SetCursorPos(sx, sy);
    System.Threading.Thread.Sleep(200);
    POINT pt2 = new POINT(); pt2.X = sx; pt2.Y = sy;
    IntPtr hit2 = GetAncestor(WindowFromPoint(pt2), 2);
    if (hit2 != h) {
      return string.Format("{{\"ok\":false,\"err\":\"not on top\",\"hwnd\":{0},\"screen\":[{1},{2}],\"hitRoot\":{3}}}", (long)h, sx, sy, (long)hit2);
    }
    for (int rep = 0; rep < (doubleClick ? 2 : 1); rep++) {
      if (rep > 0) System.Threading.Thread.Sleep(60);
      mouse_event(0x0002, 0, 0, 0, IntPtr.Zero);
      System.Threading.Thread.Sleep(80);
      mouse_event(0x0004, 0, 0, 0, IntPtr.Zero);
      System.Threading.Thread.Sleep(80);
    }
    var cls2 = new StringBuilder(256); GetClassName(hit, cls2, 256);
    return string.Format("{{\"ok\":true,\"hwnd\":{0},\"clientOrigin\":[{1},{2}],\"screen\":[{3},{4}],\"prev\":[{5},{6}],\"hitPidSame\":{7},\"hitCls\":\"{8}\",\"fg\":{9}}}",
      (long)h, o.X, o.Y, sx, sy, prev.X, prev.Y, (hitRoot == h) ? "true" : "false", cls2, (long)GetForegroundWindow());
  }
}
'@
[Clicker]::Run($ProcessId, $CssX, $CssY, $Dpr, [bool]$HoverOnly, [bool]$Double) | ConvertFrom-Json | ConvertTo-Json -Compress -Depth 4




