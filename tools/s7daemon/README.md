# s7daemon: a tray companion for SIMATIC Manager

s7daemon keeps a git folder of text files in step with a STEP 7 V5.x project open in SIMATIC
Manager: blocks that no source defines as STL (`.awl`), and the project's sources (`.scl`, `.awl`)
as they are. A change on disk goes into STEP 7 compiled and checked; a change made in STEP 7 comes
back to disk. It runs outside the Manager on the same Windows PC:

- the open projects are found by the Manager's window titles, the user's selection is read from
  its tree and list (`TVM_`/`LVM_` messages);
- what changed in a project is read straight from the project's tables through `sclbench-s7p`
  (files opened shared read+write, no COM for an unchanged object); a batch COM call reading
  properties only is the fallback when the tables cannot be read;
- STEP 7 is driven through a 32-bit COM helper without a manifest (without one the Manager is
  notified of the change and shows it without F5). By default (`helper = rust`) it is the session
  helper `s7com32.exe` (crate `tools/s7com`: one process for a whole run, the project opened once,
  commands and answers as JSON lines on its stdin and stdout, `s7com::protocol`, the same
  safeguards and answers; it also has the batch steps of an import: sources added and compiled
  one by one with each one's error pane, blocks removed, generated and copied). The two one-shot
  C helpers `s7read32.exe` and `s7write32.exe` stay beside it as the fallback (`helper = c`, or
  when `s7com32.exe` is missing).
  `s7daemon-cli import-build --project COPY --build PLC [--original ORIG] …` imports a build
  into a copy of the project over the session helper (`ops/import_build/`): `import.log` (each line on stdout
  too, then `sclb-import-done`) and `import.json`, exit 0/1/2; it takes `s7com32.exe` beside it
  whatever `helper =` says. It compiles each source over its block instead of removing the
  block first: STEP 7 then keeps the interface stamp of an interface left as it was, and the
  kept blocks calling it get no time stamp conflict (on four test projects 23, 33, 47 and
  66 conflicts became 0, the same verify; a block whose code stamp does not move was not
  written and fails as before; a DB compiled over itself whose UDT or FB got a new interface is
  compiled once more into a gap, so its own stamp is new too). After the main compile,
  `import-build` checks time stamp conflicts with `sclbench-stamps` and recompiles conflicted
  SCL/STL callers and UDT users inner-to-outer (and regenerates conflicted DBs, removing `.awl`
  DBs first so STEP 7 issues a fresh stamp) until 0 conflicts, no progress, or 8 rounds,
  recording `"recompiled"` in `import.json`. `--remove-first` removes each
  block before its source compiles. By default it then compiles every kept block still in
  conflict: a code block from STEP 7's generated source over the block, an instance/global DB
  after removing its old block (the generated text holds its values, and the new DB gets the
  new interface stamp); one whose MC7/local data/interface (or DB values/layout) changed goes
  back from its original. `import.json` lists the blocks left in conflict (`"in_conflict"`) and
  why (`"conflict_reasons"`: SCL `BLKLANG=4`, `E_FAIL`, or its generated source wrote no
  block); `--no-restamp` skips that pass (`sclbench vm import --no-restamp` passes it on, and a
  block put back names the fields that differ). During a multi-block `GenerateSource` pass,
  `s7com32` holds one `S7kafapx.exe` COM server alive so STEP 7 reuses it instead of restarting the
  editor per block, and releases it afterwards without touching any editor already open. `sclbench vm import` and `chain run` run it in the
  guest's scheduled task;
  the daemon's write (`write_build`) calls `ops::import_build` directly.
  `s7daemon-cli online-list --project PATH --out FILE [--program NAME] [--parent NAME] [--no-compare] [--only BLOCKS]`
  writes the CPU's blocks beside the offline project's as the TSV `sclbench online compare --from`
  reads (read-only: `Program.OnlineBlocks`, properties and `CompareOnlineOfflineEx`); `online-upload
  --project PATH --blocks FC12,DB3 --into NEW_DIR` copies the project to a fresh scratch folder
  (`sclbench-scratch.txt`) and `Upload(1)` chosen blocks from the CPU into it, never into the CPU or
  the project. Both use `s7com32.exe` and never `UnattendedServerMode`.
  `s7daemon-cli plcsim-smoke --project DIR --out LOG [--seconds N] [--program-path P] [--template DIR] [--iface N] [--keep] [--test-abort BLOCK]`
  runs the PLCSIM smoke test over the same helper: memory reset, download of the program's blocks
  (a connection error is retried after reopening the project), RUN, the end mode and the diagnostic
  buffer; it writes the text log `LOG` (`OK|ERR step : text`), the summary `LOG.json` and the
  buffer `LOG.diag.txt`. `plcsim-diag --project DIR --out FILE [--program-path P]` reads a running
  CPU's diagnostic buffer through `IS7Module6`. Download and state commands are refused unless
  the target is PLCSIM (the ProSim object is connected, `s7wsvapx.exe` runs in this session and
  the picked interface names PLCSIM); PLCSIM is stopped by PID in that session unless `--keep`.

The same code runs as a tray program (`s7daemon.exe`, built from `tools/s7daemon-app`: the quick
window drawn with gpui, the Win32 menu as its fallback) and as a console program for agents and
scripts (`s7daemon-cli.exe`, built from this crate).

## Build

On Linux, from the workspace root (needs the `x86_64-pc-windows-gnu` Rust target and the mingw-w64
compilers, `i686-w64-mingw32-gcc` for the helpers):

```sh
cargo build --release --target x86_64-pc-windows-gnu -p s7daemon -p s7daemon-app --bins
sh tools/s7daemon/helper/build.sh        # C helpers s7read32.exe, s7write32.exe (fallback) beside them
cargo build --release --target i686-pc-windows-gnu -p s7com   # s7com32.exe
```

`s7com32.exe` lands in `target/i686-pc-windows-gnu/release/` and goes beside `s7daemon.exe`; it
needs the `i686-pc-windows-gnu` target and imports no mingw runtime DLL. On Linux `s7com` builds
without COM: its protocol and the client (against a fake helper) are tested there.

All four land in `target/x86_64-pc-windows-gnu/release/`; `s7daemon.exe` is stripped by the
release profile of `s7daemon-app` (about 33 MB: it carries gpui). `helper/build.sh` fails if a
resource section (a manifest) got into a helper. `tools/win_pack.py` puts them into the Windows
pack. On Linux `cargo test` builds the library and the console program and runs the unit tests
without the Win32 parts; `cargo test -p s7daemon-app` runs the windows' (keys, pages, choices, the
failed start), and `cargo run -p s7daemon-app` opens the quick window on a made-up project, to look
at it (`cargo run -p s7daemon-app -- conflicts`: the conflict window on made-up conflicts, where `E` / `Open in STEP 7` opens the selected block or source via a one-shot `s7com32` `edit`, also exposed as `s7daemon-cli open-editor --project DIR --block NAME|--source NAME`; `-- online`: the project-against-CPU window on made-up data, with a sample side-by-side difference).

## Run

