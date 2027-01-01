# sclbench

Recover and maintain SIMATIC S7-300/400 projects whose sources are lost or no longer match the PLC.

sclbench reads a STEP 7 V5.x project or an upload without changing it, turns the blocks compiled
from S7-SCL back into readable SCL, helps to name the variables, writes the result into a new
copy of the project in STEP 7, and shows block by block what is equal to the original and what
is not.

<p align="center"><img src="img/sclbench-demo.gif"
alt="A tour on a made-up boiler house project: the s7daemon menu over SIMATIC Manager, the project compared with an upload, three changed timer values of FC232 taken into the project; then an upload without sources: 68 of 73 SCL blocks come back as SCL, a pump block gets its names, the result is written into STEP 7, 128 of 134 blocks equal the original and one of the six differences is looked at and accepted"
width="100%"></p>

This is an independent MIT-licensed tool, not a Siemens product.

## When you need it

1. **There is a project, but the PLC runs something else.** Compare the project with the CPU
   or with an upload, see both texts of a block side by side, and take single blocks into the
   project. It is backed up before each take, and names and comments that a taken block lost
   come back from the backup where the code is the same.
2. **There is no project, only an upload.** SCL comes back from the machine code, the other
   blocks are shown as STL. An IO list, a WinCC flexible panel backup or project, the plant's
   documents and older projects with matching blocks serve as evidence for the names, which you,
   your agent or a language model propose. The result is a complete STEP 7 project again.
3. **There is an upload and only some of the sources.** The rest is reconstructed. Where a
   block does not compile to the same bytes, you compare the two and either accept the
   difference or keep the original block.

Afterwards the same project file serves for maintenance: edit a block, write only the changes
into STEP 7, and keep the history.

## What it does

- **Reads a STEP 7 project folder as it is** (the folder that holds the `.s7p`). The project
  is kept whole in one `.sclb` file; the original is never changed.
- **Lifts SCL back from the machine code.** Each FC and FB compiled from S7-SCL is decoded
  and rebuilt as SCL: IF/ELSIF, CASE, FOR, WHILE and REPEAT, calls, STRUCTs, ARRAYs, ANY
  pointers, timers and counters. A block the lifter does not understand is refused with the
  reason; nothing is guessed. Blocks written in STL, LAD or FBD are decoded to STL and
  copied as they are.
- **Names and comments.** A lifted block has positional names (`IN0`, `OUT6`, `STAT11`). A
  model behind any OpenAI-compatible endpoint, or your own agent working on an exported
  folder of texts, proposes names and comments; you accept or reject them per block, and a
  batch can be undone. Your IO list (Excel or CSV, in the table sclbench writes for you) and
  the plant's manuals can be added as evidence.
- **Back into STEP 7.** `build` writes the SCL, DB and UDT sources, a `Symbols.sdf` and
  `order.txt`, the order to compile them in. The GUI lists the steps for SIMATIC Manager;
  after a write, step 6 shows the blocks that still differ from the original, lets you compare
  and accept a difference, and can keep a lifted block as its original in later builds.
- **Proof that the rebuild is the original.** With STEP 7 at hand (on the same PC or in a
  VM), sclbench imports the build into a copy of the project, compares every block with the
  original (code of every OB, FC and FB, layout and values of every DB), runs both programs
  in PLCSIM and compares the diagnostic buffers.
- **Works beside SIMATIC Manager.** The tray companion `s7daemon` keeps the open project's
  blocks and sources as text files in a git folder, both ways, compares the project with the
  CPU or with an upload, and takes single blocks from either (see below).
- **Evidence for the names.** Tags, alarms and screens of WinCC flexible panel backups
  (`.fwx`, supported OP277 `.psb`), tags, alarms, text lists, screen layouts, key events and
  constant limits of `.hmi` projects, your IO list, and the names of an older offline project
  whose blocks match the upload. The Guide's Evidence step shows what each file gave and what is
  still missing.
