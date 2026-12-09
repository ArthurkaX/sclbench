<#
.SYNOPSIS
  Writes the online diagnostic buffer of the CPU a STEP 7 program goes online to (PLCSIM) into a file.

.DESCRIPTION
  The S7 module object's dual interface IS7Module6 (S7HCOM_X.TLB) has GetOnlineDiagBuffer(FilePath),
  but PowerShell's late binding does not reach it (the S7wsaapx Diagnostic object fails with
  TYPE_E_LIBNOTREGISTERED, InvokeMember on the module with DISP_E_UNKNOWNNAME): it is called through
  the vtable, slot 69, after QueryInterface for IS7Module6. Slot 7 (Name) is called first and must
  give the module's name, or the vtable is not the one the slots were read from and nothing is called.
  Read only: no download, no change of the CPU's mode. Runs in 32-bit PowerShell (Simatic COM) in the
  session PLCSIM runs in; an online error may open a hidden dialog, so run it under a timeout.
  Found by a Gemini session (the slot numbers from the type library); smoke rounds of 11-30 read
  120 events from a CPU 416 on PROFIBUS and a CPU 314 on MPI.

.PARAMETER Project
  The project folder (or its .s7p) whose station went online: for plcsim_smoke.ps1 -Template, the template.
.PARAMETER ProgramPath
  The LogPath of the S7 program; without it the program with the most blocks.
.PARAMETER Out
  The file the buffer is written to (STEP 7's text: one </EVENT_ID/> record per event, newest first).
#>
param(
  [Parameter(Mandatory = $true)] [string] $Project,
  [string] $ProgramPath = '',
  [Parameter(Mandatory = $true)] [string] $Out
)
$ErrorActionPreference = 'Stop'

Add-Type -Language CSharp @'
using System;
using System.Runtime.InteropServices;
public static class S7Module6 {
  static readonly Guid IID = new Guid("e5501b37-117f-419c-80af-79f073107988");
  const int SLOT_NAME = 7;          // HRESULT get_Name([out, retval] BSTR*)
  const int SLOT_DIAG_BUFFER = 69;  // HRESULT GetOnlineDiagBuffer([in] BSTR FilePath, [out, retval] long*)
  [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int BstrFn(IntPtr self, out IntPtr value);
  [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int DiagFn(IntPtr self, IntPtr path, out int ret);
  static T Slot<T>(IntPtr itf, int slot) {
    IntPtr fn = Marshal.ReadIntPtr(Marshal.ReadIntPtr(itf), slot * IntPtr.Size);
    return (T)(object)Marshal.GetDelegateForFunctionPointer(fn, typeof(T));
  }
  // The module's name through slot 7 checks the vtable before slot 69 is called; then the buffer.
  public static string DiagBuffer(object module, string expectedName, string path) {
    IntPtr unk = Marshal.GetIUnknownForObject(module), itf = IntPtr.Zero, bpath = IntPtr.Zero;
    try {
      Guid iid = IID;
      int hr = Marshal.QueryInterface(unk, ref iid, out itf);
      if (hr != 0) throw new InvalidOperationException(string.Format("no IS7Module6: 0x{0:X8}", hr));
      IntPtr bname;
      hr = Slot<BstrFn>(itf, SLOT_NAME)(itf, out bname);
      string name = bname == IntPtr.Zero ? null : Marshal.PtrToStringBSTR(bname);
      if (bname != IntPtr.Zero) Marshal.FreeBSTR(bname);
      if (hr != 0 || name != expectedName)
        throw new InvalidOperationException(string.Format("slot {0} gave 0x{1:X8} '{2}', not the module's name '{3}'", SLOT_NAME, hr, name, expectedName));
      bpath = Marshal.StringToBSTR(path);
      int ret;
      hr = Slot<DiagFn>(itf, SLOT_DIAG_BUFFER)(itf, bpath, out ret);
      if (hr != 0) throw new InvalidOperationException(string.Format("GetOnlineDiagBuffer: 0x{0:X8}", hr));
      return string.Format("ret {0}", ret);
    } finally {
      if (bpath != IntPtr.Zero) Marshal.FreeBSTR(bpath);
      if (itf != IntPtr.Zero) Marshal.Release(itf);
      Marshal.Release(unk);
    }
  }
}
'@

$s7p = if ($Project -like '*.s7p') { $Project } else { @(Get-ChildItem $Project -Filter *.s7p)[0].FullName }
$s = New-Object -ComObject Simatic.Simatic
$s.UnattendedServerMode = $true
try {
  $p = @($s.Projects | Where-Object { $_.LogPath -eq (Split-Path $s7p) })[0]
  if (-not $p) { $p = $s.Projects.Add($s7p) }
  $blocks = { param($pr) @(@($pr.Next | Where-Object { $_.Name -in 'Blocks', 'Bausteine' })[0].Next).Count }
  $pr = @($p.Programs) | Where-Object { -not $ProgramPath -or $_.LogPath -eq $ProgramPath } |
    Sort-Object { -(& $blocks $_) } | Select-Object -First 1
  if (-not $pr) { throw "no S7 program $ProgramPath in $s7p" }
  $cpu = $pr.Module
  if (-not $cpu) { throw "$($pr.LogPath) is under no module" }
  # STEP 7 asks in a hidden dialog before it writes over a file
  Remove-Item $Out -EA SilentlyContinue
  $r = [S7Module6]::DiagBuffer($cpu, $cpu.Name, $Out)
  $events = if (Test-Path $Out) { @(Select-String -Path $Out -SimpleMatch '</EVENT_ID/>').Count } else { 0 }
  "$($pr.LogPath) $($cpu.Name): $r, $events events in $Out"
} finally {
  # Close fails at times after an online call; the buffer is written by then
  try { $s.Close() } catch { }
}
