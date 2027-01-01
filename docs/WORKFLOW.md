# Workflow: from an upload to a verified rebuild

For an engineer with STEP 7 V5.x and a Windows VM. Goal: take the blocks uploaded from a
PLC, recover readable SCL, name the variables, rebuild the project in STEP 7, prove it
equals the original and hand colleagues a report. Times are from a project of about 220
blocks. `PLANT.sclb` is the sclbench project file, `ORIG` the STEP 7 project folder (the
one holding the `.s7p`), `C:\work` the guest's working root, `vm1` the libvirt domain.

Every command has `--help`; the run ledger (step 13) records what was done. The GUI
Guide walks the same road in six steps (Project; Evidence; Reconstruction; Names and
comments; Review names; Save): steps 2, 5, 6, 7, 8 and 9 below are those (its Evidence
takes the offline project of step 4 too, and provides `Compare panels…` for comparing two
`.fwx`/`.psb`/`.hmi` files), and the VM steps 10 to 12 are the advanced option the Guide
leaves out.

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

Lists the originals (kind and size; an IO list shows its file name, `--paths` adds where they came from), per program the
variables by class, each counted once and as the export's `INDEX.md` counts them:
`positional` (left to name), `proposed`, `accepted`, `inherited` (a STRUCT member passed whole
to a formal, named there), `own` (the project's own declarations, RET_VAL); then the rows of
the name layer and the commands to run next. Look here first after every step. If the project
holds several S7 programs, run `sclbench project folders PLANT.sclb` to get the block folder
id each command takes with `--folder`.

## 4. Offline project (optional)

If the plant also has the offline project (the program as written, with names and
comments), keep it as a second `.sclb` and compare:

```sh
sclbench import --step7 OFFLINE_DIR OFFLINE.sclb
sclbench verify OFFLINE.sclb PLANT.sclb --reconcile      # --json for tools
```

Per block: code equal, "interface equal, code differs" (one class: only the code
differs), "code differs" (the interface too), DB equal, DB actual
values (structure equal, live values differ: not a failure), DB layout differs, only
offline, only upload, UDTs only offline (counted). Exit 1 only for the two "code
differs" classes, DB layout differs, only upload and an upload folder with no blocks.
Names of an equal block can then be taken from the offline one: `project stl` and
`project lift` take repeatable `--names-from OFFLINE.sclb` (or a block folder id of the same
project), which names the blocks of an upload that keep no declaration text from the
offline block of the same kind and number whose interface matches (Exact > Moved >
InterfaceOnly, earlier donor on a tie, an instance DB follows its FB's donor, duplicate
or unreadable donors refused); `project verify` takes it too. `names-from` turns that match into proposals and also proposes the offline
symbol table's differing names under `SYMBOLS`; names already accepted or waiting are left
alone, and `--layout` matches DB members by offsets and types instead of the interface.
Several offline projects may follow the `.sclb` (`names-from PLANT.sclb OFFLINE [OFFLINE...]`):
each is matched on its own, one donor gives a block all its names (Exact > Moved >
InterfaceOnly, earlier donor on a tie; an instance DB follows its FB's donor when that donor
named it), symbols are chosen per address with a block symbol following its block's donor,
and an equal-class different name is shown as `also` and JSON `alternatives`; the same donor
twice and `--layout` with several donors are refused. A second run stores nothing, and a
reversed order does not replace waiting proposals. A DB whose structure was replaced by a take from the CPU (positional
`STATn` names) has a backup of the project before the take. `sclbench take-names PLANT.sclb
DB4 --backup BACKUP_PROJECT[:FOLDER]` lists the older names for the same address, type
and tree (sure until the first structural difference, unsure after it; UDT members and
comments too): listing writes nothing. Confirm with `--all-sure` or `--take PATH`
(repeated) and the `text_hash` of the list in `--expect HASH`: the names go into the
`.sclb` as the block's next edit over the taken text, edit #1 stays in history, and with
`--sync-file FILE` the unchanged sync source is rewritten in the same step. Callers that
still name positional paths refuse the write unless `--allow-callers`; names left
positional (`left`) are named with `sclbench edit`. Global DBs only. The GUI Guide has
no step for this.

## 5. Evidence: IO, symbols, documents (optional)

- IO list: `sclbench io template PLANT.sclb IO.xlsx` writes every I/Q/PI/PQ address the
  code uses in the strict table (`Address;Tag;Type;Description;Device;Sheet`, then
  optional `Symbol now;Comment now;Used in`), `Type` filled from the width
  (`BOOL`, `BYTE`, `WORD`, `DWORD`; or another type of the same width), for you to
  fill `Tag`, `Description`, `Device` and `Sheet` from wiring diagrams or the plant's
  own IO list; `--missing` writes only addresses no kept list describes yet. With
  `.xlsx` the workbook has one `IO` sheet, header bold and frozen, widths, the six
  fill columns formatted as text down the column, reference columns greyed, and a
  `Type` list by each row's width; `.csv` writes the same table as before.
  `sclbench io import PLANT.sclb IO.csv` takes it back: the header is exact, `;`, `,`
  or TAB are told by it, every error is listed before anything is written
  (unreadable address, an address twice, a type of another width or unknown, text in
  Device/Sheet only, more cells than columns; `--json` gives `{row, column, reason}`),
  a row without Tag and Description is counted blank and is no entry anywhere,
  a spare address is kept; a row with only a Description adds a description
  (reported as `description`), and importing a filled template again keeps the
  later list counting, replacing the list's own earlier proposal.
  `Device` and `Sheet` are quoted in the proposal's why and in `context`.
  `sclbench io check PLANT.sclb` shows IO the code uses that no list names and the
  reverse. UTF-8, UTF-16 or cp1251/cp1252; a STEP 7 symbol table export (`.sdf` or
  fixed-width `Symbols.asc`) is read as before; a kept list from an earlier version is
  listed as `earlier format, not read; import it again from the template`, never an
  error that stops status, export or check. An `.xlsx` (recognised by content, kept
  whole as the original and read again by status, check and `--missing`) goes through
  the same header and row check: shared/inline/rich strings, hidden rows read, empty
  trailing rows ignored; a whole number cell is taken as written, a date, formula,
  error, boolean or non-whole number cell is a row error saying how to enter it as
  text; several sheets need the sheet named `IO`, else the error lists them. In CSV,
  a `Tag`/`Device` of `#NAME?`, `0` or `#REF!` that Excel made of `-B12` is refused
  with the advice to use `.xlsx`. `.xls`, `.ods`, `.xlsm`, `.xlsb` and encrypted
  workbooks are refused with what to do. `io import --help` lists the spellings an
  address takes.
- Documents: `sclbench docs PLANT.sclb add FILE...` keeps the plant's manuals,
  descriptions and alarm lists as text (a PDF or a Word file is refused with the way
  to get text out of it); `sclbench docs PLANT.sclb` lists them. They land in the
  export as `docs/`, and an agent cites `docs/FILE:LINE` for a name it takes from one.
- What there is and what is missing: `sclbench evidence PLANT.sclb [--json]` (read only)
  lists every kept project, panel, IO list, symbol table and document with what it gave,
  the IO addresses and DB members nothing describes yet, and the addresses two sources
  name differently (both quoted, none picked).
- Panel projects:
  - **Add:** `sclbench hmi add PLANT.sclb FILE.fwx|FILE.psb|FILE.hmi...` keeps WinCC flexible
    PDATA.FWX projects and `.hmi` project databases whole byte for byte (including user
    administration, which may hold passwords; sclbench never reads or shows that part, so share
    the `.sclb` accordingly). For a supported OP277 ProSave `.psb` backup, its embedded
    `PDATA.FWX` is extracted first and kept whole; other panel types and ProSave formats are
    refused. A `.hmi` project database is kept whole as `hmi-project` and `hmi-panel` remains
    FWX-only; the kind is recognised by contents, not extension. Names are unique over both HMI
    kinds: `--replace` replaces only the same kind, the other kind is refused and `--name` is
    the way out; two rows of one name found when reading are an error naming both. Every file
    of a batch is parsed before anything is kept. The receipt (text and JSON) and `hmi list`
    give format, size, SHA-256 and for `.hmi` the counts of tags, tags with comments, alarms,
    text lists, not understood rows and warnings; `hmi list` lists both kinds with format.
  - **Show and extract:** `hmi show FILE.hmi [--json]` reads a WinCC flexible `.hmi` project
    database (SQL Server data file version 611 or 782; recognised by contents, read only):
    tags (name, PLC address in the `.fwx` reader's normal form, data type, length/array count,
    connection and comment), project languages by LCID, bit alarms (number, class, trigger and
    acknowledge tag/bit with PLC address, text per language), text lists (name, values/ranges
    with text per language), and key events with their function actions. With `--json`, check
    `screens` for each device's screen numbers, names, design sizes and direct widget
    rectangles and layers. Text fields and idle buttons show localized captions, numeric and
    symbolic fields show tag bindings. Check `limits` for constant low and high bounds by tag.
    Review `screen_issues`, `limit_issues` and individual bound reasons before relying on
    missing values. Events of buttons and fields and animations stand at their widget; screen
    lifecycle events and recipes remain unread. Siemens
    system message texts and analog/controller alarms are counted or named as not read, and
    user administration is never read. `hmi show` prints a kept panel or project database (a
    `.sclb` with `--panel NAME`, showing a kept `.hmi` exactly as the file itself), a `.fwx`
    file directly, a supported OP277 `.psb` backup, or a `.hmi` project database;
    `hmi extract FILE.psb --out FILE.fwx` extracts a backup alone. `status` and the HTML report
    count a kept `.hmi` as `hmi-project` with its tags, alarms and text lists, never
    `unknown device` or `0 connections`. `dump` and `extract` name a kept `.hmi` as kept and
    not used by that command yet, while FWX panels beside it continue as before; with only a
    kept `.hmi` they say so plainly, never "no panels".
  - **Compare:** `sclbench hmi diff A B [--json] [--all] [--html FILE.html]` compares any two `.hmi`, `.fwx` or
    supported `.psb` files (read only, no `.sclb`), including screens, key events and constant
    limits for `.hmi` projects as well as panel backups; `--html FILE.html` writes a printable
    self-contained HTML page from the same report data and refuses an existing file:
    - Tags pair by exact name, then unique address/type (renamed counts as a difference; internal
      panel tags are listed apart and ignored when only the panel has them).
    - Alarms pair by number in order (trigger/acknowledge bit, connection where both know it,
      text per language; spaces-only differences are counted apart and still count).
    - Text lists pair by entries (`same`, unique-best `probably NAME` / `probably the same list`,
      or `not paired`); against a `.hmi` project, project-only lists are `only in the project` and
      do not count as a difference.
    - Screens pair by number then name (`OverView` and `Overview` in a project against a panel
      ignore casing and header height when width matches; widgets are still compared).
      Equal-content widgets pair by nearest position so identical widgets shifted by a pixel are
      not swapped.
    - Limits pair by tag and value; against a `.hmi` project, duplicate panel records are
      deduplicated, and limits missing from the panel whose tag is on no screen that was read are
      listed as `only in the project` and named under `not compared`: neither equal nor different.
    - Events pair global and per-screen key/widget bindings by key and trigger in order, naming
      screens and tags (no internal indexes); decoded actions include `SetLanguage`,
      `ActivatePreviousScreen` and `SetDeviceMode`. Recipes are compared between two panels.
    - Animations of paired widgets compare by kind and tag, then by their details: colours,
      ranges and flashing, visibility and enable state, vertical movement. Details that cannot
      be read exactly are counted under `not compared` with their reason.
    - Everything left out is listed under `not compared` / `not compared yet` (unread widget
      kinds appear once when equal on two `.hmi` projects, or labelled `in A`/`in B` when
      different); JSON carries stable `sections` keys. Counts come first, rows cut to 20 unless
      `--all` (`--json` is complete). Exit 0 only when everything compared is equal; 1 on any
      difference or unreadable input; 2 on parse diagnostics.
  - **Dump and export:** `hmi dump FILE --out DIR` writes one panel as a new folder of texts
    (tags, screens, alarms, key actions, address cross-references), SVG outlines of the screens
    and the BMP pictures; which key does what is inferred from the file's structure, and marked
    so. `export` writes `hmi/PANEL.md` per panel: connections, evidence by DB and address and
    M/I/Q, and screens, with nearby labels marked as guesses and addresses in no block of the
    program counted and listed; a kept `.hmi` also has a `hmi/NAME.md` with connections (GUID
    kept, fixed per-panel index over ids in use, equal labels shown apart and every line naming
    its own connection), evidence by DB and address and M/I/Q with tags, comments as rank 6
    evidence (quoted with tag, connection and address, repeated ones counted on how many
    addresses, never a word's comment on its bits), alarms with trigger and acknowledge and
    texts per language, named text lists apart (no guessed tag link), tags not understood with
    reason, warnings and `screens: not read` (never `0 screens`; `export` does not yet write
    `.hmi` screen layouts, key events or constant limits — use `hmi show` or `hmi diff`); DB
    files point to it as to a `.fwx`, and quoted text is escaped so a line break or Markdown sign
    makes no new row or heading. Where a `.fwx` and a `.hmi` give the same address with another tag name, type or
    alarm text, both are quoted under their own names and the line says they differ (no claim
    which is newer or runs). `context PLANT.sclb BLOCK --only hmi` (and `SYMBOLS ADDR --only hmi`)
    shows the same panel evidence at the addresses used, with the tag's comment quoted, capped
    at 20 with the full list in the export and how many hits were left out, including how many
    of those carry a difference. When a panel has several PLC connections each line names its
    connection (a project with one block folder holding blocks is used even when other live
    folders are empty).
  - **Propose names:** `sclbench hmi propose PLANT.sclb [--panel NAME] [--connection N] [--dry-run] [--json]`
    proposes names from the panel's meaningful tags for exact DB members and M/I/Q symbols (source `hmi`),
    printing proposals and skips by reason with counts, never accepting and writing nothing on `--dry-run`.
    A kept `.hmi` project database gives its meaningful tag names the same way, with tags not
    understood and tags without a resolved connection skipped with the reason, and comments
    shown beside proposed and skipped lines only as evidence.
  - **In s7daemon:** In s7daemon's quick window `0 More` → `E Project evidence` lists the kept
    HMI panels and project databases, IO lists and documents; its file dialog offers
    `*.psb;*.fwx;*.hmi` for panels and `*.xlsx;*.csv;*.sdf;*.asc` for IO lists (`.xlsx` first),
    and it adds panel backups or `.hmi` project databases (`A`, `sclbench hmi add --json`), IO
    lists (`I`, `sclbench io import --json`, a refusal showing the first errors and count),
    text documents (`D`, `sclbench docs … add --json`) and proposes names from an offline
    project (`O`, `sclbench names-from --json` on a `.sclb` or a `.s7p` folder; proposals
    only), one file at a time from the system file dialog, then refreshes `sclbench export`,
    and copies the line for an agent restoring the plant (`sclbench export`,
    `context … --only hmi`, `hmi propose --dry-run`; names are proposed, not accepted); without a
    `.sclb` it can create one from the project folder after a confirmation and link it in
    `s7sync.ini`.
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
any block; with the offline project's info records it shows the stored block title and
comment, each network's title and comment, standalone comment lines, blank lines and
inline statement comments in STEP 7's places (an upload has none; an unreadable record
prints nothing for its own network). A block that does not lift (STL, LAD, FBD, or an SCL
block the lifter refuses) is kept as the project holds it and copied at the build.

`sclbench project sources PLANT.sclb --extract BLOCK --out FILE [--source NAME] [--mnemonics english]`
writes the exact lines of an AWL block from its source to a new file (an existing file is
refused); `--source NAME` takes it from that source, named as `project sources` prints it and
compared as STEP 7 compares source names (not case sensitive). A block two sources define is
refused without `--source`, listing each source's name, time and listing state (and whether
its text of the block matches the block where the listing's comparison can tell), ending with
a line saying to give `--source`; an unknown source or one that does not define the block
(naming the sources that do) is refused too; only the sources of the chosen folder's program
count. When every defining source's slice is byte-identical after line
ends, the block is extracted from the first and stderr says which sources agree. The newest
source is never chosen automatically. `--mnemonics english` translates the German SIMATIC STL
mnemonics of the code between `BEGIN` and `END_FUNCTION`/`END_FUNCTION_BLOCK`/
`END_ORGANIZATION_BLOCK` to the English ones and prints the changed statement count and the
counts for each mnemonic pair (`U -> A 38`), while headers, declarations, comments, symbols,
strings and line endings stay byte for byte. A block defined by an SCL source, no source, or
text that is already English, mixed or has an unknown operation or operand is refused with
every reason and its source line number, and no file is written.

## 7. Names and comments

Lifted SCL is readable only with names. Names are a layer over the original: nothing in
the code changes, only what a variable is called. The GUI offers a model endpoint or your
own agent (the export folder and a task to copy); the commands below are the same two ways.
Check the block first: `sclbench context PLANT.sclb FB61 --only header` opens with `scl` or
`stl` (a refusal named there when the SCL block does not lift). A block that stays STL is
copied at the build, so names given to it are stored, reviewed and then left out of the
sources (except a plain STL FC or FB written by `build --stl-sources`). `status` says so in one `kept` line per program (`N names in M blocks are left
out of a build …`, the first five blocks, the rest in `--json`) and a `propose` batch in
one line at its end; the reason is `is not SCL (copied as it is)` for STL, LAD and FBD
blocks and the lifter's own for an SCL block it refuses.

- Main way, a model: `sclbench name PLANT.sclb --agent DIR` (DIR is the folder `sclbench
  export` made) runs one conversation per unit (a block, a global DB, a group of symbols),
  callees before callers, `--jobs` at once. The model reads DIR with `list_dir`, `read_file`
  and `grep` and gives names with `propose` (a dry run first); each name passes the checks of
  `propose` and is stored as a proposal of source `llm`, with a comment and its evidence.
  Without `--agent` one request per unit carries `context --json`. The settings (endpoint,
  optional key file, model) are in `~/.config/sclbench/llm.toml` (on Windows
  `%APPDATA%\sclbench\llm.toml`), format in `sclbench name --help`:

  ```toml
  base_url = "http://localhost:11434/v1"   # OpenAI-compatible server
  model    = "qwen2.5-coder:14b"
  # api_key_file = "~/.config/sclbench/llm.key"  # omit for a local server with no key
  ```

  When `api_key_file` is left out, no `Authorization` header is sent (the GUI form accepts a
  URL and model alone); the host the code goes to is printed first. Replies are cached, a
  repeated run asks nothing; the run is a line of `sclbench runs` (kind `name`). `--dry-run`
  writes nothing.
- Fallback, an agent or script of your own: `sclbench context`, `vars`, `grep`, `symbols` show what a block does;
  `sclbench propose PLANT.sclb --file NAMES.json` (array of `{block, var, name, why,
  comment}`) stores proposals; `--dry-run` checks them and prints one line per entry (the
  verdict, and the reason when refused, with a name the checks take: `try 'Enable'`),
  `--refused` prints only the refused entries and the summary, `--like FB10 FB11` copies the
  names to a block declared alike. `rename` proposes one name.
- Reading as files: `sclbench export PLANT.sclb DIR` draws the project as a read-only folder
  an agent reads with `grep`, `cat` and `ls`: with one nonempty live block folder, `blocks/FB10.scl` at the root (lifted SCL, else `.awl`;
  accepted names and proposals waiting, each marked `// proposed #ID: comment` at its
  declaration; first line: symbol, callers, instance DBs), `db/`, `udt/`, `symbols.csv`,
  `io.csv`, `docs/` (the plant's texts in UTF-8, when the user gave any), `calls.md` (callers
  with actuals) and `INDEX.md` (what lies where, per block the variables positional, proposed,
  accepted, inherited and own as `status` counts them, the words the name checks refuse by
  class, the order of work from the bottom of the call graph up, how to name, the documents and their
  lines; "Accesses past a DB's end": each block's accesses by a constant address outside the
  DB's length, whose lines end `// past the end of ...`). The store remembers the folder and draws it again after `propose`, `rename`,
  `accept`, `reject`, `withdraw`, `recheck --withdraw`, `io import`, `docs add` and
  `view --apply` (only the files that changed are written; a failure is a warning and the
  names stay); `export PLANT.sclb --refresh [DIR]` does it by hand. Edits in the folder are
  overwritten. With several nonempty live folders, each program has its own top-level folder
  (`Bausteine/`, `Bausteine_<id>/`, ...) holding that layout, and empty live folders are left
  out (a wholly empty project marks them `empty` in `INDEX.md`).
  A Rust caller uses `sclbench_cli::project::export::refresh(store, dir)`.

## 8. Review names

`sclbench names PLANT.sclb --status proposed --source io-truth` lists one source at a
time (`--block FB10` and `--var` narrow it further, the filters `names --help` lists),
then `sclbench accept PLANT.sclb ID...` or `reject`; `withdraw` takes a proposal back.
A batch decision can name its rows by query instead of ids:
`sclbench accept PLANT.sclb --source io-truth --block SYMBOLS --var-kind I,Q` decides
the still waiting proposals matching all given filters (several values of one filter
are any of them), and `--all-waiting` takes every proposal still waiting. `--dry-run`
prints the count and a sample first. A query run again decides only what is still
waiting, so repeating it after an interruption finishes the batch; one call is one
transaction. `--why-class` picks evidence classes (`code_equal`, `interface_equal`,
`layout_equal`, `donor_symbol_table`, `io_list`, `panel_tag`, `like`, `other`,
`none`).

A name has one source, the filter `--source`: `io-truth` (a row of the IO list), `agent`
(a script or a person's JSON file, through `propose`), `llm` (`sclbench name`), `offline`
(`names-from`, the plant's offline project), `hmi` (a panel tag, through `hmi propose`) and
`user` (a name you gave with `rename --accept`). In the GUI Guide: a summary per block, accept or reject per block,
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
sclbench build PLANT.sclb OUT                # OUT defaults to build/ beside the .sclb
sclbench build PLANT.sclb OUT --proposed     # proposals waiting count as accepted
sclbench build PLANT.sclb OUT --stl-sources  # plain STL FCs and FBs as AWL sources
sclbench build PLANT.sclb OUT --stl-sources --retry-stl-sources  # ignore the ledger once
```

Writes `OUT/<plc>/`: one `.scl` per FC and FB that lifts, `.awl` for DBs and UDTs,
`Symbols.sdf`, and `order.txt` (compile order; `copy` for a block that does not lift,
taken over from the original, and for a folder UDT proven unchanged against the original
declaration so its interface time stamp stays intact; `sclbench edit`
still shows and edits it, turning it back into a compiled source). With `--stl-sources`, an STL FC or FB that the build copies
without the flag is instead written as an importable `.awl` source: its header, stored
titles and comments, declarations and statements under the name layer's names (initial
values and comments where stored). A block not plain for that stays `copy` with the reason
in the report: an OB, LAD or FBD, `KNOW_HOW_PROTECT`, `STANDARD`, an unknown instruction,
or declarations missing or not fully decoded. A block whose STL source the last recorded
import failed (or put back), or whose verify differed (or restored after a failed compile),
is a `copy` with that reason on the next `build --stl-sources` while its source text is
unchanged (its build note carries `source=HASH`); a changed name or a different source text
is written again, and an equal or unreachable-BE result stays a source. A later import
`compiled` clears only an import failure, never a verify difference; import `kept`, verify
`missing` or `extra`, and unknown outcomes change nothing. A failure and a difference
are kept apart, so a later failure never hides a difference. The reason names the run and its
date (`sclbench runs PLANT.sclb --items ID` shows it), and the report ends with a `retry` line
counting such copies. `--retry-stl-sources` ignores the ledger's results for that build.
Without the flag the build is unchanged. The GUI's Save step writes the same folder with short
steps for SIMATIC Manager (import `Symbols.sdf` over the old table, compile the sources in the
order of `order.txt`) and the HTML report of step 13; no VM is needed for it. On a PC with
STEP 7 and s7daemon the same step has "Write into STEP 7", which does the import and the
verify of step 11 and records them in the ledger of step 13 (step 14).
A second for a hundred lifted blocks, about a minute for 300 (debug build). OUT is refused when it holds files but no
earlier build. After a change of names, `sclbench build PLANT.sclb OUT --patch OUT_BEFORE`
(OUT_BEFORE the build imported before) writes `patch.txt` beside `order.txt`: only the
blocks that must compile again, the others `copy`, for an import of `patch.txt` over the
project the earlier import made (step 15; the GUI's step 6 does it on a PC with STEP 7). Its first output line says
`patch.txt: N sources to compile (of M)`, and the ledger line says `patch of OUT_BEFORE`
or `full`.

## Comparing a TIA Portal export (optional)

To take the recovered program into TIA Portal instead of STEP 7, build the TIA target
(`sclbench build PLANT.sclb OUT --target tia`; one `.scl`/`.awl`/`.db`/`.udt` per block,
`tia-order.txt` and `tia-notes.txt`) and export the blocks from TIA Portal. Compare the
exported texts with the build:

```sh
sclbench tia-verify BUILD_DIR EXPORT_DIR [--json]
```

For every block in `BUILD_DIR/tia-order.txt` it reports one of five classes:

- `equal` — the texts match up to the accepted spelling rewrites (`equal, spelling only` is not a separate class);
- `rounded` — only REAL values differ, and they are equal in 7 significant digits;
- `differs` — the first difference, with both texts' line numbers and the reason;
- `missing` — the block is not in the export;
- `extra` — an exported block the build does not have.

Counts are printed at the end; the exit code is 0 only when every block is `equal` or
`rounded`, 1 otherwise. It compares texts only, not behaviour and not compiled code.
Tags named in the build's `tia-tags.txt` are matched with their addresses. TIA Portal names any other
absolute address by a tag of its own (`Tag_1`): such addresses are counted and not checked.
A block renamed in TIA Portal (see `tia-block-names.txt` below) is still matched with its build
text: the export file is found by its TIA name and the names inside the export text are mapped back
to the build's block number names before comparing. This holds for exports from `tia export` and
`tia sync` as well.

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
   in `Siemens\Step7` (Program Files). Without it STEP 7 waits about 2.6 s on every change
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
sclbench vm import --original GUEST_ORIG --build OUT --folder Bausteine --name rebuild --fetch REBUILT --record PLANT.sclb   # --folder: dir under OUT (default 00000001)
sclbench verify ORIG REBUILT --record PLANT.sclb
sclbench verify UPLOAD REBUILT --original-upload    # first project is a PLC upload; see below
sclbench vm smoke --project GUEST_ORIG    --record PLANT.sclb --note original
sclbench vm smoke --project GUEST_REBUILT --record PLANT.sclb --note rebuild
```

- `vm status`: agent answers, STEP 7 helper and PLCSIM processes, the NotiFile/RegFile
  right, the two tasks, STEP 7's project list (its entry count, and from 300 the cost STEP 7
  pays on every change of a block; unknown when the list cannot be read, never unfit), windows
  of the user's session; exit 1 on a window of STEP 7, PLCSIM or
  `SCSDialogX` left open (a job in the guest closes it by PID first; on this PC it refuses without
  `--kill-step7`). A silent agent means the VM itself
  hangs (it happens after hours of work): restart it by hand, sclbench cannot.
- `vm import` (about 3.5 min): the build is imported into a copy of the original in the
  guest, SCL is compiled by STEP 7 through `s7daemon-cli import-build` over
  `s7com32.exe`.
  A source is compiled over its block, so kept callers get no time stamp conflict. Prints `compiled N, failed M, kept K`; a failed block
  is copied back from the original and its SCL error is in the transcript in `--out`
  (default `vm-out/`). Block names under `--name` are letters and digits only.
  `--original` and `--project` are paths in the guest; `--build` is a host path: the build folder `OUT` itself,
  which holds the program directory (`OUT/Bausteine_00000012`, as `sclbench build` names it, or
  `OUT/Bausteine`; `chain run` passes its `WORK/build` and finds the only directory), not a folder inside it.
  `--folder` is that directory name, not the block folder id `00000012`.
- `verify` compares code of every OB/FC/FB, layout and values of every DB and layout of
  every UDT, original against rebuild; exit 1 on any difference or missing block. With
  `--original-upload` the first project is explicitly a PLC upload and the second its
  rebuild: UDTs found only in the rebuild are listed one per line as
  `UDT7  rebuild only (original upload)`, kept out of `extra`, `data_total` and the JSON
  `blocks` (JSON carries `rebuild_only_udts` and `summary.rebuild_only_udts`, the text adds
  `, rebuild-only UDTs N`), and recorded as `rebuild_only_udt` items with
  `original-upload=true` in the run's args. The first project holding any UDT or no
  comparable blocks is refused, and every other difference (extra DB, missing block, DB
  values, restored block) still exits 1. A code
  block differing only by unreachable trailing `BE` (`65 00`) words after its last `BE`
  (proven as in `docs/DESIGN.md`) is its own class, `unreachable BE at the end`, counted
  apart from equal and differs; it passes and is not sent back to copy. It
  needs the rebuilt project on the host: `vm import --fetch DIR` copies it back (a new or
  empty folder, through the shared folder). About 1 s. After the fetch the run removes
  from the shared folder what it put there itself (its build copy, launcher and output);
  `vm smoke` does the same with its launcher and the fetched summary, log and buffer, once
  they are on the host (not after a failed fetch); `--keep-share` leaves them.
- `vm smoke` (about 3.5 min each): memory reset, download, RUN, mode and diagnostic
  buffer through `s7daemon-cli plcsim-smoke` over `s7com32.exe`. Prints `download ok N failed M`
  (never 0 blocks), `state end`, the number of events; exit 1 when the test failed (no block
  downloaded, a step failed), after it is recorded; some blocks failed (`differs`) is exit 0. `--template`, `--iface 1`, `--program-path` are for an upload whose station
  reaches PLCSIM only through a template or a given interface. Compare the original and
  the rebuild: same counts, same `state end`, same buffer without time stamps.
- If a log does not grow and the STEP 7 compilers (`s7kafapx`, `s7sclapx`) make no CPU
  progress for `stall_minutes`, the job stops, lists the windows of the user's session and
  the log's last line and exits 1: it names the window that is the likely cause (a modal
  dialog in a session no one sees is the usual one), or says that the script itself may hang
  when none is open. A compiler working through a long source counts as progress even while
  the log stands still; a dialog waiting for an answer uses no CPU and is still caught. A
  source line of 255+ characters, or a name read as an address or keyword, can make STEP 7
  compile a block to nothing without an error; check the compiler errors in the transcript
  (a failed SCL, STL or DB source has its error pane messages, each with its source line,
  under it and in `import.json`, at most 20 messages with the rest counted; if the pane
  cannot be read the log says so and the import goes on).

## 12. All of it in one command

```sh
sclbench chain run PLANT.sclb [--proposed] [--stl-sources] [--retry-stl-sources] --original-guest 'C:\work\orig' [--template GUEST_DIR] [--iface 1]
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
`--iface` are remembered for later runs; the last two reach both smokes; `--stl-sources`
builds as `sclbench build --stl-sources` does, and the next chain's build reads the
recorded import and verify results as that build does; `--retry-stl-sources` (needs
`--stl-sources`) ignores them for that build.

Full chain, two projects (debug build):

| project | build | import | verify | smoke original | smoke rebuild | in all |
|---|---|---|---|---|---|---|
| 217 blocks, own station | 1 s | 211 s | 1 s | 211 s | 226 s | ~11 min |
| 432 blocks, `--template` station | 77 s | 260 s | 0 s | 414 s | 397 s | ~19 min |

A smoke through a template station loads about one block a second.

Fallback, when one VM step cannot run through the driver: do it by hand (the import with
`s7daemon-cli import-build`, the smoke with `s7daemon-cli plcsim-smoke` or `sclbench vm smoke`)
and give the chain its results: `--from verify --imported HOST_DIR --imported-guest GUEST_DIR`,
and for smokes made outside `--diag-orig` / `--diag-new` (with `--from smoke-new` or
`--only compare`). The smoke tests themselves run in the VM (or on this PC with STEP 7, mode
local): a `chain run --only compare` without them says so and names the two files their
`LOG.diag.txt` gives, a `smoke-orig`/`smoke-new` step or a smoke test made by hand.

### On the user's own Windows PC (mode local)

On a PC with STEP 7 installed, the same commands run on this PC, in 32-bit PowerShell as the
current user, on local paths (`mode = "local"` is the default there; see DESIGN, "Platforms").
The import runs `s7daemon-cli import-build` over `s7com32.exe`; a copy whose `Global\Language`
starts with a language STEP 7 has not installed gets an installed language first in the copy
only (the original keeps its file); a write of a new copy does this before `Projects.Add`, and
a project that was there before the write (the user's own copy, `--into`) is left untouched.
The CPU's blocks beside the offline
project are listed by `s7daemon-cli online-list` and uploaded into a scratch copy by
`s7daemon-cli online-upload`, both over `s7com32.exe`; the smoke test runs `s7daemon-cli
plcsim-smoke` over `s7com32.exe`, and status runs in 32-bit PowerShell. No `vm.toml` is needed,
no scheduled task and no shared folder:
omit `domain`, `shared_*`, `user`, `*_task` and pass `--original` / `--project` as ordinary local
paths (`C:\S7Proj\plant`), the folder holding the project's `.s7p`. They work as in steps 11 and
12, `chain run` included.

- Deliver it with the Windows pack: `python3 -I tools/win_pack.py OUT` cross-builds
  `sclbench.exe`, `sclbench-gui.exe`, `s7daemon.exe`, `s7daemon-cli.exe` and the 32-bit COM
  helpers, adds any MinGW runtime DLLs an executable imports, and a README into
  `OUT/sclbench-win-x64/` and its zip.
  Settings are `%APPDATA%\sclbench\`,
  the cache and the working copies under `%LOCALAPPDATA%\sclbench\`.
- Before a job, close SIMATIC Manager and the SCL editor: a job refuses while s7sclapx,
  s7kafapx, s7wsvapx or s7tgtopx runs and names them; `--kill-step7` stops them instead
  (with any change not saved). PLCSIM (`s7wsvapx`) holds the STEP 7 licence too, so a job
  stops it at its end; `plcsim-smoke --keep` leaves it up on purpose.
- The rights on NotiFile/RegFile (step 10.4) can only be granted by an administrator of
  that PC: `vm status` reports them, `--fix-acl` changes nothing there, and a refusal
  prints the `icacls` line.
- The generated launcher runs with `-ExecutionPolicy Bypass`; a group policy set to `AllSigned`
  blocks it, and what PowerShell says goes to `<log>.stderr.txt` beside the job's log.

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
changed from there only through accept and reject. On the PC with STEP 7, step 6 of the
Guide "Write into STEP 7" has s7daemon write the build into STEP 7, verify it and record both
runs in the ledger, the way step 11 does in a VM. The card picks the target from what SIMATIC
Manager has open: a new copy `<original>_R` beside the original (laid out from the original
the `.sclb` keeps; the original is never written), the user's own copy of the original when
`verify` finds it equal to what the `.sclb` keeps (`order.txt`, the project copied aside
first), or, after a first write, the copy this `.sclb` wrote (`Write changes since this
write`: step 15's patch). The target line names the open project's full path, and `Make a
new copy instead` switches to a fresh copy. Its bars show the steps and the phase (compile N
of M); Cancel is taken between steps. The result lists written and failed blocks (a failed one gets its
original back), verify's counts and the log; the manual steps of step 6 fold under a
toggle. Blocks that still differ from the original are a table in the card: name, number of
differing code lines, state `to decide` / `accepted`, and Compare. Compare shows original
and written code side by side under `Original` and `Written copy` with only real code
differences highlighted, jumps from one group of adjacent differing lines to the next, takes
an optional reason and Accept (or Withdraw; Accept is hidden once accepted, and a decision's
time is local). Missing blocks and blocks whose source failed in the ledger import that wrote
the copy are named in the panel without Accept; while any exist step 6 stays yellow with
`N blocks missing, N sources failed` (only `failed` counts, a planned put-back is not a
failure; newest outcome per block across a patch clears a restored or compiled block, and
the `import.json` file is only a fallback).
A block the user edited in the `.sclb` is shown as `edited by you`, not counted as to
decide and not acceptable. Decisions are stored in the `.sclb` by content hash over the
compared content (with hash version and verify's fields), so unchanged content stays
accepted after another write and a changed side, another version or other fields asks
again; only a copy this `.sclb` wrote in its ledger is used. Step 6 is yellow until every
differing block is decided and none is missing or source-failed, then green with the
accepted count; a gone or unreadable copy is reported and not green. The HTML report lists
accepted blocks that still hold, others apart as `no longer valid`, and says when decisions
were not checked. The same list and decisions from the command line:
`sclbench accept-diff list PLANT.sclb`, `sclbench accept-diff accept PLANT.sclb FC100
--expect HASH --reason "..."`, `sclbench accept-diff withdraw PLANT.sclb FC100`
(`--json` for tools; the list prints missing and source-failed blocks and its last count is
`to decide`). To keep a lifted FC/FB as the original instead:
`sclbench keep-original PLANT.sclb BLOCK [--reason TEXT] [--folder ID] [--dry-run]`, take it back with
`--withdraw`, list with `sclbench keep-original list PLANT.sclb [--json]`; in the GUI's step 6
a differing FC/FB (to decide or accepted) has `Keep the original` beside Compare/Accept, and
the confirmation in the panel shows what happens, the sources cut, the callers (with
`these can no longer be compiled by hand in STEP 7; sclbench's own writes still work`), the
backup folder and a reason field; a refused dry run is shown whole and cannot be confirmed.
While it runs the steps and progress show and no second start or other write from the window
is accepted; after it the list is read again, the block leaves the differences, step 6
counts it, and a failure shows its whole text in red with the backup folder and can be
copied. A kept row has `Put the original back now`; under the differences `Kept originals`
lists block, reason, who, local time and `Use the restored source again` (withdraws the keep
and says the restored source returns with the next write; nothing is written now); beside
that message `Undo` stores the same keep again (same reason, who and time) while the block in
the written copy is unchanged, and refuses with the reason when it changed. Without a
running s7daemon or with one too old for the operation the button is greyed with the reason
beside it and nothing is recorded silently. Keeping an
accepted block removes nothing and `accept-diff`/step 6 show it as `original kept, not in
the copy yet` (not to decide; a keep is for later writes, so the written copy still has the
recompiled block until another write, step 6 is yellow `needs you` with `N kept originals
not written yet: write into STEP 7 again`, undecided first when both, and a kept equal block
without a row is done with `N originals kept`). `keep-original` refuses non-FC/FB,
non-lifted, Siemens system blocks, blocks with an edit in force, and interfaces not provably
the original's (verify's comparison: only `SSBPART` refuses; `LOCDATALEN` is local stack,
not interface); `edit --from`, `edit --check` and the s7daemon paths refuse a kept block
and name the withdraw command. A kept block is treated as copied in every build and patch:
no lifted source is written, a block SCL names is generated from its declarations with the
original put back, and the build report says `original kept by you`; a changed original in
the `.sclb` stops the build. The HTML report and `status` count kept blocks. The same run
without the window: `s7daemon-cli write-build` (tools/s7daemon/README.md).
The daemon's log is `%LOCALAPPDATA%\s7daemon\daemon.log`, each write's report
`%LOCALAPPDATA%\s7daemon\write\write-<time>\report.txt`.

## 15. Maintenance: a change after the closure

The plant runs on the rebuilt project; a comment, a constant or an initial value changes.
Edit the source the build writes, keep it in the store, import only what it touches, and
prove that nothing else changed:

```sh
sclbench edit PLANT.sclb FB110 --show [--proposed] --build chain/build > fb110.scl    # the text a build writes now
#   ... change fb110.scl (any editor; cp1252 or UTF-8) ...
sclbench edit PLANT.sclb FB110 --from fb110.scl [--proposed] --build chain/build --check   # writes nothing
sclbench edit PLANT.sclb FB110 --from fb110.scl [--proposed] --build chain/build --note "speed limit 95 %"
sclbench edit PLANT.sclb                       # the edits in force; `edit PLANT.sclb FB110`: its versions
sclbench build PLANT.sclb OUT2 [--proposed] --patch chain/build   # BASE: the build the last import took
sclbench vm import --original 'C:\work\orig' --onto 'C:\work\imp\PLANTimp' \
    --build OUT2 --name PLANTm1 --fetch IMPORT2 --record PLANT.sclb
sclbench verify chain/import/project IMPORT2 --expect-changed FB110,DB111
sclbench vm smoke --project 'C:\work\imp\PLANTm1imp' [--template GUEST_DIR] [--iface 1] --record PLANT.sclb
```

- On the PC with STEP 7 the GUI's step 6 does the last four lines: with a copy this `.sclb`
  wrote before open in SIMATIC Manager it builds with `--patch` against the build that copy's
  sync folder names, and s7daemon imports `patch.txt` into it (the project copied aside under
  `.git/s7sync/before`, the sources on branch `sclbench`) and runs `verify BEFORE COPY
  --expect-changed` on the blocks it wrote. A patch of nothing is refused as `patch.txt
  compiles nothing`. A copied block without declaration (an upload's) that a kept source
  needs is generated first, as are the FBs an instance DB it reads through holds.
- A source STEP 7 refused in BASE's import (the original is in the project there) compiles again
  with the next patch, though unchanged: the report names it. The patch reads
  `BASE/<plc>/import.json`, which `vm import`, `chain` and `s7daemon-cli import-build` run on
  that folder leave; for an import made elsewhere copy its summary there, else the report says there is none.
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
- Keeping the original: `sclbench keep-original PLANT.sclb FC100 --reason "..."` keeps a
  lifted FC or FB as the original in every later build and patch (schema 11, separate from
  accept decisions). A kept block that still differs in the written copy shows as `original
  kept, not in the copy yet` and step 6 stays `needs you` until another write; the interface
  proof refuses only `SSBPART`, not `LOCDATALEN`. `build` treats it as copied: no lifted
  source file or batch unit, and
  when SCL names it the existing `generate` path compiles a stub from its declarations and
  puts the original back last; the report says `original kept by you`. `build --patch BASE`
  restores a newly kept block BASE compiled, leaves a kept unchanged block without a line,
  and compiles a withdrawn keep again even when its text matches BASE; a later patch
  compiling a caller generates the kept block first and puts the original back. A changed
  original stops the build, and `merge build` refuses while a keep is in force. Withdraw
  with `keep-original PLANT.sclb FC100 --withdraw`; `keep-original list` lists them.
- One-step keep in the written copy: on the PC with STEP 7,
  `s7daemon-cli keep-original --sclb PLANT.sclb --block FC100 [--reason TEXT] [--plc ID]`
  (dry-run with `--dry-run`) puts the `.sclb`'s original into the copy this `.sclb` wrote last:
  it refuses a busy editor/PLCSIM or dialog, a copy with unsynced or uncommitted sync changes
  (commit the sync folder first), a block `sclbench keep-original` refuses, and any unit that
  cannot be cut safely; it backs up the whole copy beside the sync folder, writes a blocking
  marker before the first change, cuts every unit defining the block out of every source in
  STEP 7 and the sync folder without compiling and lists its callers, copies the original from
  a fresh scratch copy of the `.sclb` layout (removed at the end), checks the reread (including
  time stamp conflicts, where unreadable stamps fail), writes generated text into the sync
  view, records a verify run and commits the sync folder, and records the keep last. A
  failure returns the block, every source and the sync files from the backup and says so; the
  marker is removed after success or a verified return, and stays after a killed run or failed
  return so later writes into that copy refuse and name the backup folder and the marker file
  to delete once the copy is dealt with. The same operation is the link op `keep_original` with
  progress/step/done events; GUI step 6 uses it for `Keep the original` / `Put the original
  back now` (dry run to confirm, then the run showing its steps), and an older daemon pack is
  greyed with the reason (tools/s7daemon/README.md, "Keeping the original in the written copy").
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
- `edit ... --check` says first, writing nothing, whether `--from` keeps the text and `build`
  takes it: exit 1 with the reason when the block has no source to edit, the text is no source
  of it, or it changes what copied blocks were compiled against (the `stale` lines, only those of
  this text; `--json` for tools). A tool writing the source into STEP 7 asks it before the write.
  For a DB it gives `--over CURRENT`, the text STEP 7 holds now: a layout equal to CURRENT's
  leaves the copies it names `already_stale` in STEP 7 (`ok: true`, no refusal), while a
  differing layout, unreadable CURRENT or one of another block is refused as today.
- A working copy of the original to write a build into (the original itself is never written):
  `sclbench project restore PLANT.sclb 'C:\S7Proj\PLANT_R'` writes the project folder the `.sclb`
  keeps, byte for byte, into a new or empty folder; open it in SIMATIC Manager (File > Open).
  `sclbench verify ORIGINAL PLANT_R` is equal when the original has not changed since the import.

## Exporting to TIA Portal (optional)

- Straight from an S7-1500 memory card: `sclbench card build CARD OUT [--dicts DIR]` reads the card
  folder or `.img` image (never writes it) and writes a folder `s7daemon-cli tia create --build
  OUT` accepts: the flat `.scl`, `.awl`, `.db` and `.udt` block texts, `tia-order.txt` with UDTs
  before their users, FBs before their instance DBs and callers (FBs reading each other's
  instance DBs go in first as their declarations alone, from `interface/`; a cycle left is noted in
  `tia-notes.txt`), `tia-tags.txt` from the card tag tables (user constants are counted and noted),
  a `NAME.xml` (SimaticML) for an FB or a ProgramCycle, CyclicInterrupt or PostServo OB whose
  networks are LAD and/or SCL within the known rules (FB calls on `en`, TON with a typed time,
  R_TRIG, PUT/GET, PID_Compact, indexed array members, ten instruction versions and the proven SCL
  nodes, symbols and instructions), listed last in `tia-order.txt` (any other LAD/SCL block is left
  out with the reason; a cyclic interrupt OB whose cycle time the card does not give is noted in
  `tia-notes.txt`, as TIA then uses its default 100 ms),
  `tia-tech-objects.txt` when the card has motion technology objects (`IDBofFBT`, made by TIA with
  default parameters),
  `tia-device.txt` when the block property documents' `Mlfb` and `FwVersion` agree and match a
  plain order number of class 72 (otherwise no file and a note), and `tia-left-out.txt` naming each
  block left out for `??`, LAD/FBD/Motion networks, know-how protection or being a Siemens library
  block TIA already has. Its callers stay in the order with a note naming what they miss, and the
  written and left-out counts add up to `card list`.
- To keep a card for later, run `sclbench import --card CARD PLANT.sclb` with the folder or
  image and a new project path. The project contains the entire card, including unused image
  sectors. Protect it like the original. Run `sclbench status PLANT.sclb` to list the blocks,
  `sclbench docs PLANT.sclb` / `sclbench docs PLANT.sclb add FILE... [--replace]` to keep the
  plant's text documents in the project, and `sclbench export PLANT.sclb DIR [--dicts DIR]` to
  review their text, `docs/`, and `INDEX.md`.
  Run `sclbench build PLANT.sclb OUT --target tia [--dicts DIR]` with a new or empty output
  folder. This writes the same files as the direct card build above, even after the card is
  removed. Check `tia-left-out.txt` and `tia-notes.txt` before creating the TIA project.
  Export and build use the external XML dictionaries in the card-dicts cache unless you
  give their folder with `--dicts`. Classic build options are refused for cards.
- Compare two S7-1500 cards (folder, `.img`, or card `.sclb`):
  `sclbench card diff A B [--json] [--text BLOCK] [--dicts DIR]`. Blocks are matched by type and
  number (with unique same-kind, same-name unmatched pairs reported as renumbered) and classified
  as equal, code/text differs, only start values differ (DB), only comments differ, name or number
  differs, only in A, only in B, or not comparable (when protected, unrendered networks, or `??`
  gaps are present; with the same gaps on both sides and another readable text it is a difference). Tag tables report added, removed, and changed tags (name, type, address,
  comment). `--text BLOCK` prints a unified diff of that block's rendered text. Exit code is `0`
  when nothing compared differs and `1` when differences are found.
- Write TIA external sources from a STEP 7 Classic `.sclb`:
  `sclbench build PLANT.sclb OUT --target tia`.
  The output folder holds `tia-order.txt`, `tia-notes.txt`, `tia-tags.txt` when the program has
  I/Q/M/T/C symbols (UTF-8, tab separated name, TIA type, TIA address, comment; block, DB, UDT, SFC
  and VAT symbols are counted as left out, peripheral PIW/PQW symbols are noted and left out because
  TIA tags have no `:P`; `DT`/`DATE_AND_TIME` does not fit a dword, and names holding `"` or no name
  are noted and left out), `tia-device.txt` when the classic project links the program to a unique
  S7-300 CPU record in `hOmSave7/s7hstatx/<id>.s7h`, and `tia-graphic.txt` when written OB, FC or FB
  blocks were LAD or FBD in the original (`BLOCK<TAB>LAD|FBD`, one line per block in `tia-order.txt`;
  no file when none; one report line has the counts). When written OB, FC, FB or DB blocks have a
  symbol name in the program's symbol table (including names sclbench gave the block), it also writes
  `tia-block-names.txt` (`BLOCK<TAB>NAME`, one line per block; no file without symbols). A name is
  left out and noted in `tia-notes.txt` when it is empty, longer than TIA's limit of 125 characters,
  holds a control character or `"`, is the name of another block, equals a tag in `tia-tags.txt` or
  is a block number name of the build (all compared without case); the block keeps its number name.
- Failsafe blocks (header language 31, 33, 34, 35 or 39) and Siemens communication library blocks
  calling SFC 131-134 (`FAMILY COMM`, `AUTHOR SIMATIC`) are left out of `tia-order.txt` and listed in
  `tia-left-out.txt` with the reason. Their callers stay in the order with a `tia-notes.txt` line naming
  the missing block; the build prints `N failsafe blocks left out: make them again in STEP 7 Safety`
  and names `sclbench project failsafe` for the list and printout.
- To make the F-program again in STEP 7 Safety, `sclbench project failsafe PLANT.sclb --out FILE.html`
  gives the groups, the author and language of every block, the user's blocks as STL (the same text
  as `project stl`) and their DB values, the F-I/O table, the library blocks named without code, and
  a checklist. It never generates F-blocks and the page is marked `NOT VERIFIED - NOT SAFETY SOURCE`;
  a safety engineer has to check and rebuild the safety functions.
- With an open TIA Portal that has no project loaded, create the project and compile it:
  `s7daemon-cli tia create --build OUT/00000001 --into NEW_DIR [--device ORDER/VERSION] [--name N]`.
  `--device` overrides `tia-device.txt`; without either, the command refuses and names both ways.
  If TIA Portal does not support the classic CPU or firmware, it fails with TIA's error and does
  not substitute another CPU (pass `--device` to pick one explicitly).
- `s7daemon-cli tia create` reads `tia-block-names.txt`, if present: after the last import round and
  its compile it sets `PlcBlock.Name` of each named block through Openness, compiles again and saves.
  A name TIA refuses (for example one already taken in the CPU) is printed and logged; the block keeps
  its number name and the create does not fail. The command prints `N blocks renamed, M kept their
  number` and one line per refusal; `--keep-numbers` turns the renaming off. The tray's create path
  does the same, and its LAD/FBD hint names the blocks as the user will then see them. UDTs are not
  renamed yet.
- `s7daemon-cli tia create` reads `tia-tags.txt` and makes the tags through Openness in a tag table
  named `sclbench` before the block sources: `PlcSoftware.TagTableGroup.TagTables.Create` and
  `TagTable.Tags.Create(name, dataTypeName, logicalAddress)`. Comments are written through the
  read-only `Tag.Comment` `MultilingualText`, its `Items`, and each item's writable `Text`; a comment
  TIA refuses is logged as `TAG COMMENT FAILED name: reason` without failing the tag. A tag TIA
  refuses is logged as `TAG FAILED name: reason`, the run goes on, and the summary ends with
  `N tags, M failed`. A build without `tia-tags.txt` works as before.
- `s7daemon-cli tia create` reads `tia-tech-objects.txt`, if present (`NAME<TAB>TYPE<TAB>VERSION<TAB>NUMBER`,
  `NUMBER` optional): after the tags and before the first block it creates each object through
  `PlcSoftware.TechnologicalObjectGroup.TechnologicalObjects.Create(name, type, version)` and sets
  `AutoNumber = false` and `Number` when given. A failing object or refused number is logged and
  the rest go on. The summary and `tia-create.log` note once that parameters and hardware links
  are TIA's defaults and must be set by the user (so compile errors about drive/encoder telegram
  addresses are expected). A build without `tia-tech-objects.txt` works as before.
