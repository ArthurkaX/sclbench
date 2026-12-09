# Workflow: from an upload to a verified rebuild

For an engineer with STEP 7 V5.x and a Windows VM. Goal: take the blocks uploaded from a
PLC, recover readable SCL, name the variables, rebuild the project in STEP 7, prove it
equals the original and hand colleagues a report. Times are from a project of about 220
blocks. `PLANT.sclb` is the sclbench project file, `ORIG` the STEP 7 project folder (the
one holding the `.s7p`), `C:\work` the guest's working root, `vm1` the libvirt domain.

Every command has `--help`; the run ledger (step 14) records what was done. The GUI
Guide walks the same road in six steps (Project; Symbols, IO and documents;
Reconstruction; Names and comments; Review names; Save): steps 2, 5, 6, 7, 8 and 9
below are those, under the same names, and the VM steps 10 to 12 are the advanced
option the Guide leaves out.

## 1. Get an upload

Upload the program from the PLC with STEP 7 (SIMATIC Manager, PLC > Upload to PG) into a
new project, or from PLCSIM (`vm smoke --keep` leaves PLCSIM running for that). Keep the
result as ORIG. Fails: a block the PLC does not give up (know-how protected, F-system blocks do not
download to PLCSIM) stays missing or is copied; `verify` reports what is missing.

## 2. Project: import into a .sclb

```sh
sclbench import --step7 ORIG PLANT.sclb
```

Keeps the project folder whole in one SQLite file (created when missing). Seconds to
minutes, no VM. `ORIG` is the folder holding the project's `.s7p` file (the `.s7p` itself
does too), not a single block file: a folder without a `.s7p`, or a path that does not
exist, is refused with what to give. The original is never changed; names are a layer
over it. The GUI does this on "Open STEP 7 project", with the file beside the folder
(`<folder>.sclb`).

## 3. Status

```sh
sclbench status PLANT.sclb          # --json for tools
sclbench status PLANT.sclb --by-block   # also one line per FC, FB and global DB
```

Lists the originals (kind and size; `--paths` adds where they came from), per program the
variables by class, each counted once and as the export's `INDEX.md` counts them:
`positional` (left to name), `proposed`, `accepted`, `inherited` (a STRUCT member passed whole
to a formal, named there), `own` (the project's own declarations, RET_VAL); then the rows of
the name layer and the commands to run next. Look here first after every step.

## 4. Offline project (optional)

If the plant also has the offline project (the program as written, with names and
comments), keep it as a second `.sclb` and compare:

```sh
sclbench import --step7 OFFLINE_DIR OFFLINE.sclb
sclbench verify OFFLINE.sclb PLANT.sclb --reconcile      # --json for tools
```

Per block: code equal, code differs, DB equal, DB actual values (structure equal, live
values differ: not a failure), DB layout differs, only offline, only upload, UDTs only
offline (counted). Exit 1 only for code differs, DB layout differs and only upload.
Names of an equal block can then be taken from the offline one: `project stl` and
`project lift` take `--names-from OFFLINE.sclb` (or a block folder id of the same
project), which names the blocks of an upload that keep no declaration text from the
offline block of the same kind and number whose interface matches; `project verify`
takes it too. The GUI Guide has no step for this.

## 5. Symbols, IO and documents (optional)

- IO list: `sclbench io template PLANT.sclb IO.csv` writes every I/Q/PI/PQ address the
  code uses, for you to fill `Tag` and `Description` from wiring diagrams or the plant's
  own IO list; `sclbench io import PLANT.sclb IO.csv` takes it back, and
  `sclbench io check PLANT.sclb` shows IO the code uses that no list names and the
  reverse. The list may be a CSV or a TSV (fields `;`, `,` or TAB), UTF-8, UTF-16 or
  cp1251/cp1252, or a STEP 7 symbol table export (`.sdf`); the columns are found by their
  header (address/operand, name/tag/symbol, comment, and the Russian and German words for them)
  or given with `--sheet-cols`; without a header the cells tell them (addresses, one word a
  row for the name, several for the description, data types), and when they cannot, the error
  gives the `--sheet-cols` line to try; `io import --help` lists the spellings an address takes.
  An `.xlsx` must be converted first (`soffice --headless --convert-to csv FILE.xlsx`).
- Documents: `sclbench docs PLANT.sclb add FILE...` keeps the plant's manuals,
  descriptions and alarm lists as text (a PDF or a Word file is refused with the way
  to get text out of it); `sclbench docs PLANT.sclb` lists them. They land in the
  export as `docs/`, and an agent cites `docs/FILE:LINE` for a name it takes from one.
- Symbols: `sclbench symbols PLANT.sclb` lists the program's symbols (the symbol table's and
  those the code uses) with the name shown; a symbol is named like a variable of the block
  `SYMBOLS` (`rename PLANT.sclb SYMBOLS M10.3 pump_on`).

