#!/usr/bin/env python3
"""Packs sclbench for a user's Windows PC: cross-builds release sclbench.exe, sclbench-gui.exe, s7daemon.exe
(package s7daemon-app, built on its own and stripped by its release profile) and s7daemon-cli.exe for x86_64-pc-windows-gnu, the
32-bit COM helpers s7read32.exe and s7write32.exe (tools/s7daemon/helper/build.sh) and s7com32.exe (package s7com, for
i686-pc-windows-gnu), adds the mingw runtime DLLs the exes import (objdump -p) and a README.txt,
into OUT/sclbench-win-x64/ and OUT/sclbench-win-x64.zip.

    python3 -I tools/win_pack.py OUT [--no-build] [--jobs N]

The layout is decided by `layout()` (pure, tested by tools/test_win_pack.py without a build)."""
import argparse, os, re, shutil, subprocess, sys, zipfile

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TARGET = 'x86_64-pc-windows-gnu'
NAME = 'sclbench-win-x64'
EXES = ('sclbench.exe', 'sclbench-gui.exe', 's7daemon.exe', 's7daemon-cli.exe')
# s7daemon's COM helpers: 32-bit (STEP 7's COM servers are), beside s7daemon.exe, which looks for them in
# its own folder; built by gcc without a manifest, they must import no runtime DLL (find_dll looks for the
# 64-bit ones)
HELPERS = ('s7read32.exe', 's7write32.exe')
# the session helper (`helper = rust` in s7daemon.ini), built by cargo for 32-bit Windows; the same rules: no runtime
# DLL, no resources (a manifest would show it Windows 10, and the Manager then misses its changes)
TARGET32 = 'i686-pc-windows-gnu'
SESSION_HELPER = 's7com32.exe'
TIA_HELPER = 's7tia.exe'
TIA_HELPER_CONFIG = 's7tia.exe.config'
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
  s7daemon.exe          the tray companion of SIMATIC Manager: the open project's blocks and sources as
                        text files in a git folder beside it, synced both ways; step 6 of the window's guide has it write a
                        build into STEP 7, compare the blocks that still differ and keep a block's original
                        (quick window: Alt+Q while SIMATIC Manager or a window of a run is in front, or a click
                        on the tray icon; `menu = classic` in s7daemon.ini beside it gives the plain Windows
                        menu, as does a PC where the window cannot draw: see
                        %LOCALAPPDATA%\\s7daemon\\daemon.log)
  s7daemon-cli.exe      the same as a console program (export, import, compare, status, commit, record-edits,
                        menu, write-build, import-build, keep-original, online-list, online-upload,
                        plcsim-smoke, plcsim-diag, open-editor, name-block); `--detect` prints what the
                        daemon sees to stdout and %LOCALAPPDATA%\\s7daemon\\detect.txt
  s7read32.exe, s7write32.exe   its 32-bit COM helpers; keep them beside s7daemon.exe
  s7com32.exe           the same as one process for a whole run (the default, `helper = rust` in s7daemon.ini;
                        `helper = c` uses the two above); keep it beside s7daemon.exe

Your own agent
  sclbench.exe is not on PATH. An agent (any tool that runs commands) calls it by its full path, for
  example C:\\Tools\\sclbench-win-x64\\sclbench.exe, or you add this folder to PATH. Tell the agent to start
  with `sclbench.exe --help`: it shows the order of the commands (import, status, export, name,
  accept, build, report, verify), and every command has its own `--help`.

Where the settings live
  %APPDATA%\\sclbench\\gui.conf             the window's own settings (`key = value` lines)
  %APPDATA%\\sclbench\\llm.toml, llm.key   the model that proposes names (`sclbench.exe name --help`); the
                                          window writes `llm.key` beside `llm.toml` and names it in
                                          `api_key_file`; the command line reads a key only when
                                          `api_key_file` is given (none for a local server)
  %APPDATA%\\sclbench\\vm.toml             optional here: STEP 7 steps run on this PC by default
                                          (`sclbench.exe vm --help` lists the keys)
  %LOCALAPPDATA%\\sclbench\\cache\\llm     replies of the model
  %LOCALAPPDATA%\\sclbench\\work           `imp\\` copies made by `vm import`, `sim\\` files of
                                          `vm smoke`, and the job launchers `run\\launcher-*.ps1`

