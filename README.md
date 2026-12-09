# sclbench

Readable SCL back from SIMATIC S7-300/400 blocks whose sources are lost.

You have a STEP 7 V5.x project, often an upload from a running PLC, that holds the compiled
blocks but not the S7-SCL sources they were compiled from. sclbench reads that project
without changing it, turns the FCs and FBs compiled from S7-SCL back into SCL, lets a
language model or your own agent propose names and comments for the variables, and writes
sources, a symbol table and a compile order that your STEP 7 compiles into the same program.

<p align="center"><img src="img/sclbench-demo.gif"
alt="A tour of the sclbench window on a test project: open an uploaded STEP 7 project, 303 of 335 code blocks come back as SCL, FB51 shown as SCL beside its STL, a model proposes 84 names that are reviewed and accepted, the same block now readable, then the sources for STEP 7 and the HTML report"
width="100%"></p>

This is an independent MIT-licensed tool, not a Siemens product.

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
  batch can be undone. Your IO list (CSV) and the plant's manuals can be added as evidence.
- **Back into STEP 7.** `build` writes the SCL, DB and UDT sources, a `Symbols.sdf` and
  `order.txt`, the order to compile them in. The GUI lists the steps for SIMATIC Manager.
- **Proof that the rebuild is the original.** With STEP 7 at hand (on the same PC or in a
  VM), sclbench imports the build into a copy of the project, compares every block with the
  original (code of every OB, FC and FB, layout and values of every DB), runs both programs
  in PLCSIM and compares the diagnostic buffers.
- **A report for colleagues:** one self-contained HTML file with the summary, every block
  with its STL and SCL, and the names.

## Quick start on Windows

You need STEP 7 V5.x with S7-SCL; PLCSIM for the run check.

1. Download `sclbench-win-x64.zip` from
   [Releases](https://github.com/ArthurkaX/sclbench/releases) and unzip it anywhere.
2. Start `sclbench-gui.exe`. The program is not code-signed: if SmartScreen stops it, choose
   "More info", then "Run anyway".
3. Open the folder of a STEP 7 project and follow the Guide's six steps: Project; Symbols,
   IO and documents; Reconstruction; Names and comments; Review names; Save.

The same zip holds `sclbench.exe`, the command line, and `README.txt` with the settings it
reads. Everything runs locally; code leaves the PC only for the model you configure.

## Command line

```sh
sclbench import --step7 ORIG PLANT.sclb       # ORIG: the folder holding the .s7p
sclbench status PLANT.sclb                    # what is left to do, and the next commands
sclbench name PLANT.sclb                      # names from a model (format of the settings: name --help)
sclbench build PLANT.sclb OUT --proposed      # sources, Symbols.sdf and order.txt for STEP 7
sclbench report PLANT.sclb --out report.html  # the HTML report
sclbench verify ORIG REBUILT                  # a rebuilt project against its original
sclbench chain run PLANT.sclb --proposed --original-guest 'C:\work\orig'   # build, import, verify, PLCSIM
```

Every command has `--help`, and `sclbench --help` lists them all. An agent that names the
variables starts from `sclbench export PLANT.sclb DIR`, a read-only folder of texts with the
commands it may run. The whole road, with the STEP 7 steps, timings and what to do when a
step fails, is in [docs/WORKFLOW.md](docs/WORKFLOW.md); the project model and the reasons
behind it are in [docs/DESIGN.md](docs/DESIGN.md).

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

Not tested yet: real hardware (only PLCSIM), and TIA Portal projects (not supported).

## Limits

- STEP 7 V5.x (SIMATIC Manager) projects of S7-300 and S7-400. Not S7-1200/1500 or TIA Portal.
- Only blocks compiled from S7-SCL are lifted to SCL. STL, LAD and FBD blocks, system blocks
  and F-blocks are kept as they are.

## Build from source

Rust edition 2024 with a current stable toolchain (1.94 does not build it; 1.100 does).

```sh
cargo build --release                 # target/release/sclbench
cargo build --release -p sclbench-gui # the window (gpui), outside the default members
cargo test
cargo clippy --all-targets -- -D warnings
```

The interfaces of STEP 7's own SFCs and SFBs are not in the repository. Without them,
calls of system blocks that an upload holds only as stubs keep positional names (`IN0`,
`OUT5`); with STEP 7 installed, `tools/gen_sysif.py` writes them into
`crates/mc7/src/sysif.txt` from its Standard Library (see the script's help), and the next
build uses them.

A Windows pack (both executables, the MinGW runtime and the STEP 7 scripts) is
cross-built with `python3 -I tools/win_pack.py OUT`.

## Layout

- `crates/awl` — STEP 7 AWL/SCL/SDF text sources: parse, split, write.
- `crates/decl` — declaration sections and literals, shared by the text and code readers.
- `crates/s7p` — STEP 7 project folders: DBF/DBT tables, block records and subblocks.
- `crates/mc7` — MC7 machine code and block interfaces to STL text and DB values.
- `crates/lift` — MC7 compiled from S7-SCL back to SCL.
- `crates/db` — the `.sclb` SQLite project store: originals, name layer, run ledger.
- `crates/cli` — the `sclbench` command line.
- `crates/gui` — `sclbench-gui`, the Guide and the Workbench.
- `tools/` — the test gates and the STEP 7 scripts (`tools/step7/*.ps1`).
- `testproj/mega` — a test project written for this repository (no customer code).

## License

MIT, see [LICENSE](LICENSE). SIMATIC, STEP 7, S7-SCL and PLCSIM are trademarks of Siemens
AG; this project is not affiliated with or endorsed by Siemens.

This project grew out of [awl-text-sync](https://github.com/ArthurkaX/awl-text-sync).