- **Is the panel project the one the panel runs?** `Compare panels…` puts a WinCC flexible
  `.hmi` project and a panel backup, or any two of them, side by side: screens, keys and
  buttons, animations, tags, alarms, text lists, limits and connections. It only reads, and says
  what it could not compare. `sclbench hmi diff A B` does the same on the command line, and
  `--html FILE.html` writes a printable self-contained page.

  <img src="img/compare-panels.gif" alt="Compare panels on a made-up bottling line: the .hmi project against the panel backup; F3 on screen Filler sets another bit, the limit of Filler.Level_SP is 95 instead of 80, screen Conveyor has another caption and one more field, two tags have other addresses and one is new; the rows are filtered, and what was not compared is listed" width="100%">

- **Changes after the recovery.** An edited block is kept with its history, and only the changes
  are written into STEP 7. `project stamps` lists the time stamp conflicts STEP 7 would report.
- **On to TIA Portal.** `build --target tia` writes the recovered program as external sources for
  TIA Portal, with its tags and the order to compile them in, and `s7daemon` makes a new TIA
  project from them (see below).
- **S7-1500 memory cards.** `sclbench card` reads the blocks, comments and tag tables that a
  card holds, writes them as text, compares two cards and prepares a TIA Portal project from a card,
  ladder networks and axes included (see below).
- **A report for colleagues:** one self-contained HTML file with the summary, every block
  with its STL and SCL, and the names.

## Quick start on Windows

You need STEP 7 V5.x with S7-SCL; PLCSIM for the run check.

