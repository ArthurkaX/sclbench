#!/usr/bin/env python3
"""Packs sclbench for a user's Windows PC: cross-builds release sclbench.exe and sclbench-gui.exe for
x86_64-pc-windows-gnu, adds the mingw runtime DLLs the exes import (objdump -p), tools/step7/*.ps1 and a
README.txt, into OUT/sclbench-win-x64/ and OUT/sclbench-win-x64.zip.

    python3 -I tools/win_pack.py OUT [--no-build] [--jobs N]

The layout is decided by `layout()` (pure, tested by tools/test_win_pack.py without a build)."""
import argparse, os, re, shutil, subprocess, sys, zipfile

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TARGET = 'x86_64-pc-windows-gnu'
NAME = 'sclbench-win-x64'
EXES = ('sclbench.exe', 'sclbench-gui.exe')
# the mingw runtime (libgcc_s_seh-1, libstdc++-6, libwinpthread-1) is the only thing an exe imports that
# Windows does not bring; every other name (kernel32, d3d11, api-ms-win-*, icuuc, ...) is a system DLL
RUNTIME_DLL = re.compile(r'^lib[\w+.-]*\.dll$', re.I)

README = """sclbench for Windows
====================

What to install
  STEP 7 V5.x (SIMATIC Manager, S7-SCL) with its 32-bit COM servers, and for the smoke test PLCSIM.
  Nothing else: sclbench.exe and sclbench-gui.exe run from this folder.

Starting it
  sclbench.exe and sclbench-gui.exe are not code-signed, so Windows SmartScreen may say
  \"Windows protected your PC\": choose \"More info\" and then \"Run anyway\". The window
  (sclbench-gui.exe) is a release build and shows no console beside it; the command line runs in
  the console you start it from.

Files
  sclbench.exe          the command line (run `sclbench.exe --help`, then `sclbench.exe SUBCOMMAND --help`)
  sclbench-gui.exe      the window: project tree, blocks, lifted SCL, names
  tools\\step7\\*.ps1     the scripts that drive STEP 7 (the exes carry the same ones; these are for reading)

Where the settings live
  %APPDATA%\\sclbench\\llm.toml, llm.key   the model that proposes names (`sclbench.exe name --help`)
  %APPDATA%\\sclbench\\vm.toml             optional here: STEP 7 steps run on this PC by default
                                          (`sclbench.exe vm --help` lists the keys)
  %LOCALAPPDATA%\\sclbench\\cache          replies of the model
  %LOCALAPPDATA%\\sclbench\\work           copies of projects made by `vm import`

STEP 7 on this PC
  `vm import`, `vm smoke`, `vm status` and `chain run` run STEP 7's scripts here, as you, in 32-bit
  PowerShell, on the paths you give. Close SIMATIC Manager and the SCL editor first: a job refuses to
  start while s7sclapx, s7kafapx, s7wsvapx or s7tgtopx runs, and `--kill-step7` stops them instead
  (with them any change not saved). Users need write access to NotiFile.dat and RegFile.dat in
  C:\\Program Files (x86)\\Siemens\\Step7, or STEP 7 waits 2.6 s on every change; `vm status` says,
  and prints the icacls line an administrator runs.

PowerShell and group policies
  The scripts are started with `-ExecutionPolicy Bypass` (add `-NoProfile -NonInteractive` as the
  command line does). A group policy that sets the execution policy to \"AllSigned\" overrides the
  parameter and refuses the scripts; ask an administrator for an exception for this folder, or
  unblock the files with `Unblock-File tools\\step7\\*.ps1` where the policy allows.

First commands
  sclbench.exe --help
  sclbench.exe vm status
  sclbench.exe project --help
  sclbench-gui.exe
"""