## 6. Reconstruction

STL to SCL runs by itself in the GUI on opening. From the command line the project
`status` shows how many FCs and FBs lift; two forms of `project lift` write the sources:

```sh
sclbench project lift PLANT.sclb FC7             # that block alone, to stdout
sclbench project lift PLANT.sclb --out DIR       # every FC and FB, one line per block
sclbench project lift PLANT.sclb FC7 --out DIR   # only FC7, into DIR/FC7.scl
```

`--out DIR` without a block writes every FC and FB and wants DIR empty or new; with a
block it writes only that one, beside the files of earlier runs. A refused block gets no
file and its status line says why. `project lift PLANT.sclb BLOCK` alone tells a refusal
on stderr and **exits 3** (0 a block lifted, 1 the block is not found, 2 a bad command
line; `--out` runs complete with 0, refusals counted). `project stl` prints the STL of
any block. A block that does not lift (STL, LAD, FBD, or an SCL block the lifter refuses)
is kept as the project holds it and copied at the build.

## 7. Names and comments

Lifted SCL is readable only with names. Names are a layer over the original: nothing in
the code changes, only what a variable is called. The GUI offers a model endpoint or your
own agent (the export folder and a task to copy); the commands below are the same two ways.
Check the block first: `sclbench context PLANT.sclb FB61 --only header` opens with `scl` or
`stl` (a refusal named there when the SCL block does not lift). A block that stays STL is
copied at the build, so names given to it are stored, reviewed and then left out of the
sources. `status` says so in one `kept` line per program (`N names in M blocks are left
out of a build …`, the first five blocks, the rest in `--json`) and a `propose` batch in
one line at its end; the reason is `is not SCL (copied as it is)` for STL, LAD and FBD
blocks and the lifter's own for an SCL block it refuses.

- Main way, a model: `sclbench name PLANT.sclb --agent DIR` (DIR is the folder `sclbench
  export` made) runs one conversation per unit (a block, a global DB, a group of symbols),
  callees before callers, `--jobs` at once. The model reads DIR with `list_dir`, `read_file`
  and `grep` and gives names with `propose` (a dry run first); each name passes the checks of
  `propose` and is stored as a proposal of source `llm`, with a comment and its evidence.
  Without `--agent` one request per unit carries `context --json`. The settings (endpoint,
  key file, model) are in `~/.config/sclbench/llm.toml`, format in `sclbench name --help`; the
  host the code goes to is printed first. Replies are cached, a repeated run asks nothing;
  the run is a line of `sclbench runs` (kind `name`). `--dry-run` writes nothing.
- Fallback, an agent or script of your own: `sclbench context`, `vars`, `grep`, `symbols` show what a block does;
  `sclbench propose PLANT.sclb --file NAMES.json` (array of `{block, var, name, why,
  comment}`) stores proposals; `--dry-run` checks them and prints one line per entry (the
  verdict, and the reason when refused, with a name the checks take: `try 'Enable'`),
  `--refused` prints only the refused entries and the summary, `--like FB10 FB11` copies the
  names to a block declared alike. `rename` proposes one name.