STEP 7 on this PC
  `vm import` and `vm smoke` run here as you, on the paths you give: `s7daemon-cli.exe import-build`
  and `plcsim-smoke` over its `s7com32.exe` helper. `vm status` runs PowerShell scripts directly in
  32-bit PowerShell; in `chain run`, build, verify and compare are done by `sclbench.exe`. The launcher
  runs with `-NoProfile -NonInteractive -ExecutionPolicy Bypass -File`.
  Close SIMATIC Manager and the SCL editor first: a job refuses to start while s7sclapx, s7kafapx,
  s7wsvapx, s7tgtopx, s7daemon-cli or s7com32 runs, or while a blocking window of s7*apx, s7tgtopx,
  s7elonls64 or SCSDialogX (Communication Settings) is open; `--kill-step7` stops the processes and
  closes those windows instead (with them any change not saved).
  Users need write access to NotiFile.dat and RegFile.dat under C:\\Program Files (x86)\\Siemens\\Step7
  (each file that exists, or the folder's inheritable right where a file does not exist yet), or STEP 7
  waits 2.6 s on every change; `vm status` checks this and, when the right is missing, prints the
  icacls line an administrator runs: icacls "<step7_dir>" /grant *S-1-5-32-545:(OI)(IO)(M)
  (`--fix-acl` changes nothing on this PC).

PowerShell and group policies
  The generated launcher already starts with `-NoProfile -NonInteractive -ExecutionPolicy Bypass
  -File` (a job in the guest runs its scheduled task with -NoProfile -WindowStyle Hidden
  -ExecutionPolicy Bypass -File). A group policy that sets the execution policy to \"AllSigned\"
  overrides the parameter and refuses the launcher; ask an administrator for an exception for this
  folder or for %LOCALAPPDATA%. What PowerShell writes to stderr goes to `<log>.stderr.txt` beside
  the job's log.

First commands
  sclbench.exe --help
  sclbench.exe vm status
  sclbench.exe project --help
  sclbench-gui.exe
"""


def layout(exes, dlls, readme=README, helpers=(), extras=()):
    """The pack as (kind, source, path inside the pack) rows: kind is 'file' (copied from source) or
    'text' (source is the text). exes, dlls, helpers and extras are paths."""
    rows = [('file', e, os.path.basename(e)) for e in exes]
    rows += [('file', h, os.path.basename(h)) for h in helpers]
    rows += [('file', x, os.path.basename(x)) for x in extras]
    rows += [('file', d, os.path.basename(d)) for d in dlls]
    rows.append(('text', readme, 'README.txt'))
    names = [r[2].lower() for r in rows]
    if len(set(names)) != len(names):
        raise ValueError('two files with one name in the pack: ' + ', '.join(sorted(n for n in names if names.count(n) > 1)))
    return rows


def imported_dlls(objdump_text):
    """The DLLs an exe imports that Windows does not bring, from `objdump -p`."""
    found = re.findall(r'DLL Name:\s*(\S+)', objdump_text)
    return sorted({d for d in found if RUNTIME_DLL.match(d)}, key=str.lower)


def resource_problem(objdump_headers):
    """Why a 32-bit helper must not be packed, from its `objdump -h`: a resource section (a manifest) makes
    Windows show it its real version, and SIMATIC Manager then misses the changes it makes; None when it has none."""
    if re.search(r'^\s*\d+\s+\.rsrc\b', objdump_headers, re.M):
        return 'carries a resource section (a manifest?): STEP 7 would see Windows 10 and the Manager miss its changes'
    return None


def daemon_problem(objdump_text):
    """Why the s7daemon.exe being packed is not the one with the quick window (s7daemon-app, drawn with gpui on
    Direct3D 11), from its `objdump -p`; None when it is."""
    found = {d.lower() for d in re.findall(r'DLL Name:\s*(\S+)', objdump_text)}
    if 'd3d11.dll' not in found:
        return 's7daemon.exe imports no d3d11.dll: not the quick window of s7daemon-app (an old build?)'
    return None


def find_dll(name):
    """The mingw runtime DLL `name`, asked of the cross compiler."""
    for gcc in ('x86_64-w64-mingw32-gcc', 'x86_64-w64-mingw32-gcc-posix', 'x86_64-w64-mingw32-gcc-win32'):
        if not shutil.which(gcc):
            continue
        path = subprocess.run([gcc, f'-print-file-name={name}'], capture_output=True, text=True).stdout.strip()
        if os.path.isabs(path) and os.path.exists(path):
            return path
    raise SystemExit(f'{name}: not found beside the mingw compiler; add its folder to the pack by hand')


def build_commands(jobs, target_dir):
    """The cargo builds, in order. s7daemon-app gets one of its own: built with sclbench-gui, gpui-kit's
    features are unified with the gui's (its component library), and s7daemon.exe grows from 33 MB to 44 MB."""
    common = ['--bins', '-j', str(jobs)] + (['--target-dir', target_dir] if target_dir else [])
    head = ['cargo', 'build', '--release', '--target', TARGET]
    head32 = ['cargo', 'build', '--release', '--target', TARGET32]
    return [head + ['-p', 'sclbench-cli', '-p', 'sclbench-gui', '-p', 's7daemon'] + common,
            head + ['-p', 's7daemon-app'] + common,
            head32 + ['-p', 's7com'] + common]


def find_tia_extras(tia_dir):
    """Returns [s7tia.exe, s7tia.exe.config?] when built, else []."""
    exe = os.path.join(tia_dir, TIA_HELPER)
    if not os.path.isfile(exe):
        return []
    out = [exe]
    cfg = os.path.join(tia_dir, TIA_HELPER_CONFIG)
    if os.path.isfile(cfg):
        out.append(cfg)
    return out


def build(jobs, target_dir):
    env = dict(os.environ, CARGO_INCREMENTAL='0')
    for cmd in build_commands(jobs, target_dir):
        subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    release = os.path.join(target_dir or os.path.join(ROOT, 'target'), TARGET, 'release')
    subprocess.run(['sh', os.path.join(ROOT, 'tools', 's7daemon', 'helper', 'build.sh'), release], check=True)
    if shutil.which('dotnet'):
        tia_out = os.path.join(target_dir or os.path.join(ROOT, 'target'), 's7tia-out')
        subprocess.run(['bash', os.path.join(ROOT, 'tools', 's7tia', 'build.sh'), tia_out], check=True)
    else:
        print('note: dotnet not found; packing without s7tia.exe')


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
    helpers = [os.path.join(release, h) for h in HELPERS]
    helpers.append(os.path.join(args.target_dir or os.path.join(ROOT, 'target'), TARGET32, 'release', SESSION_HELPER))
    objdump = shutil.which('x86_64-w64-mingw32-objdump') or 'objdump'
    names = set()
    for exe in exes:
        text = subprocess.run([objdump, '-p', exe], capture_output=True, text=True, check=True).stdout
        names.update(imported_dlls(text))
        problem = daemon_problem(text) if os.path.basename(exe) == 's7daemon.exe' else None
        if problem:
            raise SystemExit(f'{exe}: {problem}')
    objdump32 = shutil.which('i686-w64-mingw32-objdump') or 'objdump'
    for helper in helpers:
        text = subprocess.run([objdump32, '-p', helper], capture_output=True, text=True, check=True).stdout
        if imported_dlls(text):
            raise SystemExit(f'{helper}: imports {", ".join(imported_dlls(text))}; the pack carries no 32-bit runtime')
        headers = subprocess.run([objdump32, '-h', helper], capture_output=True, text=True, check=True).stdout
        problem = resource_problem(headers)
        if problem:
            raise SystemExit(f'{helper}: {problem}')
    dlls = [find_dll(n) for n in sorted(names, key=str.lower)]
    tia_out = os.path.join(args.target_dir or os.path.join(ROOT, 'target'), 's7tia-out')
    extras = find_tia_extras(tia_out)
    pack, archive = write_pack(args.out, layout(exes, dlls, helpers=helpers, extras=extras))
    for dirpath, _, files in sorted(os.walk(pack)):
        for f in sorted(files):
            p = os.path.join(dirpath, f)
            print(f'{os.path.getsize(p):>12}  {os.path.relpath(p, pack)}')
    print(f'{os.path.getsize(archive):>12}  {archive}')


if __name__ == '__main__':
    main()