- `s7daemon-cli tia create` reads `tia-ob-attributes.txt`, if present
  (`BLOCK_NAME<TAB>CYCLE_US<TAB>PHASE_US<TAB>PRIORITY`, `-` = not given, `#` comments allowed;
  every block name must appear in `tia-order.txt`): after import and renaming and before the
  final compile it sets `CyclicTime`, `PhaseOffset`, and `PriorityNumber` via Openness
  `SetAttribute`, skipping values already equal and reading back written values. Refused,
  missing, or read-only attributes are logged as `OB ATTR FAILED` without stopping the create.
  A build without `tia-ob-attributes.txt` works as before.
  `card build` writes `tia-ob-attributes.txt` for written OBs whose event object in class
  `00000003/0` is reached through the OB's `0xA4` link (cycle/phase for cyclic interrupts only,
  skipping non-divisible values with a note; no rows for MC-* OBs; no priority for OB1/OB80).
- `card build` also writes `tia-tech-parameters.txt` (`OBJECT_NAME<TAB>PARAMETER<TAB>TYPE<TAB>VALUE`)
  for `TO_PositioningAxis` / `TO_SynchronousAxis` 4.0 objects in `tia-tech-objects.txt`, resolving
  member names through the card's own `TO_Struct_*` UDT XML (skipping telegram pointers silently
  and writing drive/encoder parameters as notes). `s7daemon-cli tia create` sets them through
  Openness `Parameters.Find(name).Value` (`DynamicLimits.*` before `DynamicDefaults.*`, one retry
  for refused rows, read-back verification, non-fatal failures).