Put the four exes into one folder on the PC with STEP 7 and start `s7daemon.exe`: an icon in the
tray (blue; amber while a run goes, its tip following the run). Its right click (or Shift+F10 on
it) gives a small menu whatever the Manager does: `Open window` with the hotkey (when a project is
open), `Open log`, `Open s7daemon.ini`, `Exit`. The quick window opens with the hotkey (`Alt+Q` by
default) or a click on the icon, over the Manager's window and owned by it. The hotkey is taken
from no program you type in: it is registered while SIMATIC Manager (or one of its dialogs) is in
front and, while a run goes, while a window the run brought up is: one of a process s7daemon
started (a COM helper) or of a STEP 7 program started since the run
began (its compiler, an editor it opened). A STEP 7 editor that was open before the run, and any
other program, keeps the key. When the Manager takes no messages (Windows' "not responding", as
while a run's COM call keeps it busy) the window opens all the same, without it as owner, and says
`SIMATIC Manager not answering`. The window in front is asked for at each foreground event, not
taken from the event: during a 2 STEP 7 starts its LAD/STL/FBD editor as a COM server for every
block, and each one sends foreground events for its windows while the Manager stays in front. Its header: the
sync folder's branch, the project and the time, the sync folder, `online`/`offline`, what changed
on disk since the last sync (`changed: disk N`, `in sync: disk`, `not synced yet`), what is
selected in the Manager, or that the Manager shows a modal dialog, or the run going on and how far
it is (`running: STEP 7 → Disk of plant · generate 120/446 · 18 s`, drawn again while the window
shows; its phases: `snapshot`, `generate N/M`, `compile N/M`, `verify N/M`, `write`, `git`, and
`waiting for your choice on N conflict(s)` while the conflict window is open). A sync folder
linked to a `.sclb` (below, "Edits kept in the `.sclb`") adds `sclbench: plant.sclb · edits 3 ·
built 14:02` after what changed, amber as `sclbench: 2 edits not recorded` while edits wait.
Then one row per command with its key; the main page keeps `1, 2, 3, 5, 6, U, 9` and `0 More`.
`4 Switch branch`, `7 Open in git program` and `8 Settings` moved into `0 More` with the
same digits as their keys, and `4, 7, 8` pressed on the main page still do what they did
(`4` the branch page, `7` the git program, `8` the settings page); no digit has another
meaning. More also has `E Project evidence`. Back returns to More, the row that opened the
page selected. A row that cannot run now stays in its place, greyed, with the reason in place
of its hint (`nothing changed on disk`, `run 2 first`, `wait: busy`, `checking…`,
`no sync folder`); the header says what runs. A failed run's notification names the source and
first compile error (`fc100: line 1: …`, cut at the end when long) instead of `not-written 1`;
the quick window keeps that line for the same project on its next show until the next run or Esc,
and a click on it opens the text report (the window still hides when STEP 7's
editor takes the focus). The Commit message prompt shows no line of the last run. Without a Manager or a project the window (and the Win32 menu) says
so, `SIMATIC Manager is not open` or `No project open in SIMATIC Manager`, with `8 Settings` and
`Q Quit s7daemon` under it. With more than one project open in the Manager a `Tab 1/2` chip
stands beside `online`.

| key | row | what it does |
|---|---|---|
| 1 | Disk → STEP 7 | the blocks, sources and symbol tables changed on disk since the last sync, one by one: check, write (and compile), check again by reading back; of a source holding many blocks (a build's batch) only the changed blocks compile, through a temporary source `s7sync_<name>`, and the source then gets the whole text without a compile (`batch002: FC233 compiled (1 of 60 blocks changed)`; needs `helper = rust`, the C helper writes the source whole); a changed block whose interface changed (its declaration parts, an FC's return type, the FB or UDT a DATA_BLOCK is of), whether its source compiles in part or whole, has the pieces of the same source that name it compiled again with it, and those of other sources too, one temporary source per source, when nothing is pending in them (`; interface changed, compiled with it: FC240, FB12; in other sources: FC300 (batch004), DB233 (db001)`); a source with a change of its own, or a block without a source, is only said in the note (`; callers in other sources not compiled: FC310 (batch004, changed on disk)`), as are the callers when the C helper writes (`FC310 (batch004, needs helper = rust)`), and a caller that does not compile against the new interface fails the whole item: the blocks and the source go back and the callers that compiled first are compiled again as they had been (`FC310 (batch004) does not compile against the new interface of FB233: ...`); in a folder linked to a `.sclb`, a changed block that calls copied blocks without declaration (an upload's) first gets them compiled from STEP 7's generated source (with the declarations the folder's build keeps in `decl/` where that text has none: a know-how protected IEC function), and their original goes back from the `.sclb`'s kept project after the compile, failed or not (`FC12 generated first and put back`; refused before any write when no original can be laid out); in a folder linked to a `.sclb` its hint names the blocks kept as edits (`3 changed on disk · FB110 kept as its edit`); at the end of a run that wrote a block or source, each written program's time stamp conflicts are checked by `project stamps` when sclbench is there (`time stamps: no conflict`; `time stamps: 3 conflicts, open and save: FC240, FB12` as a warning that does not fail the run; sclbench missing or answering nothing is daemon.log only) |
| 2 | STEP 7 → Disk | every block without a source, every source and the symbol table of every S7 program |
| 3 | Compare | disk against STEP 7 against the last sync, per object; a difference opens in the diff program. A block without text in STEP 7 is not `differs`: it is neutral `no source in STEP 7` with its own counter, the note says to open the project in sclbench (`9 Open in sclbench`) and the `GenerateSource` error with its code is in the log; the full reason wraps in the details |
| 5 | Commit | `git add -A` and a commit in the sync folder |
| 6 | Compare with CPU | read-only against the CPU: `online-list` over `s7com32.exe` and `sclbench online compare --json` run in the background with the usual progress, and the gpui window shows the project, connection (or `no connection` with the error text; an empty CPU listing is no connection, since a CPU always lists its system blocks: the text says to check that the CPU or PLCSIM is running and the PG/PC interface is set, no block list shows and `R` is not offered; `s7daemon-cli online-list` fails with exit 1 and the single-block recheck after a take is a failure too), counters equal/differs/only CPU/only offline, F5, the `differences only` filter (on by default), the `Ignore time stamps` checkbox beside it (on by default; also `ignore_time` in `s7daemon.ini`): with it a block whose only difference is time — `time_only`, or `differs` with only `code_time` in `online compare --json` — counts as equal in the counters and the list; without it that block shows as `differs` with the remark `time only`, the blocks on the left and CPU vs offline code time, size and what differs on the right; a Search field (Ctrl+F or `/`) filters the list by block name; a click on a row takes the focus out of Search so the next key is a window key, Ctrl+A selects its text and `/` is typed as a character; the `Name M` button stays on a marked STL block even when the take left it equal; the status line wraps and is cleared for a new comparison, and a new `Show difference` waits behind a running operation instead of reporting `another run is going on` (with a block only offline in Compare with CPU the details say to download it to the CPU or delete it in the Manager); the `Ignore label names` checkbox beside it (on by default; also `ignore_label_names` in `s7daemon.ini`) renders labels of both sides in the neutral order-of-definition form (`M001`, ...) when one side has generated labels (`Mnnn`), never invented names; the `Ignore comments` checkbox beside it (on by default; also `ignore_comments` in `s7daemon.ini`): a CPU and an upload keep no comments, titles and blank lines, so the two texts are aligned by their code, lines without code that differ are left out and a line whose code is equal is no difference (the header says `comments ignored`); off, they show paler and are not counted; Enter or `Show difference` on a differing/only-CPU block uploads it into a fresh marked scratch copy outside the project, decodes both complete texts through `sclbench project diff-text` (the CPU side with `--names-from` the offline project's folder, so declaration names come from the offline block when the interface matches; DB: attributes, structure/types, initial values when both sides have them — never actual values, with `initial values unavailable` in the header when the CPU side lacks them; the header says `names from offline` or, once, `interface differs: no names applied` when the interface did not match) and shows them side by side with highlighted differing lines, synchronized scrolling and N/P jumps; loaded blocks are cached until F5, and closing the window drops the scratch copies; every row shows its source state from `sclbench project sources --json` (`match` / `stale` / `none` / `unchecked`, with the file and reason; AWL sources whose stamps are out of step are checked with the same `--diff` as the take — `--ignore-missing-initials` for a code block, so source-only initial values are a `match` with the note in the detail while DBs, UDTs and blocks with their own initial values still differ — SCL by stamps — except a row a source update made source-newer for a unit whose text s7daemon recorded as unchanged (or itself updated and checked) in the sync folder's `.git/s7sync/source-matches.tsv` (records keyed by program, file and block, with the normalized unit hash and the block's content fingerprint: MC7 code and interface, for a DB its values and layout; a record in the old three-column form is ignored and a block that cannot be read has no evidence), which stays `match` across a daemon restart only while that unit's text and the block content still match, so a user edit of the unit or another block in its place is stale (the daemon session's remembered update result is bound to the same program and block content), and beside it `.git/s7sync/source-not-updated.tsv` records a block whose content changed in a take that did not update its source (unticked, refused or failed; same content before and after leaves the record alone): while its unit text and block content still match, fresh status shows it stale whatever the time stamps say (SCL always, AWL when a stamp-only match skipped the diff), `in_step_blocks`/`record_update` never treat it as in step, and a later successful source update or an edit of the unit or block ends it — and the rest unchecked, `KNOW_HOW_PROTECT` unchecked) and the `Source out of sync` filter shows the stale rows beside `Differences only`; `R` or `Take from CPU` on a differing/only-CPU block opens a built-in confirmation with computed warnings (a source in `Sources`, a DB brings the CPU's data, an instance DB of a differing FB, `KNOW_HOW_PROTECT`, and for a DB whose written structure takes the CPU's layout the count of members that get positional names `STATn` because the CPU layout is not in the project), an AWL or SCL source has the checkbox `Update source (<file>)` on by default (not KHP, and not for an OB in SCL: said before the take, unticked with the reason that only FCs and FBs are lifted): after the block is copied the block's fragment is replaced on the byte range `sclbench_awl::split_source` gives it (the rest of the file, comments, cp1252 bytes and line endings kept) — in `.awl` by STEP 7 `GenerateSource` of the block (decoded text as fallback), in `.scl` a DB's fragment comes from the DB text route (declarations, start values) without a pragma and other blocks are lifted with `sclbench project lift` and its compiler option line from `--report` (the option lines above the block outside comments and strings are accumulated in order, each setting only the keys it names; when all four options are known and equal the lifted block's no line changes, else its own adjacent line is rewritten or the block's full line inserted before it and every known option is put back before the next unit — the former line's own text when it names all four, else a line with only the known values — with comments staying where they are; with no line in effect above the new line is inserted, and when the former options are partial or unknown every later unit the block's line still reaches without a full restore is reported, a differing one named as leaked to, `the option line of FC247 also applies to FC249, which has none of its own`), after compiling the whole source in a fresh scratch copy and comparing all its blocks with the project (`sclbench verify`, code and interface equal; a differing neighbour is proven already stale only when compiling the old source in its own fresh scratch copy shows it differed from the project there too and old and new compiled code and interface equal, otherwise it refuses the update, and the old compile runs only when a neighbour differs; when the refusal is a difference, one more try replaces the taken block together with the other recorded units of the same source related to it or to a differing block by a decoded dependency, only if each member's project block has the same content fingerprint as its scratch copy, compiles once with every member required equal and non-members under the same already-stale rule, names the differing block on failure, and on success writes once, records evidence and match for all, ends their not-updated records and says `updated (with FB203)`; without a recorded member the single path and compile count are unchanged) — the old source is backed up, the full source added with `Step7::add_source` without compiling, an SCL source checked byte for byte against the staged bytes (an AWL source checked with `project sources --diff --ignore-missing-initials` for a code block (never for a DB or UDT and off by default in the plain CLI; the window's fresh status uses the same shared diff arguments and note), whose first differing line pairs go to the log without loosening the check; both sides normalize alike: blanks inside array bounds do not count, a quoted block symbol the program's symbol table names equals its absolute block name with an unknown symbol staying different, a DB member name resolves through the chosen program's DB interfaces (the positional names the decoder already uses) to its byte, bit and width and equals that address (`DB 220.OUT4` as `DB 220.DBX2.0`) while an unresolved name or another address or width stays different, block names are spelled with one blank before their number on both sides outside literals and quoted symbols, and only with that take option and when the block side has no initial value at all are source declaration initial values not a difference, counted as `initial values of N members are in the source only` in the CLI output, in the take's result line and in the fresh status detail when the source matches, while a block with any initial value is compared as before; `slices_match_block` uses the same normalization without the initial-value option) and the sync folder's `view/<plc>/Sources` updated; a failure restores the source from the backup and says why in the status (lift refusals such as a `DeclarationType` are shown in words), a DB also keeps the project's startup values by default (checkbox on for a DB in the project, off and disabled with the reason when no member can be kept, unavailable for only CPU; matching positional CPU `STATn` members by address and type with the same sure rule as `take-names`, only sure matches keep the project's value, the rest take the CPU's and are listed, an inserted middle member never shifts values; a DB whose structure is a UDT has no declarations, so its `BEGIN` assignments are merged by path and decoded type; the DB is compiled from a merged source in the project write's source path, checked after the write and rolled back from the backup on failure), then copies the block from the cached/scratch CPU upload into the project under `s7daemon-write`, takes a backup copy of the project before the write in `<parent>\.<project>-s7backup\<unique>-<BLOCK>` beside the sync folder (hidden on Windows; refused before any write, with the path and the error, when that folder cannot be made or written — no TEMP fallback; backups are never deleted automatically; path in the log and status), a row equal to the CPU/upload whose source is stale (`Source out of sync` filter) offers `Update source` on R: the reduced confirmation copies no block, backs up the project and runs the same source compile check and refusals; a refused source update names the next step (`take DB226, then R on FB201 updates the source`) only when the differing block is an instance DB of the taken FB or of an FB holding it, or `take FB203 with Update source: it updates both` when the differing block depends on the taken block, is in the same SCL source and the taken block still has its not-updated record, and it is not offered for an OB in SCL or a Siemens block (`SFB`/`SFC`). The take brings the sync folder and `.sclb` up to date through the export's `Edits::from_step7`/`record`: when a sync source or block view file changed on disk since the last sync, only the taken block's unit and the option line changes around it are replaced and every other byte stays (line endings and encoding included), the base becomes the old base with only the taken block's unit replaced (when that equals STEP 7's whole text its stamp follows STEP 7, otherwise the old stamp stays so the source is read again), an unsynced edit of the taken block's own unit (or a file that cannot be split safely, or an unsynced block view file) leaves the disk file untouched with its old base and stamp and a warning in yellow naming it, and the `.sclb` records the whole source's changes on a clean disk or the taken block's edit on a not-touched path, limiting edits to the taken block only on a partial replacement; checks `project stamps` and reports conflicts as warnings; progress is shown while busy, a successful block becomes equal after the reread, errors are text and the project is untouched; a DB written with positional names is marked `positional names` in the result and the row/details (kept in the sync folder's `.git/s7sync/positional.tsv` with the backup path, shown again on a later comparison; a second take while names are still missing keeps the backup that holds the names; an older mark naming a backup in TEMP keeps working while that folder exists; an older mark without a path or a deleted backup is said and never guessed), and the `M` promise is said in the confirmation only where `M` will be offered (not for a block only in the CPU, not for SCL blocks); a DB taken without "Keep startup" that the copy left with positional names is marked too; `M` or the `Name` button on a marked block lists the backup's older names with `sclbench take-names` on a linked `.sclb` (without one the existing refusal `names no sclb (sclb = PATH in s7sync.ini)`): the window shows the sure and unsure groups with their counts, old path, type and address, comment and reason, and the other blocks/files naming positional members before Enter; Space toggles a row, Up/Down moves, Enter writes the ticked names as the block's next edit with the list's text hash under `s7daemon-write` (a sync file holding several blocks gets only this block's piece replaced, the sync source rewritten when unchanged, a failed replace said plainly and finished by a repeated `M`; when the named edit is written the result line says plainly that the project source still holds positional names until the edit is written), and a list with no match does not offer `Write names`, Esc changes nothing (and starts no model; `sclbench name` reads the original and cannot name an edited block, so the summary says how many are `left` and to use `sclbench edit`), the mark is updated to the remaining `left` count with the backup path and removed at 0; a taken STL FB/FC/OB whose backup has a declaration text with names, comments or titles is marked too (with the lost names, comments and titles counted separately; this is the same `code-names` path, so an OB whose backup has no declaration text gets no mark), the list row and details count names, comments and titles the same way as the `M` card, `M`/`Name` lists the merged source's names, comments and titles with what is left out and why (`sclbench code-names`, nothing written before Enter; the card has Confirm/Cancel buttons and Enter writes, the hash is only in the log), and Enter writes the merged source through STEP 7 after the same refusals as a take: a project backup in the same `.<project>-s7backup` folder beside the sync folder, compile, byte-for-byte check of MC7 code, interface layout and initial values plus the names against the source, rollback from the backup in red on any compile error or difference, the sync folder/`.sclb` updated, `project stamps` before and after with the number of new conflicts in the result line, and a single-block recheck; Siemens system/standard, `KNOW_HOW_PROTECT` and non-STL blocks are refused with the reason in the window |
| U | Compare with upload | compares the project with a prepared upload project (`.s7p` folder) **offline only**: no CPU, no PLCSIM, no COM. The first `U` picks the upload project (the parent folder of the chosen `.s7p`, saved as `upload = PATH` in the sync folder's `s7sync.ini`); after that `U` compares at once without a confirmation, and `Shift+U` or `Change…` in the window picks another upload (a remembered folder that no longer exists opens the picker too). The project's program is the Manager selection, else the only program with blocks, else a chooser; the upload's program is its only program with blocks, else one matching the project program's name/CPU, else a chooser in the quick window listing the upload programs. A background thread runs `sclbench verify <project> <upload> --reconcile --json --folder <project folder> --new-folder <upload folder>` (no lock on STEP 7) and fills the shared comparison window: title `Compare with upload`, left `Offline project`, right `upload <name>` (just `upload` when that folder is itself called upload), header note `upload <name> · N UDTs only offline (not a difference)`, counters equal/differs/values/only upload/only offline; the backup is the project's (`project backup`); `Differences only`, `Show DB value differences`, `Ignore label names` and `Source out of sync` work as in Compare with CPU, `Ignore time stamps` is hidden. `Show difference` decodes both folders directly with `sclbench project diff-text` (`--names-from` the project folder, no scratch copy, no CPU); `R`/`Take from upload` and `M`/`Name` use the same write path as Compare with CPU: the upload tree is copied into a fresh marked scratch copy (`sclbench-scratch.txt`, never written and never passed to COM itself) and the project backup (in the same `.<project>-s7backup` folder beside the sync folder), copy or merged DB source compile, positional mark (a taken STL FB/FC/OB with a backup declaration text is marked for `M`), source update, sync folder/`.sclb`, stamp check and single-block recheck are unchanged, with warnings worded for the upload (a difference notification says `upload N lines`); a successful take rereads and makes the block equal. F5 repeats the upload comparison; `Change…` picks another `.s7p` and compares again. The action is greyed for a missing project folder, a busy run or no sync folder |

| 9 | Open in sclbench | `sclbench-gui.exe` (beside `s7daemon.exe`, or `sclbench_gui` in `s7daemon.ini`) on the project: its `.sclb` when the sync folder's `s7sync.ini` names one (`sclb = …`), else the project folder, and the block selected in the Manager (`--open PATH [BLOCK]`); a GUI already running takes it over. Greyed with the reason when the exe is missing |
| 0 | More | the second page: |
| 4 | Switch branch | a page of the sync folder's local branches (most recent first, the one on disk marked ●); 1–9 or a click checks one out on disk with git. Refused while files are uncommitted (`N uncommitted on disk: 5 Commit first`). After a switch the header and row 1 show what the disk now holds against STEP 7 as at the last sync: 1 writes it into STEP 7 |
| 7 | Open in git program | the sync folder in the configured git program (else in Explorer) |
| 8 | Settings | a page with the hotkey (and why it does not work, if so), the diff and git programs, git, the way to STEP 7, the menu's kind (`quick window` or the Win32 menu), and the `ignore_time`, `ignore_label_names` and `ignore_comments` values in use (`T`, `L`, `C`); Enter on a row (or its own key) opens `s7daemon.ini` in Notepad (made with every setting commented out when there is none), 8 reads it again without a restart: the hotkey is registered anew, the page stays and its line says what was read (`read again: hotkey Alt+Q, over SIMATIC Manager or TIA Portal`), the menu's kind changes at the next start |
| E | Project evidence | the plant's evidence kept in the `.sclb`: HMI panel backups and `.hmi` project databases (`A`, `*.psb;*.fwx;*.hmi`, several), IO lists (`I`, `*.xlsx;*.csv;*.sdf;*.asc`, `sclbench io import --json` one file at a time, a refusal showing the first errors and count), text documents (`D`, `sclbench docs … add --json` one file at a time), an offline project to propose names from (`O`, `sclbench names-from --json` on a `.sclb` or a `.s7p`'s folder; proposals only), the first line counts panels, IO lists and documents, kept panels (`name · device · date`, from `sclbench hmi list --json`), IO lists (`name · bytes · date`) and documents (`name · encoding · lines · bytes`, both from `sclbench status --json`) are listed, after any change `sclbench export` refreshes the export beside the `.sclb` (a failure is said, what was kept stays kept), panel adds say once that the whole panel file or `.hmi` project database is kept, its user administration included (which may hold passwords); `C Copy the line for an agent` puts the `.sclb` path, its export folder, `sclbench export`, `context … --only hmi`, `hmi propose --dry-run` and that names are proposed, not accepted, into the clipboard; without a `.sclb`, `A`, `I`, `D`, `O` and `C` are greyed `no .sclb linked` and `N Create .sclb for this project` runs `sclbench import --step7 PROJECT <parent>\<project>.sclb` after a confirmation (Enter/Esc) that names the file and says changed blocks are kept in it as edits too, never over an existing file (an existing `.sclb` of this project is offered to link after `sclbench status --json --paths` checks it; one of another project is refused), writes `sclb =` through the Settings code, and leaves neither a half-made `.sclb` nor a link on failure; without a sync folder `N` is greyed `2 creates it` |
| O | Open sync folder | the sync folder in Explorer |
| S | STEP 7 → Disk, only the selected | the blocks or sources selected in the Manager's list, or the symbol table when `Symbols` is selected in the program's list (shown when something is selected) |
| R | Record edits in sclbench | the edits queued for the linked `.sclb` recorded now, in order (shown while edits wait) |
| Q | Quit s7daemon | the tray icon goes too |

Keys: the key of a row runs it (the letters and digits of More, `4, 7, 8, E, O, S, R, Q`, from
the first page too); ↑↓ select, Enter runs the
selected row, → opens More, ← and Esc go back; Esc on the first page closes the window and gives
the focus back to the Manager (the window closes too when it loses the focus); Esc also
forgets a failed run's line. The hotkey pressed
again closes it; a key held with Ctrl, Alt or Win is never a row's. The mouse: the pointer moving
over a row selects it (keys and mouse share one selection), a click runs it as its key, a click on
a greyed row only shows its reason, `← back` in the footer goes back (the footer shows one key legend on every page: `↑↓ Enter: run   → open   Esc close/back`), the sync folder's line opens
the folder, a click outside closes the window. After a click the window stays for a double click's
time, taking nothing, so a second click does not reach the Manager under it. A line cut short
with `…` shows its whole text under the pointer. Tab shows the next project open in the
Manager (the first shown is the active one). One run at a time, in a background thread: a balloon
at its start, its progress in the icon's tip (once a second) and in the window's header; when it
ends, a window showing is filled again in place, and the result comes as a balloon; a click on it
opens the text report (`.git\s7sync\reports\<action>-<time>.txt`).

**Project evidence page.** `E` in `0 More` opens the page. Its first line says what is kept
(`2 HMI panels · 1 IO list · 3 documents`, or `nothing yet`) and the linked `.sclb` by name
(`plant.sclb`); kept panels follow as `name · device · date` from `sclbench hmi list --json`,
IO lists as `name · bytes · date` and documents as `name · encoding · lines · bytes` from
`sclbench status --json` (no `P Panels` row). `A Add HMI panel…` opens the system's file
dialog (several files, `*.psb;*.fwx;*.hmi`, owned by the window, not inside gpui's update; cancel
changes nothing); each file gets its own `sclbench hmi add --json` in the background, so one
bad file does not stop the others, and its result stays on the page: `name · device · tags
tag(s) · connections connection(s)` or `name: reason`, the refusal in a warning colour (a
name kept already: `kept already, not replaced`). `I Add IO list…` picks several lists
(`*.xlsx;*.csv;*.sdf;*.asc`) and runs `sclbench io import --json` on each; its line gives
the rows and counts (`proposed`, `already`, `name needed`, `conflicts`, `duplicates`,
`skipped`, `blank`, `truncated`, `blocks left out`), a refused list is a warning with
its first errors and their count, and the others still go in, and an import repeated reports what is already there. `D Add documents…` picks
several text files (`*.txt;*.md;*.csv;*.log;*.sdf;*.asc`) and runs `sclbench docs … add --json`
on each; a kept or already-kept document is a plain line (`name: kept (encoding, lines, bytes)`
or `name: already kept`), a refusal (a PDF, a word-processor file, a name kept with other
bytes) is a warning and does not stop the others. `O Add offline project…` picks one `.sclb`
or `.s7p` (the `.s7p`'s folder is passed to `sclbench names-from --json`); its line gives the
proposed, already, refused and unread counts, a refusal is a warning, and names are only
proposed, never accepted. At most 8 of each kind (panels, IO lists, documents, panel results,
other results) show, then `and N more`; when results are cut, warnings are shown before plain
lines, so a refusal is never hidden behind a success. After any change the export beside the
`.sclb` is made or refreshed with `sclbench export`; a failed export is said and what was kept
stays kept. The page says once, after a panel add, that the whole panel file or `.hmi` project database is kept in the
`.sclb`, its user administration included. `C Copy the line for an agent` copies one English
text: the `.sclb` path, the export folder, the commands to start with (the paths quoted, so
spaces work: `sclbench export "<sclb>" "<export>"`, `sclbench context "<sclb>" BLOCK --only
hmi`, `sclbench hmi propose "<sclb>" --dry-run`) and that names are proposed, not accepted.
Nothing on the page writes into STEP 7 or the CPU, and no name is accepted. An evidence
operation and its last result are kept per project folder across hiding and showing the
window and refreshes of other projects; starting a second one beside it is refused with its
reason. While `N` imports, the rows that touch STEP 7 or the sync folder wait, `N` does not
start while another run goes, and Enter on the confirmation checks the state again (a busy
state or a target that appeared meanwhile is refused).
Without a `.sclb`, `A`, `I`, `D`, `O` and `C` are
greyed `no .sclb linked` and `N Create .sclb for this project` checks the path, asks with the
file's path and that from then on blocks changed through s7daemon are kept in it as edits too
(Enter creates, Esc cancels), runs `sclbench import --step7 <project folder> <temp>` into a
fresh temporary name beside the target in the background only while no run goes and the
Manager shows no dialog, puts it in place only while the target is still absent (a file that
appeared meanwhile is reported, not deleted), and on success writes `sclb =` into `s7sync.ini`
through the existing Settings code; a failure leaves neither a half-made `.sclb` nor a link,
and removes only what it made, with SQLite's sidecars. An existing `.sclb` is never
overwritten: it is checked with `sclbench status --json --paths`, offered to link when it
holds this project, and refused (saying it exists and holds another project) otherwise.
Without a sync folder `N` is greyed `2 creates it`. The page has no row for running
`hmi propose` directly (the copied agent line names `hmi propose --dry-run`).

The sync folder's state is kept between shows: the window opens on it at once when nothing it
depends on changed (the branch, the last sync, the view's files by size and time). When something
did, the state kept is shown with `· checking` after it (`checking…` the first time, row 1 waiting)
while it is read again in the background, and the window is filled in place when it is read. The
states are read ahead when SIMATIC Manager comes to the front and after each run.

**The Win32 menu.** The same commands as a plain Windows menu (the active project's on top, the
other open projects in submenus, Quit at the end), with the same rows (the main page and
`0 More` with `4, 7, 8, E, O, S, R, Q`), including `U Compare with upload…`; a greyed row shows
its reason in the menu text after an em dash (`&U  Compare with upload… — wait: busy`), as the
quick window's row does, and `&0  More` keeps its mnemonic; rows that only run as pages of the
quick window (`4`, `E`, and `N` when chosen by id) are greyed there with their reason
(`Switch branch is a page of the quick window (menu = window)`, `Project evidence is a page ...`)
and the pipe's `choose --dry-run` refuses with the same text; the pipe's `menu`/`choose` builds
the same lines from the same builder. Command ids stay as they were (`BASE + project * 10 + slot` in
`ACTIONS`); `4 Switch branch`, `E Project evidence` and `N Create .sclb` live in a separate
high-bit range (`0x8000_0000 | project << 4 | slot`) so no id a script holds changes meaning.
It takes the window's place:
- with `menu = classic` in `s7daemon.ini`;
- when the window cannot start: gpui needs Direct3D 11 (WARP, the software renderer, is enough;
  a VM without a GPU has it), an interactive session and its window. A start that fails logs
  `renderer: <why>; falling back to the Win32 menu` in `%LOCALAPPDATA%\s7daemon\daemon.log`, and
  the tray runs with the menu. Setting the environment variable `S7DAEMON_FAIL_RENDERER` makes
  the start fail on purpose, to see that path where the renderer works.

The log has a line per show (time from the hotkey to the window and to its first frame, the model's
part of it, split into the Manager's windows, its selection and the sync folders with what each
folder's state was: current, stale or unread, and the time of its mark), each state read in the
background, the renderer gpui found, and each command with its last stage. While a run goes, each
change of the foreground window is logged (`front during the run: [class] 'title' exe pid N: whose;
hotkey on|off`), each registration and release of the hotkey with whose window took the front, and
at the run's end how many foreground events came for a window not in front.

A block, source or symbol table changed on both sides since the last sync is a conflict. 1 and 2
look at every object first and ask once, in the conflict window, before anything is written: the
run's conflicts in a list on the left (the kind, the name, what changed on each side since the
last sync, the side chosen), the selected one on the right (the lines changed on each side, the
disk file's time, STEP 7's change time from the project's tables, the last sync's time; both texts
side by side around their differences, STEP 7 left and disk right). Keys: ↑↓ Home End select; D,
S and K make the disk or STEP 7 win or skip the object and go on to the next open one; Shift with
the letter does it for every object (the buttons above the list); F opens both texts in the diff
program (`diff`, else their difference in Notepad); Enter (Apply) once every object has its side;
Esc, Cancel or the close box skip them all. The window is owned by the Manager's main window and
blocks nothing but the run: the Manager, the quick window and the tray go on. With the Win32 menu
(`menu = classic`, or a failed renderer) a message box asks per object (Yes: disk wins, No: STEP 7
wins, Cancel: skip), after opening both texts in the diff program when one is configured. A block
that two sources define asks once which source owns it; the answer is kept in `s7sync.ini`
(`owner OB35 = obs`) and asked no more.

### Command line

```
s7daemon-cli export  --project DIR [--blocks FC1,FB2] [--sources S1,S2] [--symbols] [--program NAME] [--parent NAME]
s7daemon-cli import  --project DIR [--resolve skip|disk|step7] [--force]
s7daemon-cli compare --project DIR
s7daemon-cli status  --project DIR          # disk against the last sync, plus project-table checks without COM
s7daemon-cli commit  --project DIR [-m MESSAGE]
s7daemon-cli record-edits --project DIR    # R: the edits queued for the linked .sclb
  common: [--sync DIR] [--text]
s7daemon-cli --detect                       # the projects, windows and selection it sees
s7daemon-cli write-build --sclb PLANT.sclb --build DIR --copy-to NEW_DIR|--into PROJECT [--name NAME]
             [--plc PLC] [--order order.txt|patch.txt] [--original ORIG_DIR] [--no-verify]
                                            # a build into a new copy, or into a project there (below)
s7daemon-cli keep-original --sclb PLANT.sclb --block FC100 [--reason TEXT] [--plc ID] [--dry-run]
             [--text]                       # put the .sclb's original into the written copy in one step
s7daemon-cli import-build --project COPY --build PLC [--original ORIG] [--other UPLOAD]
             [--other-program P] [--other-folder ID] [--program P] [--program-folder ID]
             [--order-file F] [--log FILE] [--batch-bytes N] [--source-per-block]
             [--remove-first] [--no-restamp] [--restamp]
s7daemon-cli online-list --project PATH --out FILE [--program NAME] [--parent NAME]
             [--no-compare] [--only BLOCKS]
s7daemon-cli online-upload --project PATH --blocks FC12,DB3 --into NEW_DIR
             [--program NAME] [--parent NAME]
s7daemon-cli open-editor --project DIR (--block NAME | --source NAME) [--program P]
s7daemon-cli name-block --project PATH --block BLOCK [--backup BACKUP] [--folder ID]
             [--sclbench PATH] [--all-sure] [--take PATH]... [--expect HASH]
             [--allow-callers] [--dry-run] [--json]
s7daemon-cli plcsim-smoke --project DIR --out LOG [--seconds N] [--program-path P] [--template DIR]
             [--iface N] [--keep] [--test-abort BLOCK]
s7daemon-cli plcsim-diag --project DIR --out FILE [--program-path P]
s7daemon-cli menu [--json] [--for manager|tray|front] [--choose KEY|id:N [--wait] [--dry-run]] [--script FILE]
```

The output is JSON: `{"action","ok","summary","project","sync",<facts>,"items":[{"program","block",
"outcome","note","errors"?}],"problems"}`; `errors` are compile errors (`line`, `column`, `message`,
`block`). `export` and `compare` report `read` (`s7p`, `com-meta` or `com`, `+generate` when the
read helper ran) and `fetched` (the objects the helper was asked for: 0 on an unchanged project).
While a command runs and stderr is a terminal, its progress is written over itself on stderr
(`export · generate 120/446 · 18 s`); stdout carries only the report. The symbol table a read takes from
`SYMLIST.DBF` is read again after a GenerateSource of blocks: STEP 7 adds a row while it generates
an instance DB's source (`CTU` for an SFB's), and a base without it made the next write's table a
conflict.
Exit code 0 when `ok` is true, 1 when not (an error, refusal, conflict, `not-written` or
`not-removed`), 2 on bad arguments. The symbol table is the item `block: "Symbols"`.

Outcomes: export `written`, `removed`, `renamed`, `agreed`, `kept`, `from-source`, `conflict-step7`,
`conflict-disk`, `conflict`, `error`; import `verified`, `normalized`, `not-written`, `refused`,
`skipped`, `conflict`, `error`, and for a symbol table `written` (its note starts with `verified`),
`agreed`, `not-removed`; compare `agreed`, `disk`, `step7`, `conflict`, `from-source`, `error`;
record-edits `recorded`, `refused` (taken off the queue), `queued` (still waiting).
`s7daemon-cli` finds `sclbench.exe` beside itself (the edits of a linked folder).

### Settings: `s7daemon.ini` beside the exe (optional)

The comments after `#` below are this page's: in the file a comment takes a line of its own (a
`#` after a value is read as part of the value). Unknown keys and values go to the log. 8 Settings
in the quick window opens the file (made with these defaults commented out when there is none)
and reads it again: no restart, except for `menu`.

```ini
hotkey = Alt+Q          # Ctrl/Alt/Shift/Win + a letter, digit, F1–F24, Space, Insert, Home, End, Pause
git =                   # empty: git from PATH
texts = simatic         # simatic (default) | files for eligible DB and UDT exports
helper = rust           # rust (default: s7com32.exe, one a run) | c (s7read32/s7write32, one process a call)
menu = window           # window (the quick window) | classic (the Win32 menu)
ignore_time = true      # "Ignore time stamps" in Compare with CPU: true (default) counts time-only blocks equal; false shows them as differs (time only)
ignore_label_names = true # "Ignore label names" in Compare with CPU: true (default) renders labels of both sides neutrally when one side has generated labels; false keeps stored names
ignore_comments = true  # "Ignore comments" in Compare with CPU and with an upload: true (default) shows only differences of the code; false shows the lost comments too, paler
sclbench_gui =          # empty: sclbench-gui.exe beside s7daemon.exe (9 Open in sclbench)
sclbench =              # empty: sclbench.exe beside s7daemon.exe (the write of a build, edits)
diff = "C:\Program Files\WinMerge\WinMergeU.exe" /u {left} {right}
git_program = "C:\Program Files\TortoiseGit\bin\TortoiseGitProc.exe" /command:log /path:{dir}
```

#### Exporting DB and UDT texts from project files

By default STEP 7 generates every changed block text. Set `texts = files` in the
tray settings or run `s7daemon-cli export --project PATH --texts files` for one
export. This also works with a selection. The tray uses the configured
`sclbench` path. The CLI looks beside its own executable.

With file reads enabled, one `sclbench project stl --generate-source LIST --out DIR`
call reads the requested DBs and UDTs across the project's programs. Each list
line gives the Blocks folder ID and block name, for example `00000001 DB5`.
The report counts fresh block texts from each origin and gives fallback reasons
in `texts_fallback`. Unchanged blocks reuse their base. Sources still own the
blocks they define.

Code blocks, protected or uncertain data, incomplete output and blocks whose
stamp changes during the read go to STEP 7. If the renderer is missing or fails,
the export warns once and uses STEP 7. Compare and readback after a write
continue to use STEP 7. Check a copy against a normal export before using this
option on a new project family.

### The channel to sclbench-gui

The tray serves the named pipe `\\.\pipe\s7daemon-<session id>` (remote clients rejected, only
the user who started it let in) on a thread of its own: one JSON object per line, a request
`{"id":N,"op":…}` and its answer `{"id":N,"ok":true|false,…}`. sclbench-gui asks `hello` (who
it is, its version, protocol and process), `projects` (the projects open in the Manager: name,
folder, online, active, program and selection, sync folder, the `.sclb` its `s7sync.ini` names,
how many objects changed on disk, and whether nothing runs and no dialog is open), `show` (the
quick window over the Manager, as the hotkey shows it) and `subscribe` (a `state` with the
projects whenever a run starts or ends, the Manager's projects change, or they become quiet or
stop being so: an editor or a dialog opened or closed; looked at every 2 s while someone listens).
sclbench-gui compares a project open in the Manager with its project file only at such a quiet
moment. A program of another protocol gets `hello`, `projects` and `show` only. The
log says `channel: serving …` at the start. The library is `crates/link` (`sclbench-link`).

**The menu over the channel.** `menu` (read-only, any protocol) answers the rows a show would
build for `for`: `manager` (the hotkey's project menu), `tray` (the icon's menu) or `front` (the
Manager's while it is in front, the tray's otherwise). Each row carries its command id
(`Command::id`), accelerator key, text, enabled and the reason it is greyed, and project;
notes, separators and submenus included. The same `Item` tree and `desktop/menu.rs` builder
feed the Win32 menu (`win32` rows to `AppendMenuW`) and `menu` (`wire` lines), not a copy.
`choose` `{command|key, dry_run}` runs the same `WM_CHOOSE` → `run_command` path as a click;
its answer names the run, followed by the usual `progress`/`step`/`done` events. `dry_run`
answers what would start (command, project, checks) and does nothing. `choose` needs the same
protocol as `write_build`; a foreign protocol is refused (`OtherProto`), and a running write
(`s7daemon-write`) or an open dialog refuses as a click does. The tray thread handles both
through `WM_LINK`, never gpui's update; the log says `menu choose <id> via pipe`.
`s7daemon-cli menu --json` prints the lines; `--choose` sends one choice (key of `--for`
first, `id:N` for an explicit id, bare number without a key match as id; `--wait` waits for
its `done`, `--dry-run` previews); `--script FILE` runs `expect KEY enabled|disabled|absent` and
`choose KEY done ok|failed` lines, exiting 1 on any mismatch.

`keep_original` (`{"op":"keep_original","sclb":…,"block":…,"reason":…,"plc":…,"dry_run":…}`) is
served like `write_build`: the same protocol is required, a second run is refused while one is
active (`wait: s7daemon runs …`), and the thread holds `Local\s7daemon-write` and sends
`progress`, `step` and `done` events for the run (phase `keep-original`), writes the text report
and posts `WM_DONE`. It is the channel operation behind the one-step keep and GUI step 6:
sclbench-gui asks for a dry run first to show the confirmation in its panel, then sends the
keep with the reason; it shows the progress and ended steps, refuses a second start or another
write from that window while it runs, reads the lists again on success, and shows a failure
whole in red with the backup folder and a copy button.

**One writer at a time.** Every run of the tray that drives STEP 7 and `s7daemon-cli
export|import|compare` (and `sclbench vm import` run on this PC) hold the session's mutex `Local\s7daemon-write` (its holder named in
`%LOCALAPPDATA%\s7daemon\writing.txt`): a second one is refused with `wait: s7daemon is writing
plant` (a balloon in the tray; exit 1 and that error in the CLI's JSON).

### The write of a build from sclbench

sclbench-gui's step 6 "Write into STEP 7" (and `s7daemon-cli write-build`) asks the tray
`write_build`: a `sclbench build` folder written into a NEW copy of the original, the original
left as it is. The tray answers at once with the run (`accepted`) or a refusal, and the run goes
on its own thread holding `Local\s7daemon-write`. Its steps, each sent as a `step` event and
written to `%LOCALAPPDATA%\s7daemon\write\write-<time>\report.txt`:

1. checks, before anything is written: the build's `order.txt` (no merged build: those lines
   need the upload as a second project), the copy's folder absent or empty and not inside a
   STEP 7 project, its sync folder empty, no SCL or LAD/STL/FBD editor or PLCSIM of this session
   running (for a patch only PLCSIM: it writes through the helper, which closes the window of
   the source it compiles and stops no editor), no STEP 7 licence dialog, and Users able to
   write STEP 7's `NotiFile.dat` and `RegFile.dat` (else the `icacls` line to run: without it
   each change waits 2.6 s);
2. `copy`: `sclbench project restore PLANT.sclb COPY --json` writes the kept original project
   byte for byte into the copy's folder; when the copy's `Global\Language` starts with a
   language STEP 7 has not installed, an installed language is moved or put first in the copy
   (`step7::language::fix_copy`, its line in `PLC\import.log`; the original is never changed);
3. `list`: the copy added to the Manager's projects under its name;
4. `import`: `ops::import_build` over one `s7com32.exe` session for the whole import into the
   copy, with the original open in the Manager (else the folder the project file was imported
   from when it is a project on this PC, else the `.sclb`'s own original laid out again by
   `project restore` into `%LOCALAPPDATA%\s7daemon\write\originals\<stem>-<hash>`, one folder
   per `.sclb`, emptied and written anew each time, phase `original`; the report says so under
   its problems; without any of them a failed block is not put back), so a block whose source
   fails gets its original back; its phases (symbols, generate, compile N of M and the block,
   put-back, drop) on the run's meter, `PLC\import.log` and `import.json` after it;
5. `ledger`: `sclbench runs PLANT.sclb add --from PLC\import.json`;
6. `verify`: `sclbench verify PLANT.sclb COPY --json --record PLANT.sclb` (code and data of each
   block against the original);
7. `sync`: the copy's `<copy>-s7sync` made and filled by an export, `s7sync.ini` naming the
   `.sclb`, and committed `written from PLANT.sclb, build N`.

The end is a `done` event with the whole report (`end`: `written`, `failed`, `refused`,
`cancelled`; the failed blocks with the compiler's first message, whether their originals were
put back, the verify counts). `ok` is true when the import wrote every block (0 failed) and
verify ran: a copy's blocks that differ from the original are its result, shown as a warning
(`warned`, the text's first line `write_build ok, verify: blocks differ …`), as `sclbench chain
run` goes on after `differs`; a block missing from the copy, and for a patch a verify whose
`--expect-changed` does not pass, make it false. `s7daemon-cli write-build` exits 0 when `ok`,
else 1 (2 on bad arguments). Cancel is taken between steps; during the import it is remembered
and the import runs to its end: the button is disabled with `The import cannot be stopped
halfway. The remaining steps will be skipped.`, the ledger is recorded, then the run stops
before verify with `end: cancelled` and `written into <copy>, not compared: cancelled by the
user` (the step is not a green done). The import stops the SCL, KAF and STL editors of the
session, which is why a write is refused while the user has one open; it never sets STEP 7's
unattended mode: a dialog STEP 7 opens waits for the user, and one nobody answers ends that
call after the helper's limit of silence (the block it was on fails, the import goes on with a
new helper). Each run keeps its files in `%LOCALAPPDATA%\s7daemon\write\write-<time>\`
(`report.txt`, the helper's output); the newest 10 runs' folders are kept, a write prunes the
older `write-*` folders when it starts (its own even when it sorts oldest, everything else in
`write\` untouched); the daemon's own log is `%LOCALAPPDATA%\s7daemon\daemon.log`.
The steps sent as `step` events are, by mode (`crates/link/src/words.rs`, which also holds the
words the GUI card and the tray's tip show): a new copy `checks, copy, list, import, verify,
sync`; the user's copy `checks, same, before, import, verify, sync`; a patch `checks, before,
sources, import, verify`. A tray that ends during a write leaves its marker (`%LOCALAPPDATA%\s7daemon\write\running.txt`):
the next start says so in a balloon and renames it `stopped.txt`. The import runs in the
daemon and ends with it, so the copy may be whole or half written; what did not run is the
ledger, verify and the sync folder.

STEP 7 generates no source for some blocks of an upload (`GenerateSource` fails with E_FAIL on
OB10, OB80 …): the sync folder is still made, its base and first commit hold the rest, and the
`sync` step says `sync folder made; STEP 7 gave no text for 7 blocks: OB10 OB80 …` (`2 STEP 7 ->
Disk` ends its summary with the same line).

**Into a project there** (`target: path`, `--into`; the GUI's rules 1 and 2):

- `order.txt` into the user's own copy of the original: refused unless `sclbench verify PLANT.sclb
  PROJECT` finds it equal, and for a project this `.sclb` wrote before (its sync folder names the
  `.sclb`); no restore and no `list`; the project copied first (below), then the import, verify,
  ledger and sync as above. Its `Global\Language` is left as it is (it was not a copy this run
  made).
- `patch.txt` (`sclbench build PLANT.sclb DIR --patch BASE`, BASE the build `s7sync.ini` names
  as written last) into the copy this `.sclb` wrote before, its sync folder with one program.
  Refused before any write: a patch that compiles nothing (no source and no `restore` line;
  the text starts with `patch.txt compiles nothing`, and the GUI shows it as "nothing to
  write", not a failure). The steps:
  `before`: the project folder copied into `<sync>\.git\s7sync\before\<time>` (shared reads;
  the blocks' stamps read before and after, a change tries again, three changes refuse the
  write; the newest three copies kept); `sources`: the build's sources and `Symbols.sdf` laid out
  in the sync folder on branch `sclbench` (made from the current branch, or the current branch
  merged into it; uncommitted changes refuse) and committed `build <run>`, `build =` set to this
  build; `import`: s7daemon's own import (the symbol table first, then the sources in the
  order of `patch.txt`; `copy` lines left alone, `library` lines copied from the Standard
  Library when the project lacks the block, `restore` lines copied from the original, a failed
  block with `original` put back from it; conflicts ask in the conflict window as `1 Disk ->
  STEP 7` does). A `generate` line (a copied block without its declaration, an upload's, that a
  source names) is done as `ops::import_build` does it: STEP 7's `GenerateSource` of every such
  block in the project after the symbol table and before any compile, into
  `<sync>\.git\s7sync\generated\<run>` (scratch, not the view); a know-how protected block, one
  whose declarations hold initial values or an IEC block called by the library's names gets the
  build's `decl\BLOCK.txt` in place of its declarations, a block STEP 7 gives no text for those
  declarations with an empty body (no `decl\BLOCK.txt`: that line is not compiled, its note says
  why); each compiles (the helper's block write, phase `generated N/M`) in the place of its line, the sources between
  them imported part by part, a source that writes no block once more as its declarations; at the
  end its original goes back from the original project. A source (or the symbol table) STEP 7 did
  not take is rolled back in the sync folder: the view's file back to the base (STEP 7 keeps its
  previous source), committed `rollback FB201: <the compiler's first error>` on `sclbench`, the
  build's text kept in `<sync>\.git\s7sync\failed\<run>\FILE`, the block's owner as before, a new
  source removed from STEP 7 too (STEP 7 keeps a source that fails to compile; helper verb `REMOVE`); the
  item's note and the report's problems say so. A symbol table STEP 7 took with rows the build
  lacks (`not-removed`: COM deletes no symbol) is written, with a warning: the view takes STEP 7's
  table, committed `symbols as STEP 7 holds them: …`, nothing kept in `failed`. `ledger`: `import.json` and `runs add`; `verify`: `sclbench verify BEFORE
  PROJECT`, then the blocks that changed and were written passed as `--expect-changed` (the
  run recorded). The helper's operation for those copies is `Op::CopyBlocks` in `s7com32.exe`
  (`COPY` in the fallback `s7write32.exe`): the project to copy from, empty for the Standard Library.

### Keeping the original in the written copy

`s7daemon-cli keep-original --sclb PLANT.sclb --block FC100 [--reason TEXT] [--plc ID]
[--dry-run]` and the link operation `keep_original` put the `.sclb`'s kept original of an FC or
FB into the copy this `.sclb` wrote last, in one step: the block, its source in STEP 7's
Sources folder and the sync folder, the verification run and the keep record. The original is
always the one stored in the `.sclb`, never a project folder on disk. `--plc` picks the program
when the block is in more than one; without it a single program owning the block is used.
`--dry-run` stops after the checks and prints the plan as JSON (`dry_run`, `folder`, `block`,
`sources` — a list with each source, kind, removed units and units left — `callers`, `backup`,
`summary`; `--text` prints one line), writing nothing.

Before anything is written it refuses for the same reasons as `write_build` (an SCL or
LAD/STL/FBD editor or PLCSIM of this session, a STEP 7 dialog, NotiFile rights, another
writer), a blocking marker left by an earlier keep (below), a copy with unsynced changes or
uncommitted changes in its sync folder (`commit the sync folder first` when only the commit is
missing), a block that `sclbench keep-original` refuses (not FC/FB, not lifted, Siemens system
block, edit in force, interface not provably the original's), and any defining unit that
cannot be cut out safely. Normal status notes (`source newer than its blocks`, a block defined
by two sources) are not refused: a block defined by several units or several sources has every
defining unit cut out.

Its steps, each a `step` event and a line in the report:

1. `check`: the refusals above, the source plan (which source and unit define the block, which
   blocks call it in the project, the backup path) and the `--dry-run` exit;
2. `backup`: the whole written copy copied into `.<project>-s7backup\<unique>` beside its sync
   folder (never deleted automatically), every source's bytes in `source-backup\`, and the sync
   files that may change in `s7sync-backup\`; then the blocking marker is written before the
   first change (below) and the `backup` step event's outcome names that backup folder;
3. `source`: every unit defining the block cut out of its source in STEP 7 by adding the
   shortened source without compiling (raw bytes staged for `add_source`, so cp1252 bytes,
   line endings, comments and the other units stay as they were; a unit cut is refused if the
   remaining units' options would change or the source cannot be split safely), and a source
   left with no units removed; the same change written to the sync source file and its base
   ref with the cut's stamp; its callers are listed in the plan and report, not compiled;
4. `copy`: the `.sclb`'s original is laid out in a fresh marked scratch copy from `project
   restore` (removed at the end, on success or failure), the block is copied from it into the
   written copy through the online-restore write path, and the scratch copy is removed;
5. `check`: a reread confirms the block equals the original content, no other block changed,
   no unit in Sources still defines the block, and no new stamp conflict appeared against the
   backup (failing to read the time stamps is an error, not an empty set);
6. `record`: STEP 7's generated text of the block is written to its sync view file (a block
   that lived only in a source gets its `Blocks/<stem>.awl`), the sync `base` is updated,
   `sclbench verify PLANT.sclb COPY --json --record PLANT.sclb` adds a run so `accept-diff`
   and step 6 see the copy as it is now, the sync folder committed, and the keep recorded last
   by `sclbench keep-original` (so a failure before it leaves the kept decision unchanged).

The blocking marker `<sync>\.git\s7sync\keep-rollback-failed` is written with the backup
folder before the first change and removed after success or a verified return. A run killed in
between therefore leaves the marker, and every later `keep-original`, `write-build`/take,
`export`/`import` and import-build into that copy refuses and tells the user which backup
folder holds the good state and which marker file to delete once the copy is dealt with
(`delete <sync>\.git\s7sync\keep-rollback-failed`).

Any failure after the backup puts everything back: the block from the backup, every cut source
into STEP 7 from `source-backup`, the sync files and base ref, and checks the copy against the
backup; the error says what failed and whether the return succeeded (red in the tray's done
event). If putting everything back fails, the marker stays (updated with the failure) and the
error names the backup folder and the file to delete. `s7daemon-cli keep-original` exits 0 on
success or a clean dry-run, 1 on a failed or refused run, 2 on bad arguments.

### Edits kept in the `.sclb`

A sync folder whose `s7sync.ini` names a `.sclb` (`sclb = …`, `build = …`: the write of a build
writes them) is linked to it: a block its runs change in STEP 7 becomes an edit of that `.sclb`
(`sclbench edit`), so the block has one history and the next `sclbench build` writes the text
STEP 7 holds.

- **1 Disk → STEP 7.** Before an item is written, for each block it is the source of:
  `sclbench edit PLANT.sclb BLOCK --from PART --check --json`. A refusal (the text is no source
  of that block, or it changes the interface copied callers were compiled against) makes the item
  `refused`, its note giving sclbench's reason, and nothing of it is written. A block the `.sclb`
  copies or does not know is written as before, with a note. After `verified` or `normalized`:
  `sclbench edit PLANT.sclb BLOCK --from PART --build BUILD --note "s7daemon 1: <base>"`
  (`--build` only when that folder's `.sclbench/build.toml` names this `.sclb`; `<base>` the
  commit of `refs/s7sync/base` the run made). The item's note says `kept as edit #N of FB110`.
- **2 STEP 7 → Disk.** An item the last sync had and STEP 7 changed is kept the same way, its
  note `changed in STEP 7 (s7daemon 2: <base>)`. A block new in STEP 7 is not (no edit of a
  block the `.sclb` knows), nor the first export of a new copy (no last sync yet), nor a conflict
  that 1 resolved for STEP 7 (the text did not change in the run).
- **Which blocks a file is.** A file of `Blocks/` is its block. A source is split into its blocks
  as sclbench reads one: each block's part runs from the end of the block before it (its option
  line and comments with it) to its own end, and names its block by number (`FB 110`) or by
  symbol, looked up in the program's `Symbols/Symbols.sdf` on disk. A source of one block is
  asked about whole. Only the blocks whose part is not as at the last sync are edits (a build's
  source holds a whole batch of blocks: one changed is one edit). Only FCs, FBs, DBs and UDTs:
  OBs, the symbol table and a symbol the table lacks are not edits. The parts are written to `.git/s7sync/sclb/BLOCK.scl` for `--from`.
- **The queue.** Without `sclbench.exe` (beside `s7daemon.exe`, or `sclbench =` in
  `s7daemon.ini`), without the `.sclb` at its path, or when sclbench cannot open it (locked, no
  access), the write goes on unchecked and the edit waits in `.git/s7sync/sclb-pending.tsv`
  (`at, sclb, item, block, file, note`; the text in `.git/s7sync/sclb-pending/`). The header's
  tail turns amber and More gets `R Record edits in sclbench`, which replays the queue in order:
  an edit recorded or refused leaves it (a refusal is reported once, `refused`, not tried again);
  one still unreachable stays, and so do those after it for the same `.sclb`. While edits wait, a
  new one is queued behind them, so a block's edits keep their order.
- **The header.** `edits N` counts the edits this folder recorded (`.git/s7sync/sclb-kept.tsv`),
  `built HH:MM` is the time of the build folder's record. sclbench-gui open on the `.sclb` reads its
  numbers and ledger again at the daemon's next answer (each run's start and end) when the file
  (or its `-wal`) was written since: a look at a file's time, where a watch of its own would be
  another thread and the channel another event; it sees a `sclbench edit` typed by hand too.

## The sync folder `<project>-s7sync`

Beside the project folder (`D:\S7\plant` → `D:\S7\plant-s7sync`), made a git repository on first
use (`.gitignore`, `.gitattributes` with CRLF for `.awl`/`.scl`/`.sdf`, `s7sync.ini`, a first
commit; an older folder's `.gitattributes` gets the `.sdf` line). A folder written for another
project is left alone.

```
plant-s7sync/
  s7sync.ini                        project = …; program.<folder> = <program> | <parent>; owner <block> = <source>
  view/<plc>/Blocks/fc6_Prog.awl    one block that no source defines, one file (names as in sclbench)
  view/<plc>/Sources/main.scl       one source of the program's Sources folder, one file (.scl / .awl)
  view/<plc>/Symbols/Symbols.sdf    the program's symbol table (path and format as sclbench's folder view)
  .git/s7sync/                      the daemon's scratch: import/, compare/, reports/, conflict/,
                                    keep-original/ (scratch copies of keep-original), sclb/ and
                                    the queue sclb-pending.tsv of a linked folder;
                                    positional.tsv (positional-name marks), source-matches.tsv
                                    (units unchanged by a source update, keyed by program
                                    and bound to the block content, kept across restarts),
                                    source-not-updated.tsv (blocks taken without their source)
                                    and keep-rollback-failed (when a keep could not put back)
```

- A block a source defines lives only in that source's file (`from-source` on export); a block
  defined by two sources, or both in `Blocks/` and a source, is listed in `problems`.
- Texts are normalized (LF, no trailing blanks, one final newline) and written with CRLF; STEP 7
  gets them in cp1252, a character outside it is refused.
- `s7sync.ini` may also hold `upload = PATH`, the prepared upload project folder last used by
  row `U` of the quick window (`S7DAEMON` writes it when the upload is picked or changed; the
  other settings stay as they were).
- The last sync is `refs/s7sync/base`: `view/` and `stamps.tsv` (each object's stamp from the
  project tables). Each object's state comes from three versions (disk, STEP 7, base): `same`,
  `agreed`, `disk`, `step7`, `conflict`. A source saved in STEP 7 but not compiled (its save time
  newer than its blocks) is reported as `not compiled` and compiled by the next `import`.
- Not synced: deleting a file does not delete the object in STEP 7; HW Config.

### The symbol table: `Symbols/Symbols.sdf`

- **STEP 7 → disk.** The rows of the program's `SYMLIST.DBF`, read from the project files (no
  COM; when they do not read, `SymbolTable.Export` through the read helper), written as STEP 7's
  own export writes them: four quoted fields padded to 24, 12, 10 and 80 characters, a quote
  inside a field as it is (STEP 7 reads a field by the `","` around it and doubles nothing), CRLF, the bytes as the table holds them (cp1252 here; on a PC with another ANSI code page
  its bytes pass through unchanged). Not in STEP 7's order: the rows are sorted by address (area,
  byte or number, bit), then name, since STEP 7's record order changes on every import and would
  make a diff of the whole file. A table without rows has no file. A table that cannot be read is
  an `error`, and the file on disk stays.
- **Compare** counts the file as one changed item (`changed: disk 1`), and the diff program shows
  it like a source.
- **Disk → STEP 7.** The rows the table lacks or holds otherwise go in through
  `SymbolTable.Import` (write helper only): a row renamed at its address with mode 2 (the row at
  that address takes the file's name), every other changed or new row with mode 1 (the row of that
  name takes the file's address, type and comment). Mode 0 adds every row again, a second symbol
  per name and address; no mode deletes. STEP 7 opens its import log in Notepad: the helper keeps
  the log's counts line for the report and closes that Notepad. Then the table is read again and
  compared with the file row by row: `verified`, or `not-written` with the rows apart. The file is
  rewritten in STEP 7's form (its spelling of the addresses) when it was written otherwise.
- **Rows deleted from the file stay in STEP 7**: COM has no call that deletes one symbol (the
  table's `Remove` deletes the whole table and is never called). The result is `not-removed`, with
  the rows named; delete them in the Symbol Editor, then 2. Deleting the file empties nothing
  (`skipped`).
- **Refused** while the Manager or an editor shows a dialog or the Symbol Editor (`S7symapx`) is
  open, and for a file with a line that is no SDF row or a character outside cp1252.
- **A renamed symbol** does not rewrite the sources: the report's `problems` names the sources on
  disk that still use the old name.
- Changed on both sides: the same conflict question as a block.

## Safety rules

- **Nothing is written while STEP 7 holds the object.** Before each block or source the windows
  are scanned again, and the write is `refused` (with the reason) when the Manager shows a modal
  dialog, a STEP 7 editor shows a dialog, the block is open in an editor, or the source, or any
  block it defines, is open in an editor. The other objects go on.
- **A write is checked by the compiler and by reading it back.** A source is replaced and
  compiled; the blocks it defines must carry new stamps and the source exported again must equal
  the file. Otherwise the result is `not-written` with the compiler's errors (read from the
  editor's error pane), the previous text is put back into STEP 7 and compiled again, and the file
  on disk is kept as it is (`compare` shows `disk`). A compile that reports success without
  writing a block is also `not-written`.
- **A block STEP 7 does not compile back from its own text is refused** before anything is
  written, with the reason; the run goes on with the rest:
  - a library block, `STANDARD` in its header (the IEC functions of the Standard Library copied
    into a program carry it, with `KNOW_HOW_PROTECT`): its source does not compile ("Keyword
    STANDARD not permitted"), so the write could only fail;
  - a know-how protected block, `KNOW_HOW_PROTECT` in its header: STEP 7 generates its header and
    interface without code, and that text compiles, so a write would replace the block with one
    without its code (seen on a test copy: a block of 60 bytes became 38, reported as written).

  System blocks (SFC, SFB) are not in the sync folder at all.
- **A failed compile leaves no trace.** A block is written through a temporary source
  `s7sync_<block>`: after the compile, failed or not, the window the editor opened on it is closed
  (that window, found by its title; the editor itself only when this compile started it and
  nothing else is open in it, never the user's own windows) and the temporary source removed (by
  its exact name). The block in STEP 7 stays as it was.
- **Each write reads only its own compiler output:** the output file is removed before the write
  (a write is refused when it cannot be), the helper reads the error pane only of the editor
  window holding the source being written, and only the lines under the pane's
  `Compile: …\<source>` (`Translate:` in SCL) line naming that source count. The pane belongs to
  the editor's main window and keeps the last compile shown in it.
- **A shared block is not overwritten silently:** a source defining a block that another source
  owns is `refused` unless `--force` or the owner recorded in `s7sync.ini`.
- **Never `Projects.Remove`** (it deletes the project from the disk) and never
  `UnattendedServerMode` (the C helpers and `s7com32.exe` say so at the top; unit tests fail on
  either in the C helper sources and in `s7com32.exe`'s code). A project missing from the
  user's STEP 7 list is only added (`Projects.Add`).
- The helpers close the editor window that `Compile()` leaves open, so a rollback, the removal of
  a block's temporary source and the next import are not blocked by it.

## Known limits

- The unit of a source edit is the whole file: a large source compiles whole, and an old compile
  error in one of its blocks keeps an edit of another block of it from being written.
- STEP 7 tracks dependencies between sources, the daemon does not: recompiling a source with a UDT
  can make a source using it uncompilable until the source between them is compiled again.
- A block refused as a library or know-how protected block stays `changed: disk` until its file
  is put back (`git checkout`) or the block is exported again (2): only STEP 7's own tools change
  such a block.
- A compile that fails without opening an editor window (none titled `<source> -- …`) has no
  error text: the log says the error pane was not read (with the reason) and the import goes on.
- The error pane's text is read from owner-drawn list boxes through an undocumented layout (item
  data `+4` → an ANSI string), confirmed on STEP 7 V5.x; elsewhere unreadable data is dropped,
  and an import keeps at most 20 compiler messages per failed source (the rest is counted).

## TIA Portal

`s7daemon-cli tia` reads a project open in TIA Portal through Openness; it changes nothing there. It needs
`s7tia.exe` and `s7tia.exe.config` beside it (`tools/s7tia`), TIA Portal with Openness installed and the
Windows user in the group `Siemens TIA Openness`. Tried with V18 and an S7-300 program.

```sh
s7daemon-cli tia list                                    # running TIA Portals and their projects; asks no permission
s7daemon-cli tia blocks [--pid N] [--program ID]         # blocks of the open project
s7daemon-cli tia export --into NEW_DIR [NAME...]         # texts: .scl, .awl, .db, .udt; LAD and FBD as .xml
s7daemon-cli tia sync [--pid N] [--program ID]           # all texts into <project>-s7sync, committed there with git
```

`blocks`, `export` and `sync` make TIA Portal ask whether `s7tia.exe` may connect: `Yes` allows this one run. A refusal ends
the command with exit 1. Know-how protected blocks are listed and not exported.

`sync` writes `view/<plc>/Blocks` of the sync folder beside the project folder and commits only what it wrote. A file
edited on disk since the last commit is kept and named (exit 1); a protected block or one that failed keeps its old file.

With TIA Portal in front, the same hotkey opens the quick window for that TIA window (`1 Export to disk`, `9 Open sync folder`).
Project state is read in the background via `TiaClient::processes()` (no permission prompt) and cached per PID. Choosing `1`
hides the window and returns focus to TIA Portal so its Openness permission dialog stays unobstructed.