1. Download `sclbench-win-x64.zip` from
   [Releases](https://github.com/ArthurkaX/sclbench/releases) and unzip it anywhere.
2. Start `sclbench-gui.exe`. The program is not code-signed: if SmartScreen stops it, choose
   "More info", then "Run anyway".
3. Open the folder of a STEP 7 project and follow the Guide's six steps: Project; Evidence;
   Reconstruction; Names and comments; Review names; Save.
   In step 6 the window writes the build into STEP 7, compares the blocks that still differ,
   accepts a difference, or keeps the original of a block (a withdrawn keep can be undone).
4. Before writing into STEP 7, run `sclbench.exe vm status` once: it checks that STEP 7's
   `NotiFile.dat` and `RegFile.dat` are writable and prints the `icacls` command to run if not.

The same zip holds `sclbench-gui.exe`, `sclbench.exe` the command line, `s7daemon.exe` and
`s7daemon-cli.exe`, the 32-bit COM helpers, and `README.txt` with the settings they read.
Settings live in `%APPDATA%\sclbench\`, working copies and caches in `%LOCALAPPDATA%\sclbench\`,
and `s7daemon`'s log in `%LOCALAPPDATA%\s7daemon\daemon.log` (details in `README.txt`).
Everything runs locally; code leaves the PC only for the model you configure.

## Command line

```sh
sclbench import --step7 ORIG PLANT.sclb       # ORIG: the project folder (with .s7p or ombstx), or the .s7p itself
sclbench status PLANT.sclb                    # what is left to do, and the next commands
sclbench name PLANT.sclb                      # names from a model (format of the settings: name --help)
sclbench build PLANT.sclb OUT --proposed      # sources, Symbols.sdf and order.txt for STEP 7
sclbench report PLANT.sclb --out report.html  # the HTML report
sclbench verify ORIG REBUILT                  # a rebuilt project against its original
sclbench chain run PLANT.sclb --proposed --original-guest 'C:\work\orig'   # build, import, verify, PLCSIM, compare
```

Every command has `--help`, and `sclbench --help` lists them all. An agent that names the
variables starts from `sclbench export PLANT.sclb DIR`, a read-only folder of texts with the
commands it may run. The whole road, with the STEP 7 steps, timings and what to do when a
step fails, is in [docs/WORKFLOW.md](docs/WORKFLOW.md); the project model and the reasons
behind it are in [docs/DESIGN.md](docs/DESIGN.md).

## Beside SIMATIC Manager: s7daemon

Start `s7daemon.exe`, open a project in SIMATIC Manager and press `Alt+Q`. The window has one
key per command:

- `1` and `2` bring what changed on disk into STEP 7, compiled and read back, and what changed
  in STEP 7 to disk. The files are plain text in `<project>-s7sync`, a git folder.
- `6` compares the project with the CPU, `U` with an uploaded project: the blocks that differ,
  and the two texts side by side. The CPU is only read.
- `R` takes a block from the CPU or the upload into the project. The project is copied first
  to the hidden folder `.<project>-s7backup` beside it; these copies are never deleted
  for you.
- `M` gives a taken block back the names and comments its old version had, where the code is
  the same. After the write the block is compared again, and a difference puts the backup back.

To link a `.sclb` for `R`, `M` and `E`, run `2` once to create `<project>-s7sync`, then open
`0 More` → `E Project evidence` → `N Create .sclb for this project`.

A write that is not safe (a dialog open in the Manager, a block open in an editor) is refused
with the reason. The details are in [tools/s7daemon/README.md](tools/s7daemon/README.md).

## TIA Portal

Needs TIA Portal with Openness on the same PC and a Windows user in the group `Siemens TIA
Openness`; tried with V18 only. TIA asks each time whether the program may connect.

- With TIA Portal in front, `Alt+Q` opens the same window with TIA's own commands: export the open
  project's blocks as text into a git folder, or make a new project from a build.
- `sclbench build PLANT.sclb OUT --target tia` writes one source per block, the tags, and notes on
  what was rewritten for TIA. SCL stays SCL, the other blocks become STL. Failsafe blocks and
  Siemens communication blocks that TIA does not take are left out and listed.
- LAD and FBD come back in TIA itself: the build lists the blocks that were LAD or FBD in
  `tia-graphic.txt`; select them in TIA's project tree, right click, `Switch programming language`. TIA
  redraws them network by network and leaves in STL what it cannot draw (on a real S7-300 program it
  drew 422 of 443 networks). It does this on an S7-300/400 CPU only: for an S7-1500, switch and compile there, then
  use TIA's `Migrate to S7-1500`. Comments of single STL rows are lost there.
- `sclbench tia-verify BUILD EXPORT` compares the texts TIA exports with the build, block by block.
  It compares texts, not behaviour: no program has been run from TIA Portal yet.
- Failsafe blocks are never generated: `sclbench project failsafe PLANT.sclb [--out FILE.html]`
  lists them by group, with their author and language, and writes a printable page of the user's
  blocks (interface, networks and values) for a safety engineer to work from. The page and every
  printed page are marked `NOT VERIFIED - NOT SAFETY SOURCE`; it is a reading aid, not safety
  source.

Hardware configuration and subnets are not carried over.

## S7-1500 memory cards

`sclbench card` reads a card (its folder, a PLCSIM Advanced one too, or a `.img` image of it) and
never writes to it:

```sh
sclbench card list CARD                  # the blocks: number, name, language
sclbench card text CARD OUT              # SCL, STL, DB and UDT texts with their comments
sclbench card tags CARD tags.csv         # the PLC tags, in the table sclbench io import reads
sclbench card xml  CARD OUT              # the documents as the card holds them
sclbench card build CARD OUT             # TIA Portal build folder: flat sources, order, tags and device
sclbench card diff A B                   # two cards: blocks, tags and texts that differ
sclbench import --card CARD PLANT.sclb   # keep the card in a project: status, export, docs, build
```

`s7daemon-cli tia create --build OUT --into NEW_DIR` makes a TIA Portal project from that build folder.
Blocks `card build` cannot write whole are left out and listed in `tia-left-out.txt`.

LAD and FBD networks are named in the text, not drawn, and anything that could not be read stands
there as `??...??`. Know-how protected blocks are not opened.

The documents on a card are compressed with preset dictionaries that are not part of sclbench: they
come from [S7CommPlusDriver](https://github.com/thomas-v2/S7CommPlusDriver) under the LGPL. Copy the
19 `.xml` files of the folder `s7commplus/zlib_dicts` of
[s7commplus-python](https://github.com/gijzelaerr/s7commplus-python/tree/master/s7commplus/zlib_dicts), names unchanged, to
`%LOCALAPPDATA%\sclbench\cache\card-dicts` (Linux: `~/.cache/sclbench/card-dicts`), or name their
folder with `--dicts DIR`. Without them only `card list` works.

## How it is checked

- The decoder and the lifter rest on evidence from STEP 7 itself: sources written for the
  test, compiled by STEP 7 across its compiler options (every pair of option values, whole
  families of conversions and operations), then compared with what sclbench decodes and
  lifts. Each rule has a unit test with those bytes.
- Lifted SCL is compiled again by STEP 7 and compared with the original byte by byte.
- Four test projects written for the purpose by other authors, never seen by the lifter
  before, were taken the whole way: upload, lift, names, rebuild in STEP 7, verify and
  PLCSIM. Code blocks equal to the original after the rebuild: 143 of 146, 60 of 63, 90 of 90
  and 94 of 100 (and 343 of 343 on `testproj/mega`, the project the lifter was developed
  on); every rebuilt program ran in PLCSIM with the original's diagnostic buffer. A block
  that is not equal is reported as such, with the first difference.

Not tested yet: a rebuilt program on real hardware (only PLCSIM), and a program running from TIA
Portal (only its import, compilation and texts).

## Limits

- Recovery is for STEP 7 V5.x (SIMATIC Manager) projects of S7-300 and S7-400. Of an S7-1500 only
  the memory card is read, as text; S7-1200 and TIA Portal project files are not read.
- Only blocks compiled from S7-SCL are lifted to SCL. STL, LAD and FBD blocks, system blocks
  and F-blocks are kept as they are.

## Build from source

Rust edition 2024 with a current stable toolchain (1.94 does not build it; 1.100 does — run
`rustup update stable` if needed).

```sh
cargo build --release                 # target/release/sclbench
cargo run -p sclbench-cli -- --help   # run from source (the package is sclbench-cli)
cargo build --release -p sclbench-gui # the window (gpui), outside the default members
cargo test
cargo clippy --all-targets -- -D warnings
```

The interfaces of STEP 7's own SFCs and SFBs are not in the repository. A build with
`crates/mc7/src/sysif.txt` embeds them; a build without it (the Windows zip too) chooses
the table at run time: a table kept in the user's cache, else on Windows one made once from
STEP 7's Standard Library and kept there. `sclbench sysif build STDLIB [--out FILE]` makes
the table by hand from a STEP 7 Standard Library folder (or a copied library folder on
Linux), and `sclbench sysif status` says which table is in use. Without any table, calls
of system blocks that an upload holds only as stubs keep positional names (`IN0`, `OUT5`),
and some SCL blocks that call one (an IEC timer such as SFB4, for example) are not lifted:
they are copied, as STL. A missing or unreadable library is not an error; one short line
says what is lost and what to do.

A Windows pack (`sclbench.exe`, `sclbench-gui.exe`, `s7daemon.exe`, `s7daemon-cli.exe`, the
32-bit COM helpers, any MinGW runtime DLLs an executable imports, and `README.txt`) is
cross-built with `python3 -I tools/win_pack.py OUT`.

## Layout

- `crates/awl` — STEP 7 AWL/SCL/SDF text sources: parse, split, write.
- `crates/decl` — declaration sections and literals, shared by the text and code readers.
- `crates/s7p` — STEP 7 project folders: DBF/DBT tables, block records and subblocks.
- `crates/mc7` — MC7 machine code and block interfaces to STL text and DB values.
- `crates/lift` — MC7 compiled from S7-SCL back to SCL.
- `crates/hmi` — WinCC flexible panel projects and backups as evidence for names.
- `crates/s7card` — S7-1500 memory cards: blocks, comments and tags as text.
- `crates/stamps` — STEP 7's time stamp conflicts of a program.
- `crates/link` — the channel between `sclbench-gui` and `s7daemon`.
- `crates/db` — the `.sclb` SQLite project store: originals, name layer, run ledger.
- `crates/cli` — the project library (STEP 7 project reading, names, build, verify, chain, VM steps) and the `sclbench` binary.
- `crates/gui` — `sclbench-gui`, the Guide and the Workbench.
- `tools/` — the test gates, the session helper `s7com`, the TIA Portal helper `s7tia` and the tray companion `s7daemon`.
- `testproj/mega` — a test project written for this repository (no customer code).

## License

MIT, see [LICENSE](LICENSE). SIMATIC, STEP 7, S7-SCL and PLCSIM are trademarks of Siemens
AG; this project is not affiliated with or endorsed by Siemens.

This project grew out of [awl-text-sync](https://github.com/ArthurkaX/awl-text-sync).