- Reading as files: `sclbench export PLANT.sclb DIR` draws the project as a read-only folder
  an agent reads with `grep`, `cat` and `ls`: `blocks/FB10.scl` (lifted SCL, else `.awl`;
  accepted names and proposals waiting, each marked `// proposed #ID: comment` at its
  declaration; first line: symbol, callers, instance DBs), `db/`, `udt/`, `symbols.csv`,
  `io.csv`, `docs/` (the plant's texts in UTF-8, when the user gave any), `calls.md` (callers
  with actuals) and `INDEX.md` (what lies where, per block the variables positional, proposed,
  accepted, inherited and own as `status` counts them, the words the name checks refuse by
  class, the order of work from the bottom of the call graph up, how to name, the documents and their
  lines; "Accesses past a DB's end": each block's accesses by a constant address outside the
  DB's length, whose lines end `// past the end of ...`). The store remembers the folder and draws it again after `propose`, `rename`,
  `accept`, `reject`, `withdraw`, `recheck --withdraw`, `io import`, `docs add` and
  `view --apply`
  (only the files that changed are written; a failure is a warning and the names stay);
  `export PLANT.sclb --refresh [DIR]` does it by hand. Edits in the folder are overwritten.
  A Rust caller uses `sclbench_cli::project::export::refresh(store, dir)`.

## 8. Review names

`sclbench names PLANT.sclb --status proposed --source io-truth` lists one source at a
time (`--block FB10` and `--var` narrow it further, the filters `names --help` lists),
then `sclbench accept PLANT.sclb ID...` or `reject`; `withdraw` takes a proposal back.

A name has one source, the filter `--source`: `io-truth` (a row of the IO list), `agent`
(a script or a person's JSON file, through `propose`), `llm` (`sclbench name`), `offline`
(`names-from`, the plant's offline project) and `user` (a name you gave with
`rename --accept`). In the GUI Guide: a summary per block, accept or reject per block,
Accept all (with the count confirmed), and undo of the last batch.

- GUI Workbench: `sclbench-gui PLANT.sclb` (build it with `cargo build -p sclbench-gui`). The
  proposals panel lists them with their evidence (`why`), filters by block, source and
  text, and accepts or rejects the shown rows. "Proposed names" shows the code as if
  they were accepted, without changing anything.

Fails: a proposal is refused when the name is not an S7-SCL identifier (24 characters,
no keyword, no address) or not unique in its block; the refusal is listed and the exit
code is 1. Proposals made before a rule existed are checked again whenever they are
applied (build, report, GUI preview) and skipped; only `build --proposed` prints a
`skip` line for each on stderr, `report` and the GUI preview skip them silently.
`sclbench recheck PLANT.sclb [--withdraw]` is how you find them: the checks are only run
when a name is applied, so a project whose rules grew or whose blocks changed can hold
proposals that never would pass now; `recheck` lists them with the reason, `--withdraw`
takes them all back undecided, so the variable is free to be named again.

## 9. Save: build the sources

```sh
sclbench build PLANT.sclb OUT              # OUT defaults to build/ beside the .sclb
sclbench build PLANT.sclb OUT --proposed   # proposals waiting count as accepted
```

Writes `OUT/<plc>/`: one `.scl` per FC and FB that lifts, `.awl` for DBs and UDTs,
`Symbols.sdf`, and `order.txt` (compile order; `copy` for a block that does not lift,
taken over from the original). The GUI's Save step writes the same folder with short
steps for SIMATIC Manager (import `Symbols.sdf` over the old table, compile the sources in the
order of `order.txt`) and the HTML report of step 13; no VM is needed for it.
A second for a hundred lifted blocks, about a minute for 300 (debug build). OUT is refused when it holds files but no
earlier build. After a change of names, `sclbench build PLANT.sclb OUT --patch OUT_BEFORE`
(OUT_BEFORE the build imported before) writes `patch.txt` beside `order.txt`: only the
blocks that must compile again, the others `copy`, for `import_build.ps1 -OrderFile
patch.txt` over the project the earlier import made. Its first output line says
`patch.txt: N sources to compile (of M)`, and the ledger line says `patch of OUT_BEFORE`
or `full`.

## 10. VM setup (once)

The VM runs STEP 7 and PLCSIM; sclbench drives it through the QEMU guest agent.
Steps 1 to 9 and the report (step 13) need no VM: `sclbench vm status` without a
`vm.toml` says so on its first line, before the format, and exits 1.
On the user's own Windows PC beside STEP 7 none of this is needed: see the note at the end
of step 12.

1. Settings in `~/.config/sclbench/vm.toml` (local, never committed; the format is in
   `sclbench vm --help`):

   ```toml
   domain       = "vm1"                 # libvirt domain with the guest agent
   shared_host  = "/path/on/host"       # folder the guest sees as shared_guest
   shared_guest = 'X:\share'
   work_guest   = 'C:\work'             # imp\ and sim\ are made under it
   user         = "dev"                 # interactive user of the STEP 7 session
   import_task  = "sclbimp"             # scheduled tasks, see below
   smoke_task   = "sclbsim"
   ```

   Optional keys: `connect`, `import_launcher`, `smoke_launcher`, `step7_dir`,
   `codepage`, `stall_minutes` (10), `poll_seconds` (15), `max_minutes` (240).
2. Two scheduled tasks in the guest, Run As the interactive user, "Interactive only",
   running 32-bit PowerShell on the launcher files (`<work_guest>\imp\runimp.ps1`,
   `<work_guest>\plcsim_up.ps1`). STEP 7's COM and PLCSIM need that user's desktop
   session; a plain remote session cannot do it. sclbench writes the launcher each time.
3. The shared folder: the host path `shared_host` is the guest's `shared_guest`. A build
   under it is used in place, otherwise it is copied there.
4. NotiFile/RegFile rights: Users need write access to `NotiFile.dat` and `RegFile.dat`
   in `Siemens\Step7` (Program Files). Without it STEP 7 waits about 5 s on every change
   and download: an import of 770 blocks took 2 h 47 min instead of 6 min. `vm` refuses
   to start without the right and prints the `icacls` line; `--fix-acl` grants it. The
   right can disappear (a process recreated the files): check again before long jobs.
5. SCL compiles and PLCSIM must not run at once: a running PLCSIM holds the STEP 7
   licence and the next SCL compile waits on a dialog nobody sees. `vm` stops leftovers
   before each job: in the guest always, on this PC only with `--kill-step7` (otherwise it
   refuses while they run, as they may be the user's own editors).

## 11. Check the guest, import, verify, smoke

```sh
sclbench vm status                        # exit 1 when the guest is not fit for a job
sclbench vm import --original GUEST_ORIG --build OUT --name rebuild --fetch REBUILT --record PLANT.sclb
sclbench verify ORIG REBUILT --record PLANT.sclb
sclbench vm smoke --project GUEST_ORIG    --record PLANT.sclb --note original
sclbench vm smoke --project GUEST_REBUILT --record PLANT.sclb --note rebuild
```

- `vm status`: agent answers, STEP 7 helper and PLCSIM processes, the NotiFile/RegFile
  right, the two tasks, windows of the user's session; exit 1 on a window of STEP 7, PLCSIM or
  `SCSDialogX` left open (a job in the guest closes it by PID first; on this PC it refuses without
  `--kill-step7`). A silent agent means the VM itself
  hangs (it happens after hours of work): restart it by hand, sclbench cannot.
- `vm import` (about 3.5 min): the build is imported into a copy of the original in the
  guest, SCL is compiled by STEP 7. Prints `compiled N, failed M, kept K`; a failed block
  is copied back from the original and its SCL error is in the transcript in `--out`
  (default `vm-out/`). Block names under `--name` are letters and digits only.
  `--original` and `--project` are paths in the guest; `--build` is a host path: the build folder `OUT` itself,
  which holds the block folder (`OUT/00000001`, as `chain run` passes its `WORK/build`), not a folder inside it.
- `verify` compares code of every OB/FC/FB, layout and values of every DB and layout of
  every UDT, original against rebuild; exit 1 on any difference or missing block. It
  needs the rebuilt project on the host: `vm import --fetch DIR` copies it back (a new or
  empty folder, through the shared folder). About 1 s. After the fetch the run removes
  from the shared folder what it put there itself (its build copy, launcher and output);
  `vm smoke` does the same with its launcher and the fetched summary, log and buffer, once
  they are on the host (not after a failed fetch); `--keep-share` leaves them.
- `vm smoke` (about 3.5 min each): memory reset, download, RUN, mode and diagnostic
  buffer. Prints `download ok N failed M` (never 0 blocks), `state end`, the number of
  events; exit 1 when the test failed (no block downloaded, a step failed), after it is
  recorded; some blocks failed (`differs`) is exit 0. `--template`, `--iface 1`, `--program-path` are for an upload whose station
  reaches PLCSIM only through a template or a given interface. Compare the original and
  the rebuild: same counts, same `state end`, same buffer without time stamps.
- If a log does not grow for `stall_minutes`, the job stops, lists the windows of the
  user's session and the log's last line and exits 1: it names the window that is the likely
  cause (a modal dialog in a session no one sees is the usual one), or says that the script
  itself may hang when none is open. A source line of 255+ characters, or a name read as an address or keyword,
  can make STEP 7 compile a block to nothing without an error; check the SCL errors in the
  transcript.

## 12. All of it in one command

```sh
sclbench chain run PLANT.sclb [--proposed] --original-guest 'C:\work\orig' [--template GUEST_DIR] [--iface 1]
sclbench chain run PLANT.sclb --from smoke-orig        # resume where it stopped
sclbench chain run PLANT.sclb --only compare [--diag-orig FILE --diag-new FILE]
```

Steps in order: `build`, `import`, `verify`, `smoke-orig`, `smoke-new`, `compare`
(the two diagnostic buffers without time stamps). The VM steps call the same driver as
`sclbench vm`; the imported project is fetched to `WORK/import/project` for `verify`.
Each step is a run in the ledger with `args` starting `chain=ID step=STEP`; `compare` is
recorded as its own kind, `compare` (shown as "Diag Buffers" in the report and the GUI).
State is in `chain/` beside the store (`chain.json`, `--work DIR` to change). A `failed`
step stops the chain; `differs` is recorded and the chain goes on; exit 1 unless every step
is ok. `--from STEP` resumes with what earlier steps left, `--only STEP` runs one; a step
run again forgets what depends on it. `--original-guest`, `--folder`, `--template` and
`--iface` are remembered for later runs; the last two reach both smokes.

Full chain, two projects (debug build):

| project | build | import | verify | smoke original | smoke rebuild | in all |
|---|---|---|---|---|---|---|
| 217 blocks, own station | 1 s | 211 s | 1 s | 211 s | 226 s | ~11 min |
| 432 blocks, `--template` station | 77 s | 260 s | 0 s | 414 s | 397 s | ~19 min |

A smoke through a template station loads about one block a second.

Fallback, when one VM step cannot run through the driver: do it by hand (the scripts in
`tools/step7`) and give the chain its results:
`--from verify --imported HOST_DIR --imported-guest GUEST_DIR`, and for smokes made outside
`--diag-orig` / `--diag-new` (with `--from smoke-new` or `--only compare`).
The smoke tests themselves run in the VM (or on this PC with STEP 7, mode local): a
`chain run --only compare` without them says so and names the two files their
`LOG.diag.txt` gives, a `smoke-orig`/`smoke-new` step or a `plcsim_smoke.ps1` made by hand.

### On the user's own Windows PC (mode local)

On a PC with STEP 7 installed, the same commands run the same scripts on this PC, in 32-bit
PowerShell as the current user, on local paths (`mode = "local"` is the default there; see
DESIGN, "Platforms"). No `vm.toml` is needed, no scheduled task and no shared folder: omit
`domain`, `shared_*`, `user`, `*_task` and pass `--original` / `--project` as ordinary local
paths (`C:\S7Proj\plant`), the folder holding the project's `.s7p`. `import_build.ps1`,
`plcsim_smoke.ps1` and `vm status` work as in steps 11 and 12, `chain run` included.

- Deliver it with the Windows pack: `python3 -I tools/win_pack.py OUT` cross-builds
  `sclbench.exe` and `sclbench-gui.exe`, adds the mingw DLLs, `tools/step7/*.ps1` and a
  README into `OUT/sclbench-win-x64/` and its zip. Settings are `%APPDATA%\sclbench\`,
  the cache and the working copies under `%LOCALAPPDATA%\sclbench\`.
- Before a job, close SIMATIC Manager and the SCL editor: a job refuses while s7sclapx,
  s7kafapx, s7wsvapx or s7tgtopx runs and names them; `--kill-step7` stops them instead
  (with any change not saved). PLCSIM (`s7wsvapx`) holds the STEP 7 licence too, so a job
  stops it at its end; `-Keep` of a smoke test made by hand leaves it up on purpose.
- The rights on NotiFile/RegFile (step 10.4) can only be granted by an administrator of
  that PC: `vm status` reports them, `--fix-acl` changes nothing there, and a refusal
  prints the `icacls` line.
- The scripts run with `-ExecutionPolicy Bypass`; a group policy set to `AllSigned` blocks
  them, and what PowerShell says goes to `<log>.stderr.txt` beside the job's log.

## 13. Ledger and report

```sh
sclbench runs PLANT.sclb               # builds, imports, verifications, smokes, newest first
sclbench runs PLANT.sclb --items 7     # per-block items of run 7
sclbench runs PLANT.sclb add --from import.json   # a run made by hand (also a log)
sclbench report PLANT.sclb --out report.html [--proposed]
```

`report` writes one self-contained HTML file (no external requests, file names only, no
full paths): summary, naming progress, a filterable block table (with Build, Import and Verify badges per block and filters
on them) with STL, anonymous SCL and named SCL per block, and the pipeline results
(including Diag Buffers). Send the file to colleagues; check
it for anything private first, as comments and names come from the project.

## 14. In the GUI

`sclbench-gui PLANT.sclb`. Summary (the start view): what is lifted and named, a card per
kind of run (build, import, verify, smoke, Diag Buffers) with verdict and time; a click on an unnamed
block opens it. Pipeline: every run newest first with tool, args and note; "Show N items"
lists the blocks of a run and a click on a block opens it. The proposals panel and the
"Proposed names" toggle are described in step 8. The block tree and each block's header carry Build, Import and Verify badges. The GUI reads the project; names are
changed from there only through accept and reject.

## 15. Maintenance: a change after the closure

The plant runs on the rebuilt project; a comment, a constant or an initial value changes.
Edit the source the build writes, keep it in the store, import only what it touches, and
prove that nothing else changed:

```sh
sclbench edit PLANT.sclb FB110 --show [--proposed] --build chain/build > fb110.scl    # the text a build writes now
#   ... change fb110.scl (any editor; cp1252 or UTF-8) ...
sclbench edit PLANT.sclb FB110 --from fb110.scl [--proposed] --build chain/build --note "speed limit 95 %"
sclbench edit PLANT.sclb                       # the edits in force; `edit PLANT.sclb FB110`: its versions
sclbench build PLANT.sclb OUT2 [--proposed] --patch chain/build   # BASE: the build the last import took
sclbench vm import --original 'C:\work\orig' --onto 'C:\work\imp\PLANTimp' \
    --build OUT2 --name PLANTm1 --fetch IMPORT2 --record PLANT.sclb
sclbench verify chain/import/project IMPORT2 --expect-changed FB110,DB111
sclbench vm smoke --project 'C:\work\imp\PLANTm1imp' [--template GUEST_DIR] [--iface 1] --record PLANT.sclb
```

- A source STEP 7 refused in BASE's import (the original is in the project there) compiles again
  with the next patch, though unchanged: the report names it. The patch reads
  `BASE/<plc>/import.json`, which `vm import`, `chain` and `import_build.ps1` run on that folder
  leave; for an import made elsewhere copy its summary there, else the report says there is none.
- `--build chain/build` (the last build of this `.sclb`, edits included) gives `edit` the generated
  text with no lift; without it `edit` builds the whole program again (seconds to minutes).
- `--proposed` exactly when the chain built with it (`proposed = true` in `chain/build/.sclbench/build.toml`):
  the generated text, the block's name in it and the patch's base are that build's.
- `patch.txt` compiles the edited blocks and what names them (callers, instance DBs, users
  of a DB or UDT, as STEP 7 checks time stamps); every other block is `copy`, taken over from
  the previous import. `--onto` is that import's project in the guest (`imported_guest` of
  `chain/chain.json`); it is only copied, and `--original` stays the project a failed source's
  block is put back from. The new copy is `imp\NAMEimp` (`--name`).
- Verify against the previous import (`chain/import/project`), not the original: it holds the
  same restored and synthesized blocks. List only blocks whose code or values change: an SCL
  comment compiles to the same code and verifies equal. Exit 0: exactly those differ.
- An edit changing an FB's declarations (a static added, a type changed) reaches what the build
  derives from them: an FB of a cycle compiles first from a stub cut from the edit, its instance
  DBs are written without the values of variables the edit removed or retyped (they take the
  FB's initial values; report lines `edit ... values of ... left out`), and the patch compiles the
  FB, its instance DBs and every block calling it or reading them. Static variables added after
  the last one move no other variable: the code reading the instance DBs stays the same.
- An edit of a UDT (a member added, retyped or removed) is followed into every DB holding it
  (members, arrays, a DB of the UDT, instance DBs of FBs declaring it, other UDTs): values of a
  member removed or retyped are left out and take the initial value; the patch compiles the UDT
  and every source naming it.
- Copied blocks (an OB, STL, a DB copied) keep the interface they were compiled with. `build`
  refuses, exit 1 and nothing written, when an edit changes what one of them was compiled
  against: parameters of an FB or FC it calls (types or order; a name is no change), members of a
  UDT it names, variables of an FB whose instance DB is copied, the layout of an FB a copied FB
  holds as a multi-instance (a static added too: `FB10 copied FB20 (STAT1)`), a DB it names whose variables the
  edit moves (an FB's, a UDT's or the DB's own declarations) when its code reads at or past the
  first moved variable, or reads the DB through an address it computes or does not show (the
  `stale` line names the addresses; a copy reading only below is no refusal). A copy naming no
  such DB is read the same way when a caller leaves it open (an STL FC reading `L DBW 18` after
  its caller's `OPN DB 220; UC FC 5`) or passes it for a BLOCK_DB formal (`OPN #dbp`): the line
  says which caller (`FC5 (DBW 18 in DB220, which OB1 leaves open)`); a source caller counts
  as leaving open any moved DB it names. Keep the interface, take the edit
  back, or build with `--allow-stale-callers` and change the blocks the report's `stale` lines
  name in STEP 7 after the import. `merge build` refuses a store with edits in force.
- `edit --revert` takes a block back to the generated source (its versions stay); a build
  whose generated text is no longer the one an edit was made over says so in its report.