def layout(exes, dlls, scripts, readme=README):
    """The pack as (kind, source, path inside the pack) rows: kind is 'file' (copied from source) or
    'text' (source is the text). exes and dlls are paths, scripts paths of the .ps1 files."""
    rows = [('file', e, os.path.basename(e)) for e in exes]
    rows += [('file', d, os.path.basename(d)) for d in dlls]
    rows += [('file', s, 'tools/step7/' + os.path.basename(s)) for s in scripts]
    rows.append(('text', readme, 'README.txt'))
    names = [r[2].lower() for r in rows]
    if len(set(names)) != len(names):
        raise ValueError('two files with one name in the pack: ' + ', '.join(sorted(n for n in names if names.count(n) > 1)))
    return rows


def imported_dlls(objdump_text):
    """The DLLs an exe imports that Windows does not bring, from `objdump -p`."""
    found = re.findall(r'DLL Name:\s*(\S+)', objdump_text)
    return sorted({d for d in found if RUNTIME_DLL.match(d)}, key=str.lower)


def find_dll(name):
    """The mingw runtime DLL `name`, asked of the cross compiler."""
    for gcc in ('x86_64-w64-mingw32-gcc', 'x86_64-w64-mingw32-gcc-posix', 'x86_64-w64-mingw32-gcc-win32'):
        if not shutil.which(gcc):
            continue
        path = subprocess.run([gcc, f'-print-file-name={name}'], capture_output=True, text=True).stdout.strip()
        if os.path.isabs(path) and os.path.exists(path):
            return path
    raise SystemExit(f'{name}: not found beside the mingw compiler; add its folder to the pack by hand')


def build(jobs, target_dir):
    env = dict(os.environ, CARGO_INCREMENTAL='0')
    cmd = ['cargo', 'build', '--release', '--target', TARGET, '-p', 'sclbench-cli', '-p', 'sclbench-gui',
           '-j', str(jobs)]
    if target_dir:
        cmd += ['--target-dir', target_dir]
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)


def write_pack(out, rows):
    pack = os.path.join(out, NAME)
    shutil.rmtree(pack, ignore_errors=True)
    for kind, source, rel in rows:
        dest = os.path.join(pack, *rel.split('/'))
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        if kind == 'text':
            with open(dest, 'w', newline='\r\n', encoding='utf-8') as f:
                f.write(source)
        else:
            shutil.copy2(source, dest)
    archive = pack + '.zip'
    with zipfile.ZipFile(archive, 'w', zipfile.ZIP_DEFLATED) as z:
        for _, _, rel in rows:
            z.write(os.path.join(pack, *rel.split('/')), f'{NAME}/{rel}')
    return pack, archive


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('out', help='folder that gets sclbench-win-x64/ and sclbench-win-x64.zip')
    ap.add_argument('--no-build', action='store_true', help='pack the release exes already built')
    ap.add_argument('--jobs', type=int, default=6)
    ap.add_argument('--target-dir', help='cargo --target-dir (default: the workspace target)')
    args = ap.parse_args()
    if not args.no_build:
        build(args.jobs, args.target_dir)
    release = os.path.join(args.target_dir or os.path.join(ROOT, 'target'), TARGET, 'release')
    exes = [os.path.join(release, e) for e in EXES]
    objdump = shutil.which('x86_64-w64-mingw32-objdump') or 'objdump'
    names = set()
    for exe in exes:
        text = subprocess.run([objdump, '-p', exe], capture_output=True, text=True, check=True).stdout
        names.update(imported_dlls(text))
    dlls = [find_dll(n) for n in sorted(names, key=str.lower)]
    step7 = os.path.join(ROOT, 'tools', 'step7')
    scripts = sorted(os.path.join(step7, f) for f in os.listdir(step7) if f.endswith('.ps1'))
    pack, archive = write_pack(args.out, layout(exes, dlls, scripts))
    for dirpath, _, files in sorted(os.walk(pack)):
        for f in sorted(files):
            p = os.path.join(dirpath, f)
            print(f'{os.path.getsize(p):>12}  {os.path.relpath(p, pack)}')
    print(f'{os.path.getsize(archive):>12}  {archive}')


if __name__ == '__main__':
    main()
