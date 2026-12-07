param([int]$ProcessId)
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public class OsMax {
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr p);
  delegate bool EnumProc(IntPtr h, IntPtr p);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  public static IntPtr Main(int pid) {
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
  public static string Cmd(int pid, string what) {
    IntPtr h = Main(pid);
    if (h == IntPtr.Zero) return "no window";
    if (what == "max") ShowWindow(h, 3);        // SW_MAXIMIZE
    else if (what == "restore") ShowWindow(h, 9); // SW_RESTORE
    else if (what == "min") ShowWindow(h, 6);   // SW_MINIMIZE
    System.Threading.Thread.Sleep(400);
    return string.Format("zoomed={0} iconic={1}", IsZoomed(h), IsIconic(h));
  }
}
'@
[OsMax]::Cmd($ProcessId, $args[0])