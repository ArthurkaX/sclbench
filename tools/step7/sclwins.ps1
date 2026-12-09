# the windows of the SCL compiler (s7sclapx) with every child control: class, text, and the items
# of list boxes and the text of edit controls (WM_GETTEXT / LB_GETTEXT, marshalled across
# processes): its error list after a compile that wrote no block
if (-not ("SW2" -as [type])) {
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices; using System.Collections.Generic;
public class SW2 {
  public delegate bool P(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(P f, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, P f, IntPtr l);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet = CharSet.Auto)] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public static string C(IntPtr h) { var s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
  public static string T(IntPtr h) {
    int n = (int)SendMessage(h, 0x000E, IntPtr.Zero, IntPtr.Zero); if (n <= 0) return "";
    if (n > 200000) n = 200000; var s = new StringBuilder(n + 1); SendMessage(h, 0x000D, (IntPtr)(n + 1), s); return s.ToString(); }
  [DllImport("kernel32.dll")] public static extern IntPtr OpenProcess(uint a, bool i, uint pid);
  [DllImport("kernel32.dll")] public static extern bool ReadProcessMemory(IntPtr p, IntPtr a, byte[] b, int n, out int r);
  public static uint Pid;
  public static byte[] Read(IntPtr addr, int n) { var p = OpenProcess(0x0010, false, Pid); var b = new byte[n]; int r; if (!ReadProcessMemory(p, addr, b, n, out r)) return null; return b; }
  public static string Show(byte[] b) { if (b == null) return "(unreadable)"; var sb = new StringBuilder(); foreach (var x in b) sb.Append(x >= 32 && x < 127 ? (char)x : '.'); return sb.ToString(); }
  public static string Hex(byte[] b) { return b == null ? "" : BitConverter.ToString(b, 0, Math.Min(32, b.Length)); }
  public static List<string> Raw(IntPtr h) {
    var r = new List<string>(); int n = (int)SendMessage(h, 0x018B, IntPtr.Zero, IntPtr.Zero);
    for (int i = 0; i < n && i < 60; i++) {
      var d = SendMessage(h, 0x0199, (IntPtr)i, IntPtr.Zero); // LB_GETITEMDATA
      var b = Read(d, 96);
      var line = "    data " + d.ToString("X") + " " + Show(b) + " | " + Hex(b);
      // pointers inside the item: show what each one points at
      if (b != null) for (int k = 0; k + 4 <= 32; k += 4) { var q = (IntPtr)BitConverter.ToInt32(b, k); var c = Read(q, 120); if (c != null) line += " || +" + k + ": " + Show(c); }
      r.Add(line);
    }
    return r; }
  public static List<string> Items(IntPtr h) {
    var r = new List<string>(); int n = (int)SendMessage(h, 0x018B, IntPtr.Zero, IntPtr.Zero);
    for (int i = 0; i < n && i < 500; i++) { int len = (int)SendMessage(h, 0x018A, (IntPtr)i, IntPtr.Zero); if (len < 0 || len > 4000) continue;
      var s = new StringBuilder(len + 1); SendMessage(h, 0x0189, (IntPtr)i, s); r.Add(s.ToString()); }
    return r; }
  public static List<string> Dump(uint want) {
    var r = new List<string>();
    Pid = want;
    EnumWindows((h, l) => { uint pid; GetWindowThreadProcessId(h, out pid); if (pid != want) return true;
      r.Add("WIN [" + C(h) + "] " + T(h));
      EnumChildWindows(h, (c, m) => { var cl = C(c); var t = T(c);
        if (t.Length > 0 && !cl.Contains("RichEdit")) r.Add("  [" + cl + "] " + t.Replace("\r\n", " / "));
        if (cl.Contains("ListBox") || cl.Contains("LISTBOX")) { r.Add("  listbox [" + cl + "]"); foreach (var it in Raw(c)) r.Add(it); }
        return true; }, IntPtr.Zero);
      return true; }, IntPtr.Zero);
    return r; }
}
"@
}
foreach ($pr in @(Get-Process -Name s7sclapx -ErrorAction SilentlyContinue)) { [SW2]::Dump([uint32]$pr.Id) }
