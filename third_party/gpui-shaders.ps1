# Compiles gpui's HLSL as its build.rs does with fxc (/T vs_4_1|ps_4_1 /E <module>_<stage> /O3), through the
# same d3dcompiler_47.dll fxc uses, and writes the Rust consts build.rs would generate.
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
[ComImport, Guid("8BA5FB08-5195-40e2-AC58-0D989C3A0102"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface ID3DBlob { [PreserveSig] IntPtr GetBufferPointer(); [PreserveSig] UIntPtr GetBufferSize(); }
public static class Hlsl {
  [DllImport("d3dcompiler_47.dll", CharSet = CharSet.Unicode)]
  static extern int D3DCompileFromFile(string file, IntPtr defines, IntPtr include,
    [MarshalAs(UnmanagedType.LPStr)] string entry, [MarshalAs(UnmanagedType.LPStr)] string target,
    uint flags1, uint flags2, out ID3DBlob code, out ID3DBlob errors);
  public static byte[] Compile(string file, string entry, string target) {
    ID3DBlob code, errors;
    int hr = D3DCompileFromFile(file, IntPtr.Zero, new IntPtr(1), entry, target, 1u << 15, 0, out code, out errors);
    if (hr != 0) {
      string msg = errors == null ? "" : Marshal.PtrToStringAnsi(errors.GetBufferPointer());
      throw new Exception(entry + ": " + hr.ToString("X") + " " + msg);
    }
    byte[] b = new byte[(int)code.GetBufferSize()];
    Marshal.Copy(code.GetBufferPointer(), b, 0, b.Length);
    return b;
  }
}
"@
$src = Join-Path $PSScriptRoot 'shaders.hlsl'
$modules = 'quad','shadow','path_rasterization','path_sprite','underline','monochrome_sprite','subpixel_sprite','polychrome_sprite'
$out = New-Object System.Text.StringBuilder
foreach ($m in $modules) {
  foreach ($s in @(@('vertex','vs_4_1','VERTEX'), @('fragment','ps_4_1','FRAGMENT'))) {
    $bytes = [Hlsl]::Compile($src, "$($m)_$($s[0])", $s[1])
    $name = "$($m.ToUpper())_$($s[2])_BYTES"
    [void]$out.Append("const $($name): &[u8] = &[" + (($bytes | ForEach-Object { "$_" }) -join ', ') + "];`n")
  }
}
[IO.File]::WriteAllText((Join-Path $PSScriptRoot 'shaders_bytes.rs'), $out.ToString())
"written $($out.Length) chars"
