<#
.SYNOPSIS
  Picks the interface in PLCSIM's toolbar combo (PLCSIM(MPI), PLCSIM(PROFIBUS), ...) and lists its items.

.DESCRIPTION
  S7ProSim has no call for the interface PLCSIM offers to STEP 7, and a click on the window is caught
  by whatever else is on the desktop: the combo gets CB_SETCURSEL and its parent the CBN_SELCHANGE a
  click sends. Runs in the session PLCSIM's window is in. The result goes to -Out, one line per combo.

.PARAMETER Index
  The item to pick (0 is PLCSIM(MPI) in a PLCSIM just started; a CPU on DP takes PLCSIM(PROFIBUS)).
.PARAMETER Match
  A regular expression the item's text must match, in place of -Index.
.PARAMETER Out
  The file the combo's items and the pick are written to.
#>
param([int]$Index = -1, [string]$Match = '', [Parameter(Mandatory = $true)] [string]$Out)
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices; using System.Collections.Generic;
public class PlcsimCombo {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern IntPtr GetParent(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int nIndex);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, int m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, int m, IntPtr w, StringBuilder l);
  public static bool HasStrings(IntPtr h) {
    // Owner-drawn ComboBox without CBS_HASSTRINGS returns 4-byte item data (e.g. a heap pointer
    // in s7wsvapx's address space) from CB_GETLBTEXT instead of text.
    int st = GetWindowLong(h, -16); // GWL_STYLE
    return (st & 0x0030) == 0 || (st & 0x0200) != 0; // !(CBS_OWNERDRAWFIXED|VARIABLE) || CBS_HASSTRINGS
  }
  public static string Text(IntPtr h, int i) {
    int len = (int)SendMessage(h, 0x149, (IntPtr)i, IntPtr.Zero); // CB_GETLBTEXTLEN
    if (len <= 0) return "";
    var sb = new StringBuilder(len + 1);
    int n = (int)SendMessageW(h, 0x148, (IntPtr)i, sb); // CB_GETLBTEXT
    return n > 0 ? sb.ToString(0, Math.Min(n, sb.Length)) : "";
  }
  public static List<IntPtr> Combos(IntPtr top) {
    var r = new List<IntPtr>();
    EnumChildWindows(top, (h, l) => { var s = new StringBuilder(64); GetClassName(h, s, 64); if (s.ToString() == "ComboBox") r.Add(h); return true; }, IntPtr.Zero);
    return r;
  }
}
'@
$p = Get-Process s7wsvapx -EA Stop | Select-Object -First 1
$o = @()
foreach ($h in [PlcsimCombo]::Combos($p.MainWindowHandle)) {
  $n = [int][PlcsimCombo]::SendMessage($h, 0x146, [IntPtr]::Zero, [IntPtr]::Zero)   # CB_GETCOUNT
  $cur = [int][PlcsimCombo]::SendMessage($h, 0x147, [IntPtr]::Zero, [IntPtr]::Zero) # CB_GETCURSEL
  $id = [PlcsimCombo]::GetDlgCtrlID($h)
  if ([PlcsimCombo]::HasStrings($h)) {
    $texts = @(for ($i = 0; $i -lt $n; $i++) { [PlcsimCombo]::Text($h, $i) })
    $items = @(for ($i = 0; $i -lt $n; $i++) { "$i=$($texts[$i])" })
    $o += "combo $h id=$id count=$n cur=$cur items: $($items -join ' | ')"
  } else {
    $texts = @()
    $o += "combo $h id=$id count=$n cur=$cur (owner-drawn)"
  }
  $want = $Index
  if ($Match) {
    $want = -1
    for ($i = 0; $i -lt $texts.Count; $i++) { if ($texts[$i] -match $Match) { $want = $i; break } }
    if ($want -lt 0) { $o += "no item matches $Match" }
  }
  if ($want -ge 0) {
    [PlcsimCombo]::SendMessage($h, 0x14E, [IntPtr][int]$want, [IntPtr]::Zero) | Out-Null  # CB_SETCURSEL
    $w = [IntPtr](($id -band 0xFFFF) -bor (1 -shl 16))                                     # CBN_SELCHANGE
    [PlcsimCombo]::SendMessage([PlcsimCombo]::GetParent($h), 0x111, $w, $h) | Out-Null
    $o += "picked $want; cur now $([int][PlcsimCombo]::SendMessage($h, 0x147, [IntPtr]::Zero, [IntPtr]::Zero))"
  }
}
$o | Set-Content $Out