- When the build has `tia-graphic.txt`, `s7daemon-cli tia create` prints at its end a short text
  naming those blocks by language; the tray's result gives their count and the menu command. In TIA Portal select them in the project
  tree, right click, "Switch programming language" > FBD or LAD: TIA redraws network by network, keeps
  what it cannot draw as STL, and does not keep row comments.
  This works on an S7-300/400 CPU only; on S7-1500 TIA offers the menu greyed out. For an S7-1500, make the
  project with an S7-300/400 CPU, switch the blocks there, compile, then right click the PLC,
  "Migrate to S7-1500": the migration refuses a program that is not compiled, and the blocks stay
  LAD or FBD on the new CPU (checked with one FBD block from a 319F to a 1518F). Read TIA's migration log: it
  lists the networks calling instructions an S7-1500 no longer has (3 blocks of 90 in that program).
- On S7-1500, TIA gives a block from a source optimized access unless the source says otherwise, and a program from
  STEP 7 reads its DBs by address. So every block is written with `{ S7_Optimized_Access := 'FALSE' }`. STL
  that relies on registers an S7-1500 does not keep (the RLO and the open DB after a call) still has to be changed by hand.
- What is **not** carried over: hardware configuration, networks/subnets, LAD/FBD/GRAPH as original
  graphical networks, and the full `Symbols.sdf` (only its I/Q/M/T/C rows go into `tia-tags.txt`; TIA
  still generates automatic tags for direct addresses the table does not name).
- Only import and compilation are checked; runtime behaviour in TIA has not been compared against
  STEP 7.
