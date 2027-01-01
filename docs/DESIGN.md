# sclbench design

## Goal

One Windows/Linux binary for SIMATIC S7 Classic (300/400) code. The work is
collecting every piece of evidence about a plant and turning it into a
readable, maintainable project where each name and comment says where it came
from. Three jobs, on one project store:

1. **Recovery.** Turn the STL of blocks uploaded from a PLC (originally written
   in SCL, sources lost) back into SCL: first the structure with neutral names
   (`IN0`, `STAT3`, `TEMP5`), then meaningful names and comments proposed by an
   agent (or by `sclbench name`) and accepted by the user.
2. **Closure.** Prove the result: build import sources, compile them in STEP 7,
   compare the rebuilt project with the original (`verify`), run both in PLCSIM
   and compare their diagnostic buffers (`chain run`).
3. **Maintenance.** Once a plant runs on the rebuilt project, change a comment,
   a constant or a line in the source a build writes, and prove that exactly the
   intended blocks changed (`edit`).

Scope: S7-SCL blocks (the block header's language flag 4). LAD, FBD, STL
blocks, SFC and SFB are carried over as the project holds them. A classic program
goes to TIA Portal as external sources (`build --target tia`), and a project
open there can be read (`s7daemon-cli tia`, "TIA Portal" in
`tools/s7daemon/README.md`). Of an S7-1500 only the memory card is read. What was planned and not built is collected in "Not
built" at the end; nothing outside that section describes a plan.

`docs/WORKFLOW.md` is the walk-through of the whole way; `sclbench --help`
(and `<command> --help`) is the reference of commands and flags.

## Inputs

The user hands over whatever exists, as it is. Only the upload is required.

A STEP 7 project usually holds several PLCs. The unit of work is the S7
program of one CPU: it has its own Blocks, Sources and symbol table. One
`.sclb` holds one plant (one STEP 7 project) with all its programs, so the tree
follows SIMATIC Manager (project, station, CPU, S7 program). Station, CPU and
program names are recorded in the project; an H system is one program,
multicomputing CPUs in one rack are separate programs. Documents usually
describe the whole plant and belong to the project.

`sclbench import --step7 DIR PLANT.sclb` keeps one STEP 7 project folder whole
(the folder with the `.s7p` file, copied while SIMATIC Manager is closed). It
is the richest input. Each block folder (`ombstx/offline/<id>/`) keeps every
block as dBase records: the MC7 code, the interface (types only for uploaded
blocks, which is where the positional names `IN0`/`TEMP3` of an upload come
from), and for offline blocks names, comments and the block language. An upload
done into a project lands there as its own block folder with code and interface
only, SCL blocks included. Sources in the project (`s7asrcom/`) are kept as
well. The MC7 decoder is our own work, built against the STL that "Generate
source" writes for the same blocks: STL blocks with both forms are the oracle,
SCL blocks are what it serves. STL comes with English or German mnemonics;
both are parsed.

The offline info subblock beside a block's code is kept too: its title and
comment live in the block's SSBPART, and each network's title, comment and
stored entries in MC5CODE's ADDINFO. The low byte of an entry's kind says what
it prints (the high byte varies by project and changes nothing): `00` a
standalone `//` comment line, `20` a blank line, `80` an inline comment on the
statement's line, `C0` a separate `OPN DB` statement with an optional inline
comment; empty `80`/`00` still print `//`, empty `C0` prints none. Statement
numbers count rendered instruction lines, so a CALL and each argument line are
one statement each. `project stl` prints stored titles, comments, standalone
comment lines and blank lines in the places STEP 7's generated source puts them
(block heading before the declarations, network title and comment lines, a
comment or blank after the statement line it belongs to); an upload has no
such records and prints none, and an unreadable record leaves its own network
empty while the others still read. They are not gated on the info/code time
stamps (SCL-compiled blocks differ there and still match generated source) and
are not code: `verify` treats a differing info subblock as equal, and
`project diff-text` normalizes titles and `//` comments away.

"Generate source" silently skips every block compiled from SCL, in the offline
program and in the upload alike: the language flag is part of the block header
and survives the download to the CPU. A text export (ALL.AWL) therefore holds
only STL/LAD/FBD blocks, DBs, OBs and (offline only) UDTs; the SCL blocks, the
ones worth recovering, are read from the project folder itself.

An offline project (the plant's own, with names and comments) is a second
`.sclb` or folder: `import --role offline` stores it beside the upload, and
`verify --reconcile`, `--names-from` and `names-from` read it (see "Offline
against upload"). Connections between PLCs are configured in NetPro and are in
no block export; the code only shows connection IDs.

The upload holds no UDTs: the compiler expands them into plain STRUCTs. A UDT only
exists in source, so restoring one never changes the compiled block; it is a
readability decision like a name. The build synthesizes UDTs from repeated identical
layouts (same field types, nesting and array bounds, initial values ignored) across
DBs, interfaces and `ARRAY OF STRUCT` elements, and from the same layout on both
sides of a parameter; each is a hypothesis, and the offline UDTs, when they exist,
are the truth to measure it against. The export's INDEX.md ("Same layouts") lists
each layout lying in two places or more and splits its places into the ones the
code passes into each other (an actual to its STRUCT formal, `SFC20`/`BLKMOV`, an
assignment of the whole STRUCT in lifted SCL), each pair with the statements that
pass it, and the ones alike in types only, which may mean something else (two
setpoint records of four REALs). A move or copy by pointer in STL is not read.

## Evidence

Evidence is not equal. Higher ranks win; conflicts between sources of similar
rank are shown, never resolved silently.

| Rank | Source                         | Gives                                     |
|------|--------------------------------|-------------------------------------------|
| 1    | upload                         | behaviour: what actually runs             |
| 2    | IO truth                       | meaning of I/Q/PIW/PQW                    |
| 3    | offline block equal to upload  | names, comments, structure as written     |
| 4    | source matching a block        | SCL text, names, comments                 |
| 5    | offline block or source that differs | name hints to be checked            |
| 6    | documents, panel projects      | equipment names, modes, sequences, alarm and screen texts |
| 7    | agent proposals                | guesses, each with its reasoning          |

Rank 4 is not built beyond what `merge` does with sources (see "Not built").

For supported OP277 ProSave flash-image backups (`.psb`), `sclbench hmi extract`
reconstructs the complete PDATA.FWX and `sclbench hmi show` recognizes the backup
by its contents. Other panel types and other ProSave formats are refused. For a
raw WinCC flexible `.hmi` project database from `HmiEs` (SQL Server data file
version 611 or 782), `sclbench hmi show FILE.hmi [--json]` reads and lists its tags (name, PLC address in the `.fwx`
reader's normal form, data type, length/array count, connection and comment), its
project languages by LCID (from `HmiProjectLanguageTable` and the language
object's own locale name; an unprovable LCID is printed as `language N`), its
bit alarms (number, class, trigger and acknowledge tag/bit with PLC address, and
default text per project language), and its text lists (name, each value/range
with text per project language), by contents rather than extension and read
only; a database of another version (not 611 or 782) or without the flexible
tables is refused with a clear reason. The reader joins active `HmiScreenTable` and
`HmiScreenItemTable` rows through `HmiBasicTable` object and parent IDs. Screen
numbers are local to DeviceNumber. The overview is number zero. Of the
internal screens numbered −1, only the named template is shown. The reader
keeps overlapping direct items separate, flags duplicate numbers and counts
unsupported and nested items in `screen_issues`. Text fields and buttons
use the localized Text and TextOff references. Numeric and symbolic fields
show the tag of a single enabled ProcessValue binding. Screen sizes are
design dimensions, so the overview strip can be smaller than the panel.

ByteBlob properties use bounded typed records. Only single-leaf LOB trees
on pages allocated to the owning table are followed. An unsupported shape
or property leaves the affected size, caption or binding unresolved.
Low and high tag bounds use constant references to `HmiConstValueTable`.
JSON `limits` preserves decimal text and the active tag index. Unresolved
bounds have null values and a reason, absent bounds have neither a value
nor a reason. Project events, recipes, intermediate limits, button on-state
text and widget text-list links are still unread. Siemens system message texts are
counted only, analog and controller alarms are counted and named as not read when
present, and user administration is never read. `sclbench hmi add PLANT.sclb
FILE.hmi` keeps the whole `.hmi` file byte for byte as an original of kind
`hmi-project` (schema stays 11), its user administration included (it may hold
passwords; sclbench never reads or shows that part, so share the `.sclb`
accordingly); `hmi-panel` remains FWX-only. Names are unique over both HMI
kinds inside the write transaction: `--replace` replaces only the same kind,
the other kind is refused with `--name` as the way out, and two rows of one
name found when reading are an error naming both rows, never one picked. Every
file of a batch is parsed before anything is written, so a bad last file keeps
nothing. The kind is recognised by contents, not extension. The receipt (text
and JSON) and `hmi list` (text and JSON) give the format, size, SHA-256 and for
a `.hmi` its counts of tags, tags with comments, alarms, text lists, not
understood rows and warnings; `hmi list` shows both kinds with format. `hmi show
PLANT.sclb --panel NAME` shows a kept `.hmi` exactly as the file itself (the
same JSON) and status and the HTML report count it as `hmi-project` with its
tags, alarms and text lists, never `unknown device` or `0 connections`. Reading
names or one panel loads no other blob. `export` and `context` use a kept
`.hmi` through the one address matcher as a `.fwx`: a `.hmi` gives typed tag
and alarm observations, keeping each connection's GUID with a fixed per-panel
index over the ids in use (equal labels are shown apart and every line names
its own connection), quoting a tag comment as rank 6 evidence with its tag,
connection and address, counting a comment repeated on several distinct
addresses, and never giving a word's comment to its bits. Where `.fwx` and
`.hmi` both give an address with another tag name, type or alarm text, both
stay quoted under their own names and each line says they differ, without a
claim about which is newer or runs. `export` writes `hmi/NAME.md` with
connections, evidence by DB and address and M/I/Q, alarms with trigger and
acknowledge and texts per language, named text lists apart (no guessed tag
link), tags not understood with reason, warnings and `screens: not read`
(never `0 screens`), and DB files point to it as for a `.fwx`; quoted text
(comments, names and texts) is escaped so a line break or Markdown sign makes
no new row or heading. `context ... --only hmi` (text and JSON) shows the same
evidence at the addresses used, with the tag's comment quoted; its limit stays
20 and says how many hits were left out, including how many of those carry a
difference. `propose` reads a kept `.hmi` through the same checks as a `.fwx` and
shows each tag's comment beside its line (never proposing a name or comment
from it), its `.hmi` reason naming panel, format, tag, address, connection and
the first 12 hex digits of the kept file's SHA-256 (a `.fwx` reason keeps its
old text and gains the SHA-256 prefix); `dump` and `extract` still
name a kept `.hmi` as kept and not used by that command, while FWX panels
beside it continue as before. The
extractor infers the file chain from ascending live clusters starting at
the directory entry, skipping absent cluster numbers. It checks section
bounds and screen checksums and requires zero skipped records. The exported
file includes user administration as opaque data.

`sclbench hmi diff A B [--json] [--all]` compares two files (each a WinCC
flexible `.hmi` project database, a PDATA.FWX `.fwx` or a supported OP277
ProSave `.psb` backup, recognised by contents as `hmi show` does), read only,
writing nothing and needing no `.sclb`. Both formats are brought into one small
common model first, then one comparison runs for every pair of formats. The
first lines name both files with their format and how many tags they share
(`179 of 190 / 181 tags in both`), saying that they look like different projects
when fewer than half of the smaller tag set is common. Tags are paired by exact
name; the rest are paired by address and type (plus connection where both know
it) only when each side has exactly one candidate, shown as `renamed` and
counted as a difference. The rest are `only in A` or `only in B`, or `address
differs`, `type differs`, `connection differs`; internal panel tags (no PLC
address, such as `Screen Number`) are marked `internal`, listed apart, and not
counted as differences when only the panel backup has them. Alarms are paired
by number in order (two alarms of one number on one side pair in order; what is
left over is only in A or only in B): only in A/B, trigger bit, acknowledge bit
and text per language; an alarm bit's connection is compared when both sides
know it (a side that gives no connection is no difference), and a text that
differs only in spaces is counted apart as `spaces only` and still counts as a
difference. Text lists are paired by their entries (ranges and texts); every
entry of a repeated range is kept and compared by count and texts: equal
entries are the same list, the single best near match is shown as `probably
NAME` with its differing entries only when it is unique on both sides (a named
list already taken by another list's near match is not claimed again), and for
two unnamed sides as `probably the same list`; the rest are `not paired` (no
name is claimed) and are counted as a difference, as are `probably` near
matches, for every pair of formats. An unnamed list may appear several times
in a backup (one per use). In a `.hmi` project against a panel, lists only the
project has are reported as `only in the project (a panel holds only the lists
its screens use)` and do not count as a difference; when a project list was
compiled more than once the same count is annotated `N project lists compiled
more than once` so the numbers add up. Languages and connection names (with
connection parameters only when both sides hold them) are compared. For two
panels, screens are paired by number then name and compare size, widget count
and, for widgets paired by content or position, position, caption, tag and
text list (a moved but otherwise equal widget is one position row); limits are
paired by content (tag, address, range, type and access level), equal content
is the same wherever it stands, the remaining limits of one tag pair in order
as `differs`, and limits of different tags never pair; events (global and per
screen) are paired by key/widget and trigger with duplicates in order, one row
per difference naming the screen or global, the key and old -> new action with
screen and tag names, never internal indexes, so a reordered file with the same
meaning has no difference; actions met in paired bindings whose record content
is not read (`Other` sections, skipped password sections, recipe transfer,
`MessageWindow` and `UpdateArea` records) also make one `not compared yet` row
`the content of N event actions (sections, sorted)`, per-side when the counts
differ, with password sections named only; record indexes are not compared;
recipes are compared too. What a format does not hold (comments, alarm classes,
text list types/ranges in a `.hmi`; for a project against a panel screens,
events, limits and recipes; for two projects these four on both sides;
pictures, dynamic links, area pointers, system areas, LED assignments,
connection parameters, tag cycle times and scaling, tag access levels in a
panel) is said once as `not compared: ... (only in A|B)` or, when both sides
lack it, as `not compared yet: ...`. Each JSON `not_compared` row also carries
its stable `sections` machine keys beside the English text. When nothing
compared differs, the text ends with one line `no difference in what was
compared; not compared: ...` naming everything not compared, whatever the
reason. Rows the reader did not understand are listed as
`not understood`, with their reason and number, and never count as equal or
different. Text output prints counts per section first, then rows, cutting a
section to 20 rows with `and N more (--all)`; JSON is always complete. Exit 0
only when everything compared is equal; 1 when anything compared differs
(including renamed tags, `probably` near matches, `not paired` lists, `spaces
only` text differences and only-in rows) or an input cannot be read (like the
other compare commands); 2 on parse diagnostics.

Panel projects (WinCC flexible `PDATA.FWX`, `sclbench hmi add`) are evidence of
rank 6 like documents: their tags, alarm texts, text lists (value to text), screen
captions and nearby labels (the label is explicitly a guess), and LED assignments
are joined to the program by PLC address and matched by byte range against the DB
layouts — an exact member, a bit inside a 2 or 4 byte integer, WORD or DWORD member
(numbered big-endian), a member inside a wider tag, a tag inside a wider member, a
partial overlap, an address in no block of the program (counted and listed, as it
may belong to another CPU's panel), or a DB whose layout is unreadable (said apart
from no block). Text-list values are ordered numerically and shown as `value 2` or
`values 2..5`. The export writes `hmi/PANEL.md` per panel and points to it
from each DB with panel evidence; `context --only hmi` shows the evidence at the
addresses a block or symbol uses, capped with the number left out. When a panel has
more than one PLC connection every line names its connection and none is assumed to
be this CPU. The whole file is kept, its user administration included; sclbench
never reads or shows that part.
`hmi add` accepts a supported OP277 ProSave `.psb` backup by content and stores only its extracted, checked PDATA.FWX, recording the backup's path as its origin; it also keeps a WinCC flexible `.hmi` project database whole as `hmi-project`; `--json` reports kept/replaced, name, format, SHA-256, device or project counts and the notice (the text output stays). s7daemon's quick window has the page `E Project evidence`: its first line says what is kept (HMI panels and project databases, IO lists, documents) and the `.sclb` by name, the panels and project databases are listed from `hmi list --json` (a project line shows its tags and no connections) and the IO lists (`kind` `io-list`) and documents from `status --json`; `A` picks one or several backups or project databases (`*.psb;*.fwx;*.hmi`, the panel name from the file stem or, for `PDATA.FWX`, its folder) and runs one `hmi add` per file so one bad file does not stop the others (a kept name is reported, not replaced); `I` picks one or several IO lists (`*.xlsx;*.csv;*.sdf;*.asc`) and runs one `io import --json` per file, showing its row and count summary (a refusal shows its first errors and count as a warning, repeated imports report what is already there); `D` picks one or several text files (`*.txt;*.md;*.csv;*.log;*.sdf;*.asc`) and runs one `docs … add --json` per file, a kept or already-kept document a plain line and a refusal a warning without stopping the others; `O` picks one offline project (`.sclb`, or `.s7p` whose folder is passed) and runs `names-from --json`, showing the proposed, already, refused and unread counts, only proposing names and never accepting them; after any change it refreshes `sclbench export` (a failure is said, what was kept stays kept) and a panel add says once that the whole panel file or `.hmi` project database is kept, user administration included (which may hold passwords, so share the `.sclb` accordingly); `C` copies one English text for an agent restoring the plant with the `.sclb`, export folder, `sclbench export`, `context … --only hmi`, `hmi propose --dry-run` (paths quoted for spaces), and that names are proposed, not accepted; the page shows at most 8 of each kind (panels, IO lists, documents, panel results, other results) then `and N more`, warnings before plain lines when cut so a refusal is never hidden behind a success. The last operation and its result are kept per project folder across shows and refreshes, a second start is refused with its reason, and while `N` imports the STEP 7/sync rows wait and Enter on its confirmation checks again. Without a `.sclb`, `A`, `I`, `D`, `O` and `C` are greyed `no .sclb linked`; `N Create .sclb for this project` asks first (Enter/Esc), imports into a fresh temporary file beside the target, puts it in place only while the target is still absent (never deleting a file that appeared meanwhile), runs only while no run goes and the Manager shows no dialog, writes `sclb =` through the Settings code, never overwrites an existing file (an existing `.sclb` of this project is offered to link after `status --json --paths` checks it, another project's is refused), and leaves neither a half-made `.sclb` nor a link on failure, removing only its own file and SQLite sidecars; without a sync folder (no git branch yet) it is greyed `2 creates it`. Classic menu/pipe rows that are only quick-window pages are greyed with that reason and `choose --dry-run` refuses likewise; the classic menu also lists `U Compare with upload…`, shows `&0  More` with its mnemonic, and puts a greyed row's reason into the Win32 menu text (`&U  Compare with upload… — wait: busy`). A failed run's notification gives the source and first compile error (`fc100: line 1: …`, cut at the end when long), and the quick window keeps that line for the same project on the next show until the next run or Esc on it, Enter/click opening the report; the Commit message prompt drops the line of the last run. A cancel during the import is remembered: the import finishes, its ledger stays, the run stops before verify with `end: cancelled`, `ok` false and `written into <copy>, not compared: cancelled by the user`.

`sclbench hmi propose PLANT.sclb` turns a panel's tags into proposals of source `hmi` for
the thing at the tag's address: a DB member at an exact match (same byte range and type
width) or an M/I/Q symbol of the same address and width. A tag named like an address in
disguise or a default name (`Tag_12`) is no evidence; a tag inside a wider member, a
wider tag, an overlap or a bit in a word is skipped with its reason. Names pass the
program's existing checks, the original spelling stays in the reason beside the panel,
tag, address, connection (the connection is always named for a `.hmi` project
database), and the SHA-256 prefix (a `.hmi` reason also names its format), and
nothing
is accepted. A kept `.hmi` project database goes through the same checks: tags not
understood and tags without a resolved connection are skipped with the reason,
and a tag's comment is shown beside its line in text and JSON, never proposed as a
name or a comment. Two tags naming one target differently, one
name for two targets in a scope, an existing accepted, symbol-table or original name,
and several PLC connections without `--connection N` make no proposal and are listed as
conflicts with both sides; a second run stores no second copy, and a rejected or
withdrawn proposal stays refused while the store remembers it. A waiting proposal of
another source (or another panel) under a different meaningful name also makes no
proposal (`other-proposal`, both sides listed); when every waiting name is itself not
meaningful the panel's name is proposed.

### Offline against upload

Every block is compared after names are reduced to positional ones, the way an
upload shows them:

| Result                                   | Action                                         |
|------------------------------------------|------------------------------------------------|
| code equal                               | offline is the truth, names carry over 1:1     |
| DB structure equal, values differ        | structure and names from offline, current values from upload (setpoints, recipes) |
| interface equal, code differs            | `names-from`'s case: interface matches, logic from upload, offline names as hints |
| code differs                             | interface and logic differ: logic from upload, offline names as hints |
| only in upload                           | recovery: lifter, then agent                   |
| only in offline                          | not loaded: noise or unfinished work, flagged  |

`sclbench verify OFFLINE UPLOAD --reconcile` reads a pair in this role (a flag,
not a subcommand: the arguments and the comparison engine are those of the
rebuild check, only the classes and the exit code differ). Classes: code equal,
"interface equal, code differs" (JSON `interface_equal`; the class `names-from`
reports in the same words: the interface matches, the code does not), "code
differs" (interface and code differ), DB equal, DB actual values (structure
equal, live values differ: listed, not a failure), DB layout differs, only
offline, only upload, and UDTs only offline as a count of their own (a PLC
holds none). An upload block folder with no
blocks is an error (exit 1): its comparison would be only-offline rows and look clean.
Exit 1 only for the two "code differs" classes, DB layout differs,
only upload and an empty upload. A renumber hint joins a code block only on one
side, or one whose same-number pair is code-different, to a block of the same
kind and code (same local data length, nonempty code) on the other side under
another number, when no other code block of that kind on either side (any class,
equal blocks included) has that code. It is always a hint, never a match:
classes, counters and the exit code do not change. It also says whether the
interfaces match (`same interface`, `interface differs`, `interface not read`,
names and the block's own number bytes ignored). A one-sided block keeps
`possibly renumbered: NAME, status`; a two-sided block names both sides
(`offline now at NAME, status; upload was at NAME, status`). JSON keeps
`possibly_renumbered` for one-sided blocks (null otherwise) and adds
`offline_now_at`, `offline_now_at_interface`, `upload_was_at` and
`upload_was_at_interface` (null when that side has no hint). Differing blocks
show both sides' code timestamps ("newer by date": evidence, not proof, as a
block can be compiled again unchanged). `--html FILE` writes a self-contained
report with per-class tables, side-by-side STL and changed DB values.

`sclbench online compare` reads the same pair from the CPU's side: `s7daemon-cli
online-list` lists the CPU's blocks through STEP 7's COM compare into a TSV, and
the CLI judges each block against the project's files. Classes: `equal`, `values`
(a DB whose actual values differ at the same size, the size being the only layout
evidence a listing carries), `time_only`, `differs` (`code_time`, `size`,
`step7`), `only_cpu`, `only_offline`. A DB structure changed in place keeps its
size (a UDT-based DB against the CPU's flat upload) and is a `values` too: exit 1
says a block is not equal, and only a read of the CPU block (an upload,
`project diff-text`, `verify --reconcile`) tells the two apart. `--upload
FOLDER|PROJECT[:FOLDER]|.sclb` names an upload the user has: every DB in `values`
is looked up there and classified by `verify --reconcile`'s rule (reused, not
copied): a layout that differs becomes `differs` with field `layout`, equal layout
stays `values`. The upload's age decides whether it says anything: the command
prints the upload's code time range and newest block time, and a DB the upload
lacks, or whose CPU modified time is newer than the upload's newest block (or its
own copy there), stays `values` and is marked `unchecked`; the summary counts the
`values` checked. The daemon's window counts `values` as its own group, hidden by
"Differences only" until "Show DB value differences" is ticked; a sync folder's
`s7sync.ini` may name the upload (`upload = PATH`), which row 6 passes on, and
the window header says `layout checked against upload (date)` when it did. Row 3
(STEP 7 against disk) maps a block without text in STEP 7 to its own neutral
`no source in STEP 7` group with its own counter (not `differs`); the note points to
`sclbench` (`9 Open in sclbench`) and the `GenerateSource` error with its code goes
to the log. A list row shows its status once: the second line carries only what the
group label does not already say. An empty CPU listing is `NoConnection` with what
to check (CPU or PLCSIM running, PG/PC interface), no block list and no `R`; the
`online-list` CLI fails with exit 1 and the recheck after a take is a failure; an
empty answer for a wanted subset of blocks is not a connection error.

The daemon's shared comparison window shows an upload pair as a third origin
(`Origin::Upload`): row `U Compare with upload…` in the quick window runs
`sclbench verify OFFLINE UPLOAD --reconcile --json` in a background thread (no
COM, no CPU) and maps the reconcile classes onto the same `Report` model
(`code_equal`/`db_equal` equal, `interface_equal`/`code_differs`/`db_layout_differs` differs with
their fields, `db_values_only` the values group, `only_upload` only upload,
`only_offline` only offline, `udt_only_offline` only a header count). The upload
project folder is chosen once (`.s7p`; its folder is saved as `upload = PATH` in
the sync folder's `s7sync.ini`); `U` then compares at once, `Shift+U` or the
window's `Change…` picks another. `Show difference` reads both sides straight
from their folders with `sclbench project diff-text` (no scratch copy), and
`R Take from upload` reuses `online_restore`: the upload tree is copied into a
fresh marked scratch copy (`sclbench-scratch.txt`, never written and
never passed to COM itself), then the project write, merged DB source,
positional mark, source update, sync/`.sclb` and stamps are the CPU take's.

`sclbench import --step7 OFFLINE PLANT.sclb --role offline` stores the offline
project alongside the upload (`step7-offline`, replaceable with `--replace`).
`sclbench merge status|set|unset|report` records per-block merge decisions
(`offline`, `upload`, `merged-db`, `drop`) in `merge_decision`, enforcing the
class rules and the FB/instance-DB coupling, and marks a decision `stale` when
either project is imported again with changed block hashes or the block's class
no longer allows the choice. `merge build` writes STEP 7 import sources
(`order.txt`, `.scl`, `.awl`, `Symbols.sdf`) relative to a copy of the offline
project, with the verbs `copy-other`, `generate-other` and `drop` for blocks
taken from the upload or removed; `merge status` and `merge build` refuse a kept
block that uses a dropped one, or one taken from the other side whose interface
differs (calls and DBs as decoded from MC7); they list the conflicting blocks and
the choices to make, without changing decisions automatically (no cascade), so
resolve them with `merge set` (`offline`, `upload`, `drop`) and run `merge build`
again. There is no separate `merge plan`; `merge status` shows the classes,
conflicts and decisions and `merge build` checks them. The sources compile in the merged
project, not in the upload: the upload's blocks are lifted under the offline
project's names wherever the interfaces are equal (as `--names-from`), with the
offline UDTs and the merged symbol table (offline rows give each symbol's name
and comment; the type of a block's symbol follows the upload block: `DB n` for a
global DB, `FB n`/`SFB n` for an instance DB, `UDT n` for a DB of a UDT, and the
block kind and number for FB, FC, SFC, SFB, OB, UDT and VAT; a symbol whose block
the upload lacks keeps the offline table's type); an instance DB marked `merged-db` whose FB
is taken from the upload follows its FB; `generate-other` covers, besides what a
source names, the FBs a generated FB holds as multi-instances.

The merged project is made in STEP 7 from a copy of the offline project:
`sclbench vm import --original OFFLINE --other UPLOAD --build OUT --fetch MERGED`.
`--other` is required by a merged build and refused by any other, checked on the
host. The upload project is only read: `copy-other` blocks are copied from it
before anything compiles (an instance DB after its FB), `generate-other` blocks
are compiled from their generated sources and put back from the upload at the
end, `drop` blocks are removed after every compile, and a failed source's block
comes back from the side the build took it from. `merge verify PLANT.sclb MERGED`
puts together the project the decisions describe, compares it with the fetched
one by `verify`'s comparer and prints one line per block (`equal`, `differs
FIELDS`, `missing`, `unexpected`, `restored after a failed compile`); exit 1 on
any that is not equal. It reads the failed blocks of the import the same way
`verify` does (the mark in the merged project, `import.json` in or beside it, or
`--import-result FILE`): a block put back from the original after a failed
source is `restored after a failed compile`, not equal.

`--names-from FOLDER|PROJECT[:FOLDER]` (on `project stl`, `project lift` and
`project verify`) is the other use of an offline project: a block of an upload
that keeps no declaration text takes the names of the offline block of the same
kind and number whose interface matches (equal records, or equal decoded layout
under the pad and DB encoding rules `verify` uses). FOLDER is a block folder of
the same project, PROJECT another project's folder or `.sclb` (`STORE:FOLDER`
addresses the offline project a `.sclb` keeps beside its upload). A block whose
code differs gets the names too, as they refer to the interface. An offline
block compiled from SCL exports as STL with names, so the lifter gives named SCL
even when the SCL source is lost. The command `names-from` turns the same match
into proposals (see "Command line"); its `--layout` flag matches a DB's
members by offset, bit, size, type and shape instead, for a DB whose layout
replaced the project's structure (a take from the CPU) and whose older names
survive only in the backup project, its UDT members and comments included.
`names-from` accepts several OFFLINE projects: each runs the same match on its
own (its own selection, UDTs and symbol table), and one donor gives a block all
its names, never mixing two donors inside a block: Exact > Moved >
InterfaceOnly, and the earlier donor in the command wins a tie. Only a donor
that gave the block at least one name takes part. An instance DB follows the
donor chosen for its FB when that donor named the DB, whatever the DB's own
class; otherwise the class rule decides. Symbols choose each address separately,
first donor first after its own filters (moved pair ends, `--with-io`), except
that a symbol naming a block follows the block's chosen donor when that donor
names the block too. Another equal-class donor's different name for a variable
is shown as an `also` line and JSON `alternatives`; a weaker class donor's name
is not shown. The `why`, pair and block lines carry the label of the donor that
gave the name. The same donor twice (same resolved path and folder) and
`--layout` with more than one donor are refused before any write; a donor that
does not open refuses the whole command. A reversed repeat does not replace
waiting proposals. `project stl|lift|verify --names-from` is repeatable and
uses the same per-block donor rule (`several::choose_block_donors`: Exact >
Moved > InterfaceOnly, earlier donor on a tie, an instance DB follows its FB's
donor when that donor also matches it), refusing duplicate or unreadable donors.
The blocks are read with one map of UDTs (the target's own, then the donors' in
order), so a donor whose text of a block reaches a UDT number that an earlier
donor declares otherwise does not name that block, and stderr says so: give the
strongest donor first. An instance DB of an FB named from a moved pair takes no
donor's text, only its FB's names. With one donor nothing changes.

### Source pairs

The most valuable material is an SCL source together with the STL compiled from
it, both with real names. Names do not change the compiled code: the SCL compiler
addresses locals by interface position and globals by address, so nothing in the
core keys on names; names are a layer. Normalizing a named block the way an upload
looks (positional names, absolute addresses, no comments) must give the upload
text exactly, DB values aside. A pair tests the lifter and is the naming benchmark
(the real names are the expected answers). Compiled code also depends on the SCL
compiler version and options (object code optimization, array bound checks, OK
flag, debug info); builds write the options the code shows into each generated
source. Pairs from real projects stay outside the repository with their names.

### Asked for at intake

Right after an upload is opened, sclbench asks the user for two things a
reverse run cannot recover from the bytes:

- **The IO table to fill.** `io template` writes every I/Q/PI/PQ address the
  code uses, one row each, with `Tag`, `Description`, `Device` and `Sheet`
  empty for the user, `Type` filled from the width (`BOOL`, `BYTE`, `WORD`,
  `DWORD`; a type of the same width such as `INT` or `REAL` may be written),
  and reference columns (`Symbol now`, `Comment now`, `Used in`). By extension
  `.xlsx` writes a workbook: one `IO` sheet, header bold and frozen, widths,
  the six fill columns formatted as text down the column (column style), the
  reference columns greyed, and a Type data-validation list by each row's
  width; other extensions write the CSV below. The header is exact:
  `Address ; Tag ; Type ; Description ; Device ; Sheet`, then the reference
  columns all or from the right; in CSV `;`, `,` and TAB are told by the exact
  header, in `.xlsx` the only sheet or the sheet named `IO` is read. The user fills it from wiring diagrams, the panel builder's IO
  list or the plant itself and gives it back with `io import`: a row left with
  neither `Tag` nor `Description` is counted blank and is no entry anywhere
  (not in `--missing`, check, status, context or export), an address the
  program does not use is kept as spare, and `io template --missing` writes
  only the addresses no readable list describes yet. Every error is listed (`row 47:
  ...`: unreadable or impossible address, an address twice, a type of another
  width or unknown, text in Device or Sheet only, more cells than columns) and
  nothing is written; `--json` gives the list as `{row, column, reason}`. The
  file is CSV with `;`, a UTF-8 BOM, CRLF line ends and a field quoted when it
  holds the separator, so Excel opens it with Cyrillic and umlauts intact.
  `Device` and `Sheet` are quoted in a proposal's reason and in `context`. A
  kept list from an earlier version is listed as `earlier format, not read;
  import it again from the template`, its earlier names stay proposed, and it
  never stops status, export or check.
- **Manuals and descriptions as text.** `docs PLANT.sclb add FILE...` keeps
  plant descriptions, operator manuals, function descriptions and alarm lists
  as originals. Text only: a PDF or Word file is refused with the way to get
  text (Word: Save As plain text; PDF: copy the text, or `pdftotext`). `export`
  writes them as `docs/` of the agent's folder, INDEX.md names them, and the
  `--agent` prompt tells the model to search them for equipment names, modes and
  sequences (evidence rank 6: a name from a document says which file and line in
  its why).

`evidence PLANT.sclb [--json]` is the read-only summary of all of it
(`crates/cli/src/report/evidence/`), which the Guide and s7daemon draw. A proposal keeps
its file only in its why, so names are counted by the why's prefix, and of two
lists called alike only the newest is compared and has names. Two sources
conflict at an address when their files have no name in common, case and signs
apart; the name in force counts as a source (of a DB member only an accepted
name, compared with a panel's tag that has exactly its address; the tag may carry
the member's structure in front: `Pump1_Speed` for `Speed`), a tag called by its
address names nothing, one file never conflicts with
itself, and a panel with several PLC connections is not compared, as which CPU a
tag means is not known. A missing kind of evidence is no error: exit code 0.

`status` lists both as a `next` line while they are missing (no IO list
imported; no documents), until a list or a document is kept.

## System block interfaces

The interfaces of STEP 7's own SFCs and SFBs (names, sections and types of their
declarations) name the members of an upload's system-block stubs and the formals
of a system block a program lacks. The text is not in the repository. The decoder
in `crates/mc7` does no I/O: `crates/mc7/src/data/sysif.rs` keeps the table once,
either the one embedded at build time from `crates/mc7/src/sysif.txt` (a build
with it behaves as before) or one installed once from outside before the first
decode, so a decode cannot change in the middle of a run.

`sclbench` selects and installs the table at startup, before any decode;
`sclbench-gui` calls the same function. Built in wins, else the table kept in the
user's cache (`sysif.txt` with `sysif.meta`, its mark naming the library and a
fingerprint of that folder), else empty. A kept table that is not a table, no
longer matches its mark, or whose library folder changed is ignored as broken or
stale. On Windows without a usable kept table, the program finds the Standard
Library in the STEP 7 installation (the value `Path` of
`HKLM\SOFTWARE\WOW6432Node\Siemens\AUTSW\STEP7`, else `step7_dir` in `vm.toml`,
else the default install folder; libraries are `S7LIBS\*\*.s7l`), makes the table once
from it (reading the library only, never writing there and using no COM), and
keeps it in the cache with its mark. `sclbench sysif build STDLIB [--out FILE]`
does the same by hand on any platform from a STEP 7 Standard Library folder or a
copied one; `sclbench sysif status` says which table is in use. A missing or
unreadable library is not an error: the program continues without the table and
prints one short line saying what is lost and what to do.

The generator is a Rust port of `tools/gen_sysif.py` over the existing project
reader (`crates/cli/src/project/stl/sysif.rs`): it renders the SFCs and SFBs of the library's
folders with `project stl` as the script did, keeps the first folder's text on a
difference and reports the conflict (exit 1), and writes the same text byte for
byte (SFCs first, then SFBs, by number, with the script's header). The old Python
script stays as the reference and its test in CI.

## Project model

The project is one SQLite file, `<name>.sclb`, and the source of truth.

- The **originals** (upload, offline export, sources, symbol tables, IO lists,
  documents, each with its encoding) are stored once and never changed. An
  original is a file set: a STEP 7 project folder is kept whole, every file by
  its path relative to the folder, and the readers parse the stored copy exactly
  as the folder, so a better reader later reads more out of the same bytes. What
  is derived from the originals by rules (decoded STL, lifted SCL) is not
  stored; it is computed again by the version at hand. Every command that takes
  a STEP 7 project folder also takes a `.sclb`.
- Everything learned or decided later is a **layer** over them: names, comments,
  symbol types, merge decisions, edits. Each row records where it came from
  (`io-truth`, `offline`, `user`, `agent`, `llm`, `rules@<version>`) and its
  status (`proposed`, `accepted`, `rejected`; `replaced` for a name accepted
  until another was, `withdrawn` for a proposal its author took back
  undecided, alone or for a newer one it then names). Every change is kept in a
  history table.
- A block is identified by program, type and number; a variable by its block
  and interface position or by its address; names are a layer. The name layer
  keys a variable by block folder, block and positional name (`STAT3`, `IN0`:
  the name STEP 7 gives it without a declaration text). An accepted name renames
  the declaration and every access in the decoded STL and the lifted SCL, of the
  block and of its callers; the logic and the originals stay as they are. A
  member of a STRUCT (or of an ARRAY OF STRUCT element) is keyed by its
  positional path without indices (`STAT2.STAT17.STAT18`) and named by its leaf
  alone; a member name is unique among its siblings. An FB's instance DBs show
  its variables and members under the layer's names too.
- The program's symbols are variables of the block `SYMBOLS` in the same layer,
  keyed by the address as the symbol table spells it (`M 10.3`, `PIW 256`,
  `FB 315`, `DB 15`): every I/Q/M/PI/PQ address, timer, counter and FC/FB/DB the
  code uses or the table names, and any such address an agent names from the
  wiring before a block uses it. An accepted name stands in place of the
  table's in the STL; in lifted SCL it stands quoted in place of the address
  (`"pump_on" := TRUE`, `"Conveyor"."ConveyorData"(..)`). `project lift` and
  the view put only the layer's names into lifted SCL; a build puts the table's
  own names in too where the layer gives none, as it compiles with the table
  imported. A name that reads as an address (`M10`, `t1`, `DB5`) is refused for
  any variable: an SCL source naming a variable so compiles to no block.
- The generated sources start with the compiler options the code shows as a
  pragma (`{Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='n';
  Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='n'}`; the defaults of the
  oracle rounds where the code shows none), so the end product compiles back to
  the same code. The user cannot record a choice of options yet.

## Recovery

The lifter (`crates/lift`) turns the decoded STL of an FC or FB compiled from
S7-SCL back into SCL: the compiler's idioms (loops, CASE, ENO and OK handling,
array and STRUCT access) are recognized from the code, not from names. A block
that does not lift is carried over as the project holds it. Variables keep the
positional names STEP 7 gives an upload (`IN0`, `STAT3`, `TEMP5`, a STRUCT member
by its path, `STAT8[0].STAT9`) until the name layer gives them a name; the same
holds for DB members. Names come from `names-from`, an IO list, an agent's
proposals or `sclbench name`, each decided by the user; the logic never changes
with a name. Recovery of a block is proven by the closure (`build`, `verify`).

## Build

`build` writes the import sources of the recovered project for STEP 7.

- One source per block: every FC and FB that lifts as its lifted
  SCL after the compiler options line, every DB and UDT as the view's `Blocks/`
  shows it, `Symbols.sdf` (to import before the sources: SCL compiles a quoted
  symbol only from the program's table) and `order.txt`: `BLOCK<TAB>FILE`,
  `BLOCK<TAB>copy` for a block taken over as the project holds it (STL, LAD, FBD,
  an OB, a system block, an SCL block the lifter refuses, or a folder UDT proven
  unchanged against the original declaration with no edit, no layer name and only
  unchanged nested UDTs). Leaving unchanged UDTs as `copy` preserves their
  original interface time stamps instead of causing spurious conflicts with copied
  callers; an unchanged UDT stays editable through `sclbench edit` (with
  or without `--build`), and editing it or naming it in the layer turns it and its
  dependent UDTs back into compiled `.awl` sources. With
  `build --stl-sources`, a plain STL FC or FB is instead an `.awl` source with
  its block line and return type, stored titles and comments, header fields and
  attributes, declarations and statements with the name layer's names, and
  `;`-terminated statements; its `order.txt` line is a source. A non-plain one
  (OB, LAD, FBD, `KNOW_HOW_PROTECT`, `STANDARD`, unknown instruction, missing
  or undecoded declarations, or a call still holding a raw `{ ... }` parameter
  list) stays `copy` with the reason. Without the flag none of this changes a
  build. An SFC call folds to `CALL SFC n (name := ...)` only when its
  descriptors match the complete ordered interface: the project's interface,
  the hand-written system table (including the implicit result of SFC 21/22
  and the result-only SFC 41/42/64), or the Standard Library declaration text.
  The staging frame (`BLD 7`, local result copy, `BLD 8`), an AR2 save/restore
  around the call, and a result staged through a local are ordinary frame
  shapes and fold the same way. An interface that stays unknown (SFC 131..134
  are not in the Standard Library table) leaves the raw text, and no text with
  a raw parameter list is ever written as an STL source. The build item of each STL source carries
  `source=<hash>` of its AWL text (the note `PLC file.awl source=H1`); an
  import or verify item for the block belongs to the source hash of the last
  build before it, and the next `build --stl-sources` writes the block as a
  `copy` with the reason when that same source text's last result was an
  import `failed` (or `put-back`, or a verify `restored after a failed
  compile`) or a verify `differs`. An import `compiled` clears only such an
  import failure, not a verify difference; import `kept`, verify `missing` /
  `extra` and unknown outcomes change nothing, and only verify `equal` or
  `unreachable BE` clear everything. A changed name or another writer gives
  another source text (another hash) and is tried again; an equal or
  unreachable-BE result leaves it a source. `build --retry-stl-sources`
  (with `--stl-sources`, or `chain run --retry-stl-sources`) ignores the
  ledger's results for that build. Failure and difference are stored apart
  (`build/feedback.rs`), the reason carries the run's ID and date, and the
  report ends with `retry` lines counting the ledger's copies by cause.
  `BLOCK<TAB>generate` for a copied FC or FB a source needs declared and the
  project keeps without its declaration subblock, or whose original the user
  keeps and SCL names (compiled from STEP 7's generated source first,
  `decl/BLOCK.txt` its declarations as decoded for a know-how protected one,
  put back as the original after the inputs; its instance DB ends in
  `<TAB>original`), `SFCn<TAB>library` for an SFC or SFB the folder lacks. An `<TAB>original` line compiles its source and then puts the original
  project's block back (`--original`; for `build --patch` and the daemon write,
  the user's original or the `.sclb` original laid out). That put-back replaces
  what the source compiled, and where the two differ (actual or initial DB
  values) it replaces the source's values too: it does not refuse. The import
  says one line per such block in `import.log`, `import.json` and the run ledger
  (`BLOCK original put back; differs from what the source gave`), and `merge
  verify` puts the same note on the block when its comparison finds it equal.
  The order puts a block after every block its text names (callee before
  caller, UDT before its users, FB before its instance DBs); a cycle is broken and
  told when a source would compile before a block it names.
- A build makes one `Selection` for its program, passed by reference to the
  text, source, DB-check and name phases (not cached on `ProgramView`: the
  selection borrows the view's blocks, UDTs, symbols and names and carries
  per-build decode caches). Each STL source of an FC or FB is rendered once in
  the build and its result shared by the block's source, `of_copied_fb` and
  `copied_reason`; a lifted block's text need not be rendered again. A DB's
  value paths are looked up in the declared names with a hash set (after a
  prefix bound by the number of values), so checking a large array or
  multi-instance DB does not scan every expanded member for every value. The
  build output is unchanged by a byte.
- A word the table and the layer do not type, whose every constant store in SCL
  code is of one type a word's row gives (`L 50; T MW 270`), gets that type in
  `Symbols.sdf` (report line `typed`), because S7-SCL stores a constant into an
  absolute word as a WORD and only a typed row makes it `L 50`.
- A DB source's declaration and `BEGIN` values use one name map. A global DB's
  values take the names of the declaration the source writes; an instance DB's
  take the FB declaration and a UDT-typed DB's the UDT declaration as the TARGET
  project holds them (lifted under the layer's names, or copied raw from either
  side). Before writing a DB source every `BEGIN` path is checked against that
  declaration: one path missing and the source is not written, the block is
  copied and the build names the missing paths. A global DB whose original has
  no declaration, or a declaration that does not decode, is not guessed at:
  STEP 7 rejects both `BEGIN` straight after the header and an empty `STRUCT`,
  so the block is copied with the reason. A DB taken from one side typed by a
  UDT taken from the other whose layout differs from the DB is a merge conflict
  (`merge status`, `merge build`), not a source that silently fails in STEP 7.
  A DB whose kind or origin differs between the sides (a global DB from the
  upload against an offline instance DB, a UDT-typed DB against a STRUCT, an
  instance DB of another FB or SFB) cannot replace the offline block under the
  same number: the import compiles before its drops, so the removal cannot come
  first and `merge status` / `merge build` report `DB kind differs: ...` as a
  conflict; keeping the offline block resolves it.
- Every block a build copies has one `copy` report line with the reason that
  decided it: the lifter's own refusal (its reason named), the block's editor
  when it is not SCL (STL, LAD, FBD), a DB another package made, an instance
  DB of a copied FB, DB values no source gives, or a block the build writes no
  source for; `merge build` names copy/copy-other blocks the same way
  (including the offline choice or why the upload's source cannot be used).
  The end of the report is `copy-summary` with the count by reason.
- An all-zero DATE_AND_TIME has no legal STEP 7 literal that writes its bytes
  (`DT#00-0-0-0:0:0.000` is refused), and an instance DB's IN_OUT pointer
  bytes are written by the CPU at each call. No source gives either back: the
  build copies a DB holding one, with the reason `DB values not reproducible:
  <member> (zero DT, ...)` or `<member> (in-out pointer, ...)`, and the decoded
  text still prints `DT#90-1-1-0:0:0.000`; `verify` reports the same as a note on
  an equal DB naming the member and why rather than a value difference. An
  instance DB's ANY runtime pointer whose bytes no literal gives (a block
  pointer or an area STEP 7 prints no literal for) is copied the same way, with
  `<member> (ANY runtime pointer, no source literal gives its bytes)`. The
  same check confirmed that DATE (`D#1990-1-1`), TOD (`TOD#0:0:0.000`) and
  S5TIME (`S5T#0MS`) zeros have legal literals, and DT values are marked inside
  STRUCT, ARRAY, UDT-typed and instance DBs alike.

### Edits (maintenance after the closure)

Once a plant runs on the rebuilt project, its owner maintains it: a comment, a
constant (a setpoint limit), a line of code, an initial value of a DB. The
change is made on the source a build writes, not on the blocks or the
originals, and kept in the `.sclb` as an **edit** (table `block_edit`).

What is guaranteed:

- An edit is the whole text of one block's source: the lifted SCL of an FC or
  FB (its `.scl`) or the source of a DB or UDT (its `.awl`), as `build` writes
  them. Only a block the build writes a source for can be edited; a copied block
  (not lifted, STL, an OB, a DB copied for its values) has no text sclbench owns
  and is refused. A block's text, not a diff: what the owner sees in the build
  folder is what is kept, and STEP 7 compiles exactly that.
- The table is append-only: each edit is a new row, the newest row of a block is
  in force, a row without text takes the block back to the generated source, and
  each also goes into `history` (`edit`, `edit-revert`). The originals and the
  name layer stay as they are.
- `build` writes the edit in force in place of the generated text, says `edit`
  per block in its report and `N of them from edits` in its summary. An edit of a
  block the build copies now, or holds no more, is not built, and the report
  says so per edit. `build --patch BASE` compiles the edit and what names it, as
  for any changed source.
- Each edit keeps the generated text it was made over (`base`). A build
  generating another text for that block (a name accepted since, a better
  lifter) builds the edit as stored and reports it as made over another
  generated text: the owner compares `edit --show-base` with `--show-generated`
  and edits again or takes it back. A name accepted after an edit does not reach
  that block's own text until then; its callers still get it.
- `sclbench take-names PLANT.sclb BLOCK --backup PATH[:FOLDER] [--folder ID]
  [--build DIR] [--sync-file FILE] [--json]` brings the older names back after a
  take from the CPU replaced a global DB's structure with positional names. The
  listing writes nothing and returns `block`, `folder`, `backup`, `text_hash`,
  `sure`, `unsure`, `left`, `members` (`var`, `old`, `old_path`, `type`, `size`,
  `byte`, `bit`, `address`, `comment`, `left`, `sure`, `reason`), `callers`,
  `first_difference` and `reason`; `text_hash` is SHA-256 over the block text in
  force and the backup's block. Backup and taken members are walked as trees by
  address, type and shape within paired parents: matches up to the first
  structural difference are `sure`, matches after it (or where a same-type
  insert/remove leaves a shift possible) are `unsure` with a reason and are not
  ticked by default. `--all-sure` or repeated `--take PATH` with `--expect HASH`
  writes the chosen listed names (never `=NEW`, never a path outside the list)
  as the block's next edit: the taken text renamed by declaration spans,
  `BEGIN` paths and comments from the backup (cp1252-unrepresentable comments are
  left out and reported), proven by an independent before/after parse (types,
  order, bounds, initial values, layout addresses, `BEGIN` address→value map),
  with the existing edit checks. Duplicate sibling names refuse; `left` counts
  members still positional whose old name is not that positional name. Other
  blocks' in-force edits and sync view sources naming positional paths
  (`DB4.STAT0`) are reported and refuse the write unless `--allow-callers`; old
  names are not a warning. With `--sync-file FILE`, whose normalized text must
  equal the text in force, the temporary file is flushed before the edit is
  stored and replaced only if still equal afterwards; a failed replace keeps the
  edit and says so plainly, and a repeated `M`/list with the sync file behind
  offers only to update it. Only global DBs are accepted: instance DBs, DBs of a
  UDT, FB, FC, OB and UDT are refused with the reason their names live elsewhere.
- Checks before an edit is kept are structural, as STEP 7 is the compiler: one
  block of the block's kind, named by number or as the generated source names
  it, its sections and statements closed, its declarations read, nothing outside
  it but blanks, `//` comments and an option line. A source STEP 7 still refuses
  fails in the import, which puts the block of the project it copied back, and
  the next edit corrects it. `(* *)` comments are read as S7-SCL reads them with
  its default "Permit nested comments"; a compiler with that setting off is
  unverified, and there is no option for it.
- The generated text (for the checks, `base`, `--show-generated`) depends on the
  whole program (UDTs the calls show, member names of a DB passed whole, cycles),
  so `edit` prepares and builds the program as `build` does; lifting one block
  alone would give another text. `--build DIR` reads it from a build of the same
  `.sclb` already written instead (its record names the `.sclb` and the same
  `--proposed`, the block's last line in `order.txt` is its own source, and the
  file still has the hash the build wrote).
- What the build derives from an FB's or UDT's declarations follows its edit: the
  stub an FB of a cycle compiles first from, the values an instance DB or a DB
  holding the UDT keeps (compared member by member through the edited
  declaration; a value whose member the edit removed or retyped is left out and
  the report says `values of P left out`). A variable the generated declarations
  do not show is kept: only a change seen leaves a value out.
- A copied block keeps the interface it was compiled with: STEP 7 takes it over
  as the project holds it, and a call to parameters laid out otherwise, or an
  access to a member moved, is wrong code with a time stamp conflict at best. So
  `build` refuses (exit 1, nothing written) when an edit changes what a copied
  block was compiled against: the parameters of an FB or FC it names (by section,
  type and order; a rename or an initial value moves nothing in MC7), the
  members of a UDT it names, the variables of an FB whose instance DB is copied,
  the layout of an FB it holds as a multi-instance, or the variables of a DB it
  names that the edit moves, where its code reads them. Appending moves nothing;
  a DB's variables move from the first one the edit lays out otherwise to the end
  of the old layout. The report names each copy with the addresses that hit and
  the variable the move starts at. `--allow-stale-callers` writes the build all
  the same, the report's `stale` lines naming each copy for the owner to change
  in STEP 7.
  How the copy's code is read is in the comments of `project/stl_members/` and
  `project/build/declared.rs`. In short: every place the copy reaches a DB is
  taken (an absolute address, a bare access through the `OPN DB`/`OPN DI` before
  it followed over jumps, an ANY by its span, what a call enters its callee with
  from the CALL frame), and the copy is stale when one falls at or past the first
  moved bit, and, conservatively, when the code does not show the byte or the DB
  (a register or memory address, a pointer taken, the DB passed whole, a DB
  opened by a computed number, an instruction not decoded).
- `edit BLOCK --from FILE --check` answers, writing nothing, what `edit --from`
  and then `build` would say of the text: refused (exit 1) when the block has no
  source to edit, when the text fails the checks above, or when it changes what
  copied blocks were compiled against (the stale rule just above). The rule is
  the build's own: the program is built without the block's edit and with the
  text (`build::Session`, prepared once), and only the copies stale with the
  text and not without it are this edit's; those of the other edits in force
  are not. The edit in force is checked as any text (`--from` keeps one without
  the check, and `build` would refuse it all the same); the generated text
  passes. Either way `--from` keeps nothing then, and a note says so.
  `--over CURRENT` (with `--check`, a DB) gives the text STEP 7 holds now: when
  the DB layout of NEW equals CURRENT's (every address, type, array bound and
  size, UDTs resolved; names, comments and initial values may differ), the copies
  stale because of this block are already stale in STEP 7, so they are no refusal
  and are listed as `already_stale` with `ok: true` (the text line says so too);
  a differing layout is refused as without `--over`, and so is one whose CURRENT is
  unreadable, of another block or without members of its own (an instance DB). FB, FC and UDT checks keep their
  behaviour; `build` and `--allow-stale-callers` are unchanged. `--json` for tools: a tool writing a
  source into STEP 7 for a `.sclb` (the SIMATIC Manager companion) asks it before
  each write and refuses the write when it refuses, so STEP 7 and the store never
  hold a source `build` would not take. The JSON also lists `generate_first`:
  the copied blocks without declaration (an upload's) a patch compiling only this
  block would compile first from STEP 7's generated source, in an order they compile
  (an FB after the FBs it holds), and `with_them`, the instance DBs put back with them
  (the same function as `build --patch`'s `generate` lines; the text form has a line
  `  generate<TAB>FB111` for each); the tool compiles them before the block and puts
  their originals back after. `--note` says where a version came from
  (`changed in STEP 7`), shown in the history.
- The working copy a build is first written into is made from the `.sclb`,
  never by copying the live folder: `project restore PLANT.sclb DIR` writes the
  STEP 7 project folder as `import` kept it, byte for byte, into a new or empty
  folder (one holding anything is refused, nothing written; a kept path leaving
  the folder is refused before the first write). That is the state the lift, the
  names and the builds were made on; the live folder may have changed since, and
  a folder open in SIMATIC Manager may be copied half written. The original
  (`imported_from`) is never a target of a write. Empty folders are not kept by
  `import`, so the copy has none; STEP 7 creates what it needs.
- `merge build` refuses a store with edits in force: an edit is made over the
  text `build` writes, under the layer's names, with the UDTs synthesized from
  the upload's calls; a merge build lifts the upload under the offline project's
  names with other UDTs, so neither the edit nor the declarations cut from it fit
  its sources. It also refuses a store with a keep in force (`merge build
  refused, nothing written: kept originals in force (...)`) until keeps have
  donor semantics: withdraw each keep first. Edits and keeps are maintenance
  after the closure, a merge comes before it: take them back (`edit --revert`,
  `keep-original ... --withdraw`) or build with `build`.
- The proof of a maintenance is a verify of the new import against the one
  before with `--expect-changed`: exactly the blocks meant to change differ. A
  comment in SCL changes no code: such a block compiles again and verifies equal,
  so it is not listed. The steps are `edit`, `build --patch`, `vm import --onto`,
  `verify --expect-changed`, `vm smoke` (docs/WORKFLOW.md); `chain run` has no
  maintenance mode. On the user's PC the same maintenance runs from the GUI's
  step 6 and the tray: the card finds the copy this `.sclb` wrote before, builds
  with `--patch` against the build its sync folder names and has s7daemon write
  `patch.txt` into it (see "Guide (GUI)" step 6). A `.sclb` linked to a sync
  folder keeps there what the tray writes as edits (`tools/s7daemon/README.md`
  "Edits kept in the `.sclb`").

How a patch finds what to compile again. A source BASE's import refused leaves
the original in the project while its text is BASE's own, so the patch compiles
it again with what names it. The import's result is looked up in one place,
`BASE/<plc>/import.json`: the import (`s7daemon-cli import-build`, the
daemon's write) writes it there, and `vm import`
(so `chain`) copies the summary it fetched back into the `--build` it imported,
unless the import stopped with an error. Only the outcome `failed` counts:
`put-back` is how a generated block and its instance DB go back by design, and
a put-back from an `original` line that differs from what the source gave also
carries `differs from what the source gave` in its note (log, `import.json` and
ledger; `merge verify` shows it too).
Without the file the report says so and the patch takes what changed; copying
the summary there by hand is enough.

A copied block that has no declaration subblock (an upload's) cannot be named by
a source that is kept: SCL calls an FC, or declares an FB as a multi-instance,
only with the declaration. The patch then compiles that block first from STEP 7's
generated source (`generate`), with the instance DBs that go back with it. What
needs it is what the kept sources name: a block, through an instance DB the FB of
that DB, and through an FB the FBs it holds, as far as they go (seen: FB113
reads DB121, the instance of FB120, which holds FB111; without FB111 generated
first STEP 7 says "Non-existent function block or missing instance declaration").
The report's first line counts them (`N generated first`). A patch in which no
source compiles and nothing is restored is refused by the daemon's write as
`patch.txt compiles nothing`.

### Keeping the original

Besides accepting a difference after a write, the user can say **keep the
original** for a lifted FC or FB. The decision lives in the `.sclb` (schema 11,
table `keep_original`) keyed by folder and block with the original's
`content_hash` and hash version, an optional reason, who (OS user) and when
(UTC), apart from `accept_decision` (schema 10). Keeping an accepted block
removes nothing: the acceptance row stays as it was, while `accept-diff` and
step 6 show the block as `original kept, not in the copy yet` and do not ask
for a decision. A keep is a decision about later writes: the written copy
still holds the recompiled block until another write puts the original there,
so a kept block that has a differing row is counted separately in `Overview`
(`kept_not_written`, text `kept not written`, JSON `kept_not_written`) and
step 6 stays yellow `needs you` with `N kept originals not written yet: write
into STEP 7 again` (undecided blocks first when there are both). A kept block
without a row (equal in the copy) stays `done`, `N originals kept`. A kept row
is not accepted or withdrawn by `accept-diff`; `keep-original ... --withdraw`
takes the keep back and leaves an acceptance intact.

The command line mirrors `accept-diff`:

```sh
sclbench keep-original PLANT.sclb BLOCK [--reason TEXT] [--folder ID] [--dry-run]
sclbench keep-original PLANT.sclb BLOCK --withdraw
sclbench keep-original list PLANT.sclb [--json]
```

It refuses, with the reason in plain words: anything but an FC or FB; a block
that is not lifted (it is copied anyway); a Siemens system block (Siemens
author or STANDARD attribute); a block with an edit in force (and `edit
--from`, `edit --check` and the s7daemon paths through them refuse a kept block
naming the withdraw command); and a lifted interface not provably the
original's, reusing `verify`'s comparison of original and written copy (only
`SSBPART` refuses; `LOCDATALEN` is the block's own local stack, not an
interface callers, instance DBs or enclosing FBs depend on; missing copy,
missing block or a restored after failure is not provable). Not provable means
refused. Keeping needs a written copy recorded in the ledger and readable, so
the interface comparison is about that copy.

In `build`, kept blocks are resolved before source selection, batches and
dependency planning and taken as copied: no lifted source of a kept block is
written anywhere, neither its own file nor inside a batch. If SCL names a kept
block it takes the existing `generate` path (`build/regenerate.rs`): compiled
from its declarations first, the original put back at the end; a kept block no
source names stays `copy`. The build report says `original kept by you` on the
copy line (or in the generate line). If the original in the `.sclb` no longer
matches the kept hash, or the keep was written by another hash version, the
build stops before writing and says so. The build record carries
`kept = ["PLC/BLOCK", ...]` when any keep is in force (omitted without keeps, so
a build without keeps stays byte for byte as before).

`build --patch BASE` uses that record. A newly kept block that BASE compiled
from source is restored by the existing `restore` line, and its callers are not
compiled again without another cause. A kept block BASE also kept is unchanged:
no restore, no compile line, no report line. A withdrawn keep compiles again
even when its source text equals BASE's. When a later patch compiles a caller
of a kept block, the patch's existing `generate` path declares the kept block
first and puts the original back after; the patch does this today for copied
blocks without declarations through `generate_first`, and the keep integration
makes the kept block part of that set. The full-build and patch paths both keep
the declarations in `decl/BLOCK.txt` and the original-put-back order (the
daemon's `generate` verb), so no new mechanism is added.

The HTML report and `status` count kept blocks briefly (a short card/list line);
`status --json` holds the count; they do not read the overview's pending count.
The GUI step 6 shows the kept row as `original kept, not in the copy yet` with
the same explanation, no Accept, and the action `Put the original back now`; a
kept block without a row stays done with `N originals kept`, and the kept
originals are listed under the differences with block, reason, who, local time
and `Use the restored source again` (which withdraws the keep and says the
restored source returns with the next write; nothing is written then). A
differing FC or FB that is to decide or accepted has `Keep the original` beside
Compare/Accept, and a kept row has `Put the original back now`; DB, UDT, OB,
edited and missing blocks have no action. The button asks the tray over the link
for a `keep_original` dry run and shows the confirmation in the panel (not a
window): what happens, the sources and units cut, the callers with `these can no
longer be compiled by hand in STEP 7; sclbench's own writes still work`, the
backup folder, a reason field, and the action or Cancel. A refusal is shown
whole with no confirmation. While a keep runs the panel shows its steps and
progress, no second keep starts and the other write actions of the window are
greyed; after success the summary, accept list and kept list are read again, the
block is gone from the differences and step 6 counts it. A failure shows the
whole text in red with the backup folder and `Copy the text`. Without a running
daemon or with one of another pack (including one too old for the operation) the
button is there, greyed, with the reason beside it; a keep is never recorded
silently. `keep-original` is the CLI for the same decision. On the write PC,
`s7daemon-cli keep-original` and the link operation `keep_original` do the
one-step restore of the `.sclb`'s original into the written copy (the block,
its source in STEP 7 and the sync folder, a verify run recorded, the keep
recorded last), with a backup and a full return on any failure
(`tools/s7daemon/README.md`, "Keeping the original in the written copy").

## Text view

Git and agents work on a folder, not on the database. `sclbench view` writes a
**view**: a deterministic folder rendering of the project. The project is
primary, the view is secondary. A working folder is:

```
Plant/
  plant.sclb           the project
  intake/              what the user dropped in, as is
  view/                rendered view, a git repository
  build/               STEP 7 import files, cp1252
```

```
<view>/
  .sclbench/view.toml    which project and revision this view came from, a hash per file
  <plc>/
    Blocks/ob1_Main.awl  one block per file, <type><number>_<name>.awl
    Source/fb6_Prog.scl  lifted SCL
    Symbols/Symbols.sdf  the symbol table with the layer's names
```

`build/` has the same `<plc>/` level, its files side by side: `order.txt` (the
compile order, one input a line), `fb6_Prog.scl`, `db15.awl`, `Symbols.sdf`, and
`.sclbench/build.toml` (which project it was built from, a hash per file). View
files are UTF-8; builds for STEP 7 import are cp1252.

Edits in a view work like a git working tree against the project:

- `view --diff` shows the changed view files against the project (`status` does
  not list them);
- `view --apply` takes the names changed in `Symbols.sdf`, a lifted SCL file or
  the STL of a DB, FC or FB into the name layer as proposals (`--accept`: as
  names), each through `rename` and its checks; `view --restore` re-renders the
  files from the project and drops the changes;
- nothing is taken over or overwritten silently: rendering a view with unapplied
  changes is refused, and `apply` compares a file with the project as it
  rendered then (the record keeps the accepted names' ids), so a name accepted
  since is no edit of it. In SCL the file is compared token by token with the one
  rendered: only names may differ, each the same way everywhere; rows added,
  removed or moved, system blocks and any other change of code are listed as
  skipped.

## Run ledger

Every step of the chain leaves a record in the `.sclb`, so a report or the GUI
shows what was done to the project and with what result, and `history` keeps the
line of each:

- `run(id, at, kind, tool, args, verdict, summary, note)`: `kind` is `build`,
  `import`, `verify`, `smoke`, `compare` (the two diagnostic buffers of the
  chain's smokes) or `name`; `tool` the sclbench version and commit; `verdict`
  `ok`, `differs` or `failed`. `kind` is a text code, so a new kind needs no
  migration, and the report and the GUI show a card per kind (`RunKind::ALL`).
- `run_item(run, item, outcome, note)`: one per block (`FB20`, `DB5`) or per
  step. Outcomes: build `scl`, `awl`, `copy`, `generate`, `library` (an `awl`
  STL source's note carries `source=<hash>`); import `compiled`, `failed`,
  `kept`, `put-back`; verify `equal`, `differs`, `missing`, `extra`,
  `restored after a failed compile`, `unreachable BE`, `rebuild_only_udt`; smoke `ok` or `fail`;
  compare `event N`.
- `build PLANT.sclb OUT` records a build (verdict `ok`: a build that writes is a
  build; cycles and refused blocks are in its items), `verify ORIG NEW --record
  STORE.sclb` a verification, `chain run` each step as a run of its own whose
  `args` begins with `chain=ID step=STEP`. The import and the smoke test run in
  the VM, so `runs STORE add --kind import|smoke --from FILE` reads their
  `import.json` or text log (`s7daemon-cli import-build`: a line per block,
  `compiled N, failed M, kept K`; `s7daemon-cli plcsim-smoke`: `OK|FAIL step : text` lines,
  `download blocks : ok N failed M retries R`, `state end`, and the diagnostic
  buffer beside). Import: a block's last line wins; `ok` with no failed block,
  `differs` with some, `failed` without the closing line or with an `ERROR`.
  Smoke: `ok` when the download took blocks, none failed, no step failed and the
  log ends with `done`; `differs` when some blocks failed; else `failed`.
- `runs STORE [--json] [--items ID]` lists runs, newest first, or one run's
  items; `status` shows the last run of each kind.

## Chain

`sclbench chain run PLANT.sclb` runs the closure in order: `build`, `import`,
`verify`, `smoke-orig`, `smoke-new`, `compare`. Build and verify are this
binary's own code; the import and the two smoke tests are `vm`'s code behind a
small interface the tests replace; `compare` sets the two diagnostic buffers side
by side without their time stamps, separators and blank lines, event by event.

- A `failed` step stops the chain (exit 1); `differs` is recorded and the chain
  goes on, as the next steps tell more about the difference (exit 1 at the
  end). A step whose input is missing stops the chain before it runs and records
  nothing.
- The work folder (`--work DIR`, default `chain/` beside the `.sclb`) holds
  `chain.json` and each step's output. `chain.json` keeps the chain's id (its UTC
  start to the millisecond, never the id of the chain before), the store it
  belongs to (a work folder serves one store), the guest path of the original,
  the smoke tests' `--template` and `--iface`, the run each step recorded, and
  what each step left for the later ones. The copies in the guest are named after
  the store's file name, so a chain run again replaces its own.
- `--from STEP` resumes with the outputs the state holds; `--only STEP` runs one
  step. A step run again forgets what it and every step reading it left (the
  original's smoke stays). A chain that starts with `build` gets a new id.
- An import made outside the chain comes in with `--imported HOST_DIR
  --imported-guest GUEST_DIR` together with `--from verify` or later, a smoke test
  made by hand with `--diag-orig FILE` / `--diag-new FILE` for `compare`; each is
  refused with a step that would make it again.

## Agents

sclbench does not call an LLM on its own account: an agent calls sclbench (the
exception, `sclbench name`, is a batch client for an OpenAI-compatible endpoint
the user configures). An agent dropped into a view or the export folder runs
`sclbench --help` and `sclbench status` and knows which project is open and what
to do next.

- `status` reports progress and the next commands to run; query commands take
  `--json`.
- Agents only propose. `rename`, `propose` and `name` write `proposed` rows to the
  name layer after validation (identifier rules, at most 24 characters, no
  keyword, uniqueness in scope, clashes with symbols, code page); they cannot
  touch logic. The user accepts or rejects (`accept`, `reject`, `withdraw`, the
  GUI's review step).
- The agent reads through `export` (a read-only folder of texts with `INDEX.md`
  and `docs/`), `context`, `vars`, `grep`, `addr` and `symbols`; the export's
  prompt (`--agent`) says how.

## Command line

`sclbench --help` and `sclbench <command> --help` are the reference: every
command, flag and exit code is there, and a change of a command changes its
help, not this file. This section keeps only what help does not say: the
agreements the commands share and the reasons behind formats. The way through the
commands is `docs/WORKFLOW.md`.

Commands of one family: intake (`import`, `io`, `docs`, `names-from`, `merge`),
reading for naming (`status`, `context`, `vars`, `symbols`, `grep`, `addr`,
`export`, `report`), the name layer (`rename`, `propose`, `name`, `names`,
`accept`, `reject`, `withdraw`, `recheck`, `view`), the closure (`build`,
`verify`, `chain`, `runs`, `vm`), maintenance (`edit`, `take-names`) and the decoder
(`project folders|blocks|dump|stl|lift|sources|stamps|verify`), and the Standard Library
interface table (`sysif build|status`). `inspect` and `compare` are
older commands on AWL exports and have no place in the way above.

Shared agreements:

- A command takes a `.sclb` wherever it takes a STEP 7 project folder. A project
  with several live block folders takes `--folder ID` when several of them hold
  blocks; with one live folder, or one live folder holding blocks beside empty
  ones, the program is found by itself.
- `--json` prints one JSON value, also for one result. `--proposed` reads the
  proposals waiting as if accepted (`context`, `grep`, `build`, `edit`, `report`).
- Exit 0 means done and clean, 1 a finding the user must read (a difference, a
  refused entry, nothing matching), 2 an unreadable input or wrong arguments.
- Files for STEP 7 are cp1252 with CRLF; files for people and agents are UTF-8.
  A character cp1252 lacks takes its cp1251 byte (the decoder spells CHAR
  literals in 1251, so the literal's byte comes back), any other is `?` with a
  warning. A line longer than 200 characters is broken at a space outside quotes
  (STEP 7 compiles a source with a line of 255 or more to no block), a `//`
  comment going on with `//`.
- Paths that came with the upload are not shown to an agent: `status` prints
  where an original was imported from only with `--paths`, as a path may lead a
  naming agent to the project an upload came from, the truth it should not read.
  An IO list's file name alone is shown, so several lists can be told apart.

### Reading

- `status` counts each variable once, as the export's `INDEX.md` does
  (`project/name_counts.rs`): `positional` (no name and no proposal the checks
  take: left to name), `proposed`, `accepted`, `inherited` (a member of a STRUCT
  passed whole to a formal of a multi-instance or a callee: S7-SCL calls it by
  that formal's member, so its name is given there and one of its own is
  refused), `own` (named by the project's declarations; an FC's RET_VAL).
  `name layer: N accepted, M proposals waiting` counts rows, not variables. The
  symbol table is counted by area, to tell whether inputs, outputs and flags
  have names to go by.
- `report` writes one self-contained HTML file (inline CSS and JS, no external
  requests) that opens from disk; its footer carries the version, UTC date and
  project file name only, no local paths.
- `context BLOCK` is what an agent reads before naming: header, variables with
  comments, proposals waiting, every call of the block (caller, instance, actuals,
  found in the typed instructions, or in the STL's CALL as decoded, marked `(from
  STL)`) and the code; for an FB each instance DB with its values set apart from
  the declarations. A DB or a symbol (`context PLANT.sclb SYMBOLS M10.3`) lists the
  statements naming it, each with the control flow it stands in (`in CASE #x OF 5:
  | IF ..`: the CASE label or loop around a use often tells what a member is for).
  `--only`, `--var`, `--networks`, `--lines` and `--values` cut a large block into
  parts and narrow `--json` the same way.
- `addr` answers the member of a DB at an absolute address from the layout
  `vars` and the DB source read; nothing is guessed: an access that is no one
  member says `part of`, `spans`, `padding` or `past the end`. The STL listings
  and the lifted SCL end a line addressing a DB member absolutely with the same
  answer as a comment (`L DB15.DBW 6  // DB15.speed`); a bare `DBW 6` is read
  through the `OPN DB`/`OPN DI` before it in the same network, with no label, call,
  unknown instruction or computed `OPN` between, and anything less certain gets
  no comment. `project lift` prints the source without these comments, as it
  compiles. Every FC and FB is tried, as a block marked STL can be SCL saved from
  the STL editor; one not marked SCL that does not lift reads
  `unsupported<TAB>NotScl { language: Stl }` (and `Lad` or `Fbd` for LAD/FBD).
- `vars` lists an FC's or FB's variables, or a DB's members at every depth, keyed
  by the positional path STEP 7 prints for a DB without declaration text. A member
  of a STRUCT passed whole to a STRUCT formal is shown under the formal member's
  name and marked so (S7-SCL compiles such a call only with the same member
  names): it is named in the callee, and a build gives it the formal's name over
  the layer's (report line `renamed`). The columns `own` and `others` count how
  often the block's code, then the other blocks through the instance DBs, read and
  write each variable; a count that cannot be exact is a lower bound (`r3+`), `-`
  is not known or not applicable. A DB member only read, or written by two blocks,
  is evidence an agent asked for (a parameter, a handshake); `unused` means every
  count is exact and none touches it.
- `symbols` lists the program's symbols with the table's name, the layer's name,
  the blocks using them and the comment (often the best evidence for a name). The
  type is the one given with `rename --type`, else the table's, else the address's
  width. `(stored INT x2)` counts the constants SCL blocks store into the address
  in another format than the type shown: S7-SCL stores a constant into an untyped
  memory word as `W#16#32`, so `L 50` there is a symbol typed `INT`. STL blocks are
  not counted (their author writes any constant into any word). `--unnamed` lists
  only the symbols with no accepted name and no proposal waiting; `--waiting` lists
  the symbols with a proposal waiting.
- `grep` is a regular expression (the `regex` crate) over exactly the texts of
  the view's files (lifted SCL, else STL, under the names shown); one
  `BLOCK<TAB>LINE<TAB>TEXT` line per match, exit 1 when nothing matches.
- `export` draws the project as a read-only folder of texts for an agent;
  with one nonempty live block folder its `blocks/`, `db/`, `udt/`, `symbols.csv`,
  `calls.md` are at the root, with several each program has its own top-level folder
  (`Bausteine/`, `Bausteine_<id>/`, ...) and empty live folders are left out (a
  wholly empty project marks them `(empty: no blocks)` in `INDEX.md`).
  `export --refresh` keeps it in step with the store, `docs/` and `INDEX.md`
  included. The names refused are listed in `INDEX.md` by class, drawn from
  `project/name_check.rs`, the one place they are written, so an agent knows them
  before its first batch.
- `project sources` sets a program's two truths side by side: its sources (the
  SCL and AWL texts of the Sources folder) and its blocks (what was compiled; what
  goes into the CPU, the third truth, is `online compare`). It reads the project's
  files only, so it answers in milliseconds where STEP 7 would compile or generate.
  A source's time is the editor's last save (`RES03`, local time) or, never saved,
  its creation (`CRDATE`, a FILETIME in UTC, read in this PC's zone or
  `--utc-offset`: block times are the local time of the PC that compiled them, and
  the VM of the probes ran 12 hours off the host); a block's is its latest subblock
  time stamp. A source compiles all its blocks in one run after its save, so a
  block older than its source was not compiled since; a block written later by
  another editor or source shows only in its language (an SCL source's FC no longer
  SCL) or, in a source of several blocks, as one written more than 15 minutes after
  the first of the run. Time stamps cannot tell a one-block source compiled late from
  its block edited apart: `--diff BLOCK` shows the texts (lifted SCL or decoded STL
  against the source's, both normalized alike), evidence for a reader, not a
  verdict. S7daemon's own source update records, in the sync folder's
  `.git/s7sync/source-matches.tsv`, for each block it updated (verified before the
  write) and each unchanged in-step unit, the program, source file, normalized
  unit hash and a content fingerprint of the block (MC7 code and interface, for a
  DB its values and layout; time stamps and comments left out); a fresh status
  accepts that evidence only for a source-newer SCL row whose current unit hash
  and block content still match, so untouched units stay matching after a restart
  while a user edit of a unit or another block in its place makes it stale
  (carrying evidence over to another unit's update checks the same fingerprint; a
  record in the old three-column form is ignored and a block that cannot be read
  has no evidence). The daemon session's remembered update result is bound to the
  same program and block content.
  Beside it `.git/s7sync/source-not-updated.tsv` keeps, for a take that changed the
  block's content without updating its source (checkbox off, or the update refused or
  failed), the program, source file, block, unit hash, block content and the reason
  (default `block taken without its source`). A fresh status shows the row stale while
  unit text and block content still equal that record, whatever the time stamps say
  (SCL always; AWL when a stamp-only `match` skipped the diff), and `in_step_blocks`
  and `record_update` never treat such a block as in step. A later successful source
  update clears the record; an edit of the unit or of the block stops it matching. Same
  block content before and after a take leaves the record file as it was. When a one-unit
  SCL source update would be refused because another block differs or the source does not
  compile, s7daemon tries once more with the block plus the other units of that source whose
  current not-updated records still match their unit hash and block content, joined to the
  block or to a differing block by a decoded dependency (multi-instance, call, instance DB or
  UDT, either way, transitively through such units only: an OB calling both relates nothing). A
  member joins only when its project block has the same content fingerprint as its
  scratch copy. All members' units are replaced in one staged source and compiled once
  with the same acceptance rule, naming a differing block on refusal; a failed try
  writes nothing, and a successful one writes the source once, records match evidence,
  ends the not-updated records and remembers match for every member (the result detail
  and the row say `updated (with FB203)`). Without a recorded member the single-unit
  path and its compile count stay unchanged. The next-step hint names `take FB203 with
  Update source: it updates both` when the differing block depends on the taken block,
  is in the same SCL source and the taken block still has its not-updated record. Blocks of Siemens' libraries (author
  `SIMATIC`), DBs, UDTs and LAD/FBD blocks need no source; an OB, FC or FB in SCL
  or STL without one is `no source`.
  `--extract BLOCK --out FILE` writes the exact lines of an AWL block from one source to a
  new file (`--mnemonics english` translates its German STL mnemonics); `--source NAME` picks
  that source (named as the listing prints it, compared case-insensitively as STEP 7 compares
  source names; an unknown source or one not defining the block is refused, naming the
  sources that define it; only the chosen folder's program counts). Without `--source`, a
  block two sources define is refused with each source's name, time and listing state (and
  the text comparison `--diff` uses where it can tell), ending with a line saying to give
  `--source`; when all defining slices are byte-identical after line ends it extracts the
  first and says on stderr which sources agree. The newest source is never chosen by itself.
  An SCL source, no source, or text that is already English, mixed or has an unknown
  operation or operand is refused with every reason and its line number, and no file is
  written. Exit 1 on anything but in step, as `online compare`.

### Names

- `rename` and `propose` check a name (S7-SCL identifier, at most 24 characters, no
  `__`, not a keyword, unique in the block; a symbol of an operand, which the
  sources quote, any printable ASCII text of at most 24 characters without `"`, as an
  IO list writes its tags). Proposed by default, `--accept` at once. `--type` gives a
  symbol a data type its address's width holds; the lifted SCL then reads the address
  as that type (an INT memory word stored `L 50` is `"speed" := 50`, not
  `INT_TO_WORD(50)`). A refusal ends with one name the checks take. An entry without
  a why is proposed with a `no-why` line; one for a variable with a proposal waiting
  is proposed beside it with a `note`, or with `--replace` takes its place (the old
  one is `withdrawn` and names the new). A correction is a new row: the old stays in
  the history. A flag, not the batch's length, decides what `--quiet` and `--refused`
  print, so the same batch reads the same.
- `propose --like SOURCE TARGET` carries names between blocks, STRUCTs or sibling
  ranges declared alike (copies per drive or conveyor), through the same checks
  as `--file`. Blocks declared otherwise are refused with the first difference,
  as names by position mean nothing between them. With a STRUCT on either side
  the members pair by place, depth and type, not by positional name (a DB without
  declaration text numbers its members on through its records).
- `io import` takes the strict CSV/TSV template (UTF-8, UTF-16 with a mark,
  else cp1251 when it reads as Cyrillic words and cp1252 otherwise) or a STEP 7
  symbol table export (`.sdf`, or fixed-width `Symbols.asc` with its `126,`
  prefix and 24/12/10/80 fields in cp1252 or cp1251, read as before); a list
  that gives no IO rows is an error. The header is exact and in CSV the
  separator `;`, `,` or TAB comes from it; there is no guessing from cells or
  foreign headers. An `.xlsx` is recognised by content and read through the
  same header and row check: shared/inline/rich strings, empty trailing rows
  ignored, hidden rows read; a whole number cell is taken as written, while a
  date, formula, error, boolean or non-whole number cell in a fill column is
  a row error saying how to enter it as text; several sheets need the one
  named `IO`, else the error lists the sheets. CSV `Tag`/`Device` values
  `#NAME?`, `0` or `#REF!` (what Excel makes of `-B12`) are refused with the
  advice to use the `.xlsx` template. `.xls`, `.ods`, `.xlsm`, `.xlsb` and
  encrypted workbooks are refused with what to do; unpacked size is limited
  against zip bombs. Every error is listed and nothing is written (`--json`:
  a list of `{row, column, reason}`): unreadable or impossible address, an
  address twice, a `Type` of another width or unknown, text in `Device` or
  `Sheet` only, more cells than columns. The `.xlsx` itself is kept as the
  original, and status, check and `--missing` read it again. A row with neither
  `Tag` nor `Description` is counted as `blank` and is no entry anywhere (not
  in `--missing`, `check`, `status`, `context` or `export`), a spare address is
  kept. Each row is a proposal for the symbol with source `io-truth` (not
  `agent`: `propose --replace` leaves it alone), the comment cut to 80
  characters, the why naming file, row (the spreadsheet's row, even after a
  quoted line break), description, and quoting `Device` and `Sheet`. A row
  with no `Tag` but a `Description` names nothing: for an address named
  already it is no conflict and is reported as its own kind (`description`,
  adding the description; a repeated row is `already`). Importing a filled
  template again, under the same or another name, keeps every distinct list
  as an original; the later list counts for an address, and a changed tag or
  description replaces the list's own earlier proposal instead of leaving
  two proposals or a conflict with it. A row that is not a plain proposal
  gets one report line (`conflict`, `truncated`, `name-needed`: tag and
  description are then the agent's request to name it, `already`). A kept list
  from an earlier version is listed as `earlier format, not read; import it
  again from the template`, its earlier names stay, and it never stops status,
  export or check. The list
  is kept as an original of kind `io-list`. Addresses match by the program's
  rules, never by a guess beyond them: `PIW n` with `IW n`, `PQW n` with `QW n`,
  `PIB`/`PID`/`PQB`/`PQD` likewise (rule `peripheral`), and one address covering
  another of another width in the same area (`IB 0` against `I 0.3`, `ID 120`
  against `IW 120` + `IW 122` and its bytes; rule `width split`, both rules
  `peripheral, width split`). `io import` moves a row's tag only to a program
  address of the same shape (`exact`, `peripheral`: `PIW 256` -> `IW 256`); a
  width split keeps the row's own address, so a bit's tag never becomes the word's
  name and a dword's tag never a byte's name. It proposes and needs a name under
  that address as without the match, and its detail (and the JSON line's `matched`
  and `rule`) lists every program address it covers or is covered by, with the
  direction (`I 120.0 is covered by IW 120 (width split)`, `ID 120 covers IW 120`,
  `IW 120, IW 122`), several staying listed; the why names the relation too.
  `io check` reports every match with its rule and counts the rules in text
  and JSON (`matches`, `rule_counts`; exact matches are not listed one by one).
- `docs add` keeps each file as an original of kind `document`, whole and
  unchanged; it is decoded like an IO list and its newlines are read as LF, so the
  line numbers of `docs/FILE:LINE` are the same in the export and in the store.
  A file of a name the project keeps already is refused unless `--replace`.
- `names-from` proposes the offline names for every block that has a donor,
  source `offline`, never accepted: the offline declaration is the authors'
  intent, and the reviewer decides whether the variable it declares is the one
  the upload's code handles. The donor is chosen before `--block` and before
  declaration texts are checked: exact (same kind and number, nonempty equal
  interface and same nonempty code) first, even with twins; then a moved FC/FB
  under another number (unique kind-and-code key on each side including blocks
  already paired, equal local data length, same interface after own-number
  bytes are ignored, not a single BE); then the old interface-only match by
  number (including DBs) if its donor is not taken by another pair. A moved
  pair keeps the upload number in every proposal, names the donor in the why
  (`code equal, donor block FB57`) and prints one `FB54 ← FB57 (LABEL), code
  and interface equal` line (only moved pairs get one); JSON has `pairs`. Block symbols of both ends of a
  moved pair are left out of `SYMBOLS` before output, with or without
  `--layout`. `--block` narrows it to given blocks; `--layout` matches DB
  members by offset, bit, size, type and shape instead of the interface record
  (the older names of a backup before a take, UDT members and their comments
  included), while code blocks keep the interface rules. Symbols of the
  offline table that name an address differently are proposed under `SYMBOLS`,
  their why `donor symbol table`; its I/Q/PI/PQ rows are left out unless
  `--with-io` is given, as another plant's wiring is no evidence.
- Read paths that take `--names-from` (`project stl`, `lift`, `verify`)
  use the same `Selection`. Exact and interface-only pairs keep their copied
  declaration text; a moved FC/FB pair lays the donor's declaration names by
  position, section and type over the upload's own interface record (through
  its own shape, with donor UDTs expanded in the donor context and compared;
  a conflict keeps those fields positional), never cloning the donor's text:
  TITLE, comments, initial values, attributes and header fields stay the
  upload's. Labels of a moved pair cross only with equal code, equal networks
  and a donor info stamp equal to its code stamp, as a label-only info
  subblock (never the donor's info subblock or editor record). An instance DB
  of a moved FB takes its names through the upload FB after binding and layout
  checks, never through the donor FB's instance DB; calls and multi-instances
  resolve by the upload's own numbers and CALL is never rewritten. Each used
  moved pair prints its pair line to stderr (filtered by the requested block
  or language), and the merge path (`lend_names`) stays by number only.
- `names --source` takes the source a name has (`user`, `agent`, `llm`, `io-truth`,
  `offline`, `hmi`), so an IO list's hundreds of rows are one review of their own.
  `accept` and `reject` take ids or select the proposals still waiting by query:
  `--source`, `--block` (a block name or `SYMBOLS`), `--why-class` (`code_equal`
  for offline code equal, `interface_equal` for interface equal with code
  differing, `layout_equal` for the same offsets and types, `donor_symbol_table`,
  `io_list`, `panel_tag`, `like`, `other`, `none`) and `--var-kind` (a symbol
  area `I`, `Q`, `M`, `PI`, `PQ`, `T`, `C`, widths `IB`/`IW`/`ID` etc.; `I`
  also matches `IB`/`IW`/`ID` and `Q` `QB`/`QW`/`QD`; a block section `IN`,
  `OUT`, `STAT`, `TEMP`, `RET_VAL`). Filters combine with AND, several values of
  one filter with OR; `--all-waiting` selects every proposal still waiting
  (filters, when given, still narrow it); ids still work. `--dry-run` prints the
  count and a sample (up to 10 rows) and changes nothing. Repeating a query
  selects only what remains waiting, so an interrupted batch is continued by
  the same call. One call checks all selected names first (a failure leaves
  every row as it was) and decides them in one `decide_many` transaction, with
  each program and block read once and names checked through indexes.
  `withdraw` takes proposals back before they are decided, all or none; a name
  accepted or rejected is the reviewer's decision. A block a build writes no source
  for gets its names decided like any other and then left out of the sources;
  `status` counts them in a `kept` line.

### Building and proving

- A folder with files but no `.sclbench/build.toml` is refused; building again
  over a build removes the files it no longer writes. `--patch BASE` (a build
  imported before) adds `<plc>/patch.txt`: `order.txt` with every block that need
  not compile again as `copy`. A block compiles again when its file is not BASE's
  or its text names a block that compiles again (a caller, an instance DB, a user
  of a UDT: STEP 7 checks each against the time stamp of what it names); a block
  BASE compiled from source and the build copies now is a `restore` line.
- `s7daemon-cli import-build` imports a build into a copy of the project in
  STEP 7 (`Symbols.sdf`, then `order.txt` line by line, a failed source's block
  copied back from the original (one a later order source calls first compiles
  its own declarations with an empty body, so the caller sees its interface;
  its original still goes back at the end and it stays failed), the compiler's
  error pane messages for a failed
  SCL, STL or DB source said in the transcript and in `import.json`'s note, each
  with its source line and at most 20 per source before a count of the rest, and
  read into the run ledger; a pane that cannot be read is said and the import
  goes on; sources are compiled in batches: a batch that writes no block is split
  again, but when the compiler's error lines fall inside a batch block's line
  range those blocks compile alone, in the order's sequence, with what stands
  between them in batches (a block may name any before it); a new
  error in a caller of a removed block repeats that until no error line names
  a block, and halving is only the fallback when none maps) over the session
  helper `s7com32.exe` (`tools/s7daemon`
  `ops/import_build`; `vm import`, `chain run`, the daemon's write). It compiles
  a source over its block instead of removing the block first, so STEP 7 keeps
  the stamp of an unchanged interface and the kept callers get no time stamp
  conflict. Before it opens a project copy it is to write into, an existing
  `Global\Language` that starts with a language STEP 7 has not installed (the
  registry's `InstLanguages\Applications`, else the common ones) gets an
  installed language moved or put first in the copy (a later installed record
  moves to the front, else one is inserted before the old records, English
  first; the original is never changed); a copied `--original`/`--other` on a
  remote drive gets the same fix. A write of a new copy does this before
  `Projects.Add`, with its line in the run's log; a project that was there
  before the write (the user's own copy, `--into`) is left untouched.
  A source name STEP 7 still reserves after a deleted `S7CONTAI.DBF` record (or
  a name it reports as already deleted) falls back to a short name after the
  block in the copy; when adding still fails, the error names the deleted source
  record or existing source and what to do. Existing sources are replaced by
  name without regard to case, as STEP 7 does (`DB130` and `db130` are one).
  A source added under a different name than its file's stem (the generated
  `gen_FB` prefix or a fallback `FB_1` when the logical name is taken) is
  staged as a copy with that basename: STEP 7 reserves the source file object
  by basename too, so changing only the logical name would still collide with
  an existing `FB` source. After the main pass, it reads remaining time stamp
  conflicts (the same rules as `project stamps`) and recompiles conflicted
  SCL/STL callers, UDT users and conflicted DBs inner-to-outer (up to 8
  rounds, counting `"recompiled"` in `import.json`); a generated source STEP 7
  compiles no block (its header says `KNOW_HOW_PROTECT` or `STANDARD`, or it
  has a `STRUCT` after a multi-instance declaration) is not compiled again. At
  the end every block of
  the order whose source side (the original, or the other project for a
  merged generate-other line) holds it must be present: one still absent is
  copied back from that side and counted failed, never left missing. Blocks
  the order drops are exempt. `vm import --fetch DIR` copies the summary into the
  fetched project as `.sclbench/import.json`, so `verify` sees which blocks the import
  put back after a failed source. Several S7 programs of
  one name (`S7 Program(1)` under each CPU) are told apart by station and CPU:
  `--program-folder ID` of `vm import` and `import-build` names the program by its
  Blocks folder (`vm import` reads the id from a build folder `Bausteine_00000012` itself), `--other-folder ID` the one of `--other`. The helper finds it by its
  `LogPath` (`PLANT\Station\CPU\Program`, the project's name not compared) before
  any write; STEP 7 gives some projects' programs without station and CPU, and then an
  ambiguous name is refused. A name held once is never looked up that way. `s7daemon-cli plcsim-smoke` runs the original and the rebuilt project in
  PLCSIM: downloaded blocks, the mode after RUN and the diagnostic buffer,
  compared without its time stamps.
- `s7daemon-cli online-list --project PATH --out FILE [--no-compare]` reads the
  CPU's blocks beside the offline project's (`Program.OnlineBlocks`, their
  properties and STEP 7's `CompareOnlineOfflineEx`) as the TSV `sclbench online
  compare --from` reads; `online-upload --project PATH --blocks FC12,DB3 --into
  NEW_DIR` copies the project to a fresh scratch folder (`sclbench-scratch.txt`)
  and `Upload(1)` the chosen blocks from the CPU into it, never into the project
  or the CPU. Both run over `s7com32.exe` and never set `UnattendedServerMode`.
- `verify ORIG NEW` is the proof before a rebuilt project goes to the PLC: its code
  is the original's and its DBs hold the original's values. Per OB, FC and FB:
  MC5CODE, the interface (SSBPART) and LOCDATALEN; per DB: the layout (members as
  `mc7` decodes the interface, names unread) and the stored values; per UDT: the
  declaration's types and members, without names, comments and initial values.
  SFC, SFB and VATs are not compared. Differences no source can give are notes, not
  differences: `SSBPART-pad` (the last byte: the original keeps what the buffer
  held, a fresh compile 00; for a DB as well, where the byte after its declaration
  list belongs to no member and no source sets it), `SSBPART-number` (bytes 1-2), `SSBPART-encoding`,
  `in-out pointers` (the 6-byte pointer an instance DB keeps for an IN_OUT STRUCT,
  ARRAY, STRING or DATE_AND_TIME: the CPU writes the actual parameter's address
  there at each call, a rebuilt DB zeros; the note names the member),
  `unshown` bits (STRING tails, a DT weekday, padding), `values not reproducible:
  zero DT` (with the member and why), `info differs` (ADDINFO:
  the debug information an SCL compile keeps) and `language A->B`. DB value
  differences are classified in the notes, shown in text after `differs` and in
  JSON: `values not reproducible: zero DT (<member>; no STEP 7 literal writes
  all-zero bytes)`, `in-out pointers (<path>; the CPU writes the actual parameter
  address at each call, no source gives it)`, `ANY runtime pointer in an instance
  DB (<member>; no source literal gives its runtime bytes)` (the ten bytes of an
  instance DB's ANY parameter: the upload's runtime pointer bytes can decode to
  nothing, or ignore bytes a literal does not carry, while a rebuilt DB writes
  NIL or `P#...`, so decoded values look equal while the raw bytes differ), and
  `real value` for every other value byte. Only the no-source notes excuse a
  difference; an ANY runtime pointer and a real value still make the DB `differs
  VALUES` and fail. Rules are those of
  `tools/projcmp.py`. A code block that differs only by unreachable trailing
  `BE` (`65 00`) words after its last `BE` is its own class, `unreachable BE at
  the end (N extra 65 00 after the last BE in the original|rebuild)`: the proof
  is strict (the shorter code is a prefix of the longer and its last `65 00`
  decodes as a `BE` instruction on both sides, not the operand of an
  instruction starting earlier; neither side decodes an `Unknown` instruction,
  which could hide a jump; everything added is complete `65 00` words; and no
  relative jump target or network start of either side lies at or past the
  shared end). It is not
  `equal` (the summary counts it apart: `, unreachable BE N`) and not `differs`:
  it passes (exit 0, as an excused note does) and is never sent back to copy.
  A block whose source failed in the import and which the import
  put back from the original has equal bytes but is not equal: it is `restored after
  a failed compile`, its own class, not `differs`, and fails the run with exit 1 like
  a difference. `verify` reads the failed blocks of `import.json` from the mark
  `vm import` leaves in the fetched project (`.sclbench/import.json`), else from
  `import.json` in or beside it, or from `--import-result FILE`; `chain` reads the
  same mark in the imported project and its run item has that outcome, and
  `--expect-changed` counts a restored block as unchanged. `--expect-changed FB5,DB3`
  after a maintenance: exit 0 when
  exactly these blocks are not equal; ORIG is then the project the previous import
  made (it holds what an import changes beside the code, such as a UDT the build
  wrote back), not the original. Its last line (JSON: `stamps`) counts the time
  stamp conflicts of NEW, as `project stamps` finds them: told, not judged (the
  exit code stays the comparison's).
- `project stamps` reads the time stamp conflicts STEP 7 would show when a block
  is opened, from the project's files alone ("Programming with STEP 7" 05/2010,
  15.2-15.6, on the stamps of each block's code subblock, a UDT's text subblock):
  a called FC or FB whose interface stamp is newer than the caller's code stamp,
  an FB newer than its instance DB or than an FB holding it as a multi-instance,
  a UDT newer than a block declaring it or a DB derived from it (interface
  against interface). Calls are the `UC`/`CC` of the decoded code, instance DBs
  and UDT-derived DBs their record's header, multi-instances the FB's record, UDT
  uses its declaration text. Equal stamps are no conflict: the manual names a
  block more up to date than its user, and in the test projects' originals
  (compiled from sources) no used block is newer while a quarter of the calls and
  every instance DB stamp equal. SFCs and SFBs, blocks the program lacks and unset
  stamps are counted, not checked. A copy written by an import keeps the code
  stamps of the blocks it copies while their callees get new interface stamps:
  those callers are the blocks to open and save.
- `vm import|smoke|status` drive the STEP 7 steps (see "Platforms"); `vm import
  --onto GUEST_DIR` is a maintenance: a copy of the project a previous import made
  instead of `--original`, `s7daemon-cli import-build --order-file patch.txt` over it;
  `--original` stays the project a failed block is put back from. It is refused
  without the build's `patch.txt`, with `--other`, or when `--name` would put the
  copy where GUEST_DIR is.

## Guide (GUI)

The GUI opens on a guide for a PLC engineer; the existing views stay as the
Workbench for experts, one toggle in the top bar, and a link from a step into the
Workbench comes back with "Back to Guide". All wording is English and free of
internal terms (no lift, store, unit: "reconstruction", "project file", "names").
The Workbench's counters (lifting, lifted to SCL, SCL, not yet, STL, LAD or FBD, and
blocks) sit in a wrapping status line under the top bar, not in the bar, so they
neither overlap nor are cut from 1000 px up; the top bar keeps the tabs, the path
and the names/settings buttons.
Each step's state is derived from the project file every time it is drawn, so
reopening resumes where the user was; nothing about the guide is kept in the GUI.
Without a project the window shows a welcome screen: Open STEP 7 project...,
Open .sclb..., recent projects (kept in `gui.conf`).

1. Project: a STEP 7 project folder or a `.sclb`; the project file is created
   beside the folder. The original is never changed; names are a layer. On
   Windows with s7daemon running, the welcome screen offers `Use project open in
   SIMATIC Manager` (the active project first, the others as `use`): one click
   makes the project file beside its folder (the program selected in the Manager
   is the one step 2 shows), opens the one there, or for a working copy (its sync
   folder's `sclb`) the `.sclb` it was written from; an online view reads the
   folder, never the CPU (an upload is the user's, made in the Manager); greyed
   with the reason (`s7daemon is not running` with `Start s7daemon`, `SIMATIC
   Manager is not open`). Step 2's `PLC projects` offers the
   Manager's other projects as the offline project (`import --role offline`).
   While the folder a project file was made from is open in the Manager, step 1
   compares the two as `verify` does, on a background thread and only when the
   daemon says the project is quiet (no run, editor or dialog; again after each
   time it was not): `The project changed since the project file was made: N
   blocks differ [Show] [Make project file again]` (a new file beside the old,
   which keeps its names).
2. Evidence (optional as a whole: an empty step stops nothing): everything known of the
   plant besides the code, a section per kind. Each lists the kept files with what they gave
   and says what is missing, from `sclbench evidence --json` (read in the background while the
   step is shown, again after every change of the project file):
   - PLC projects: the offline project, from a folder or from the Manager's other projects;
   - Panels: `hmi add` of a `.psb`, `.fwx` or `.hmi`, one file at a time, named by the file (a
     `PDATA.FWX` by its folder), never over a kept one; "Propose names from it" (`hmi propose`)
     while the panel gave none;
   - IO list: "Save IO table to fill" (`io template` writes .xlsx by default; with some
     addresses described, `--missing` for the rest) and reading it back. The result speaks
     plain words: a refused list shows its errors and count, and rows that need a name by hand
     are counted as such;
   - Symbols: the project's table and a STEP 7 export (.sdf, .asc), read by `io import` too;
   - Documents: `docs add`.
   "Sources that disagree" stands first when two sources name one address differently: both
   are quoted, none is picked.
3. Reconstruction STL -> SCL: runs by itself on opening; three counts
   (reconstructed as SCL; STL, LAD or FBD kept as they are; not reconstructed yet),
   the block list shows each block's language (STL, LAD, FBD, SCL, ...) and its reason
   in plain words (a kept block says it is not SCL), a block opens in its own language
   and, where there is SCL, with STL and SCL side by side; the hint under the list
   follows the tab shown (no STL/SCL side-by-side promise for kept STL/LAD/FBD blocks).
4. Names and comments, one of two ways: an OpenAI-compatible endpoint (URL, model,
   key kept only in the user's config with mode 0600 and never shown again, Test
   connection, Try on 3 blocks, Run, Cancel, the host the code goes to, a warning on
   plain http); or the user's own agent (the export folder, a ready task naming
   a nested STRUCT member by its full path, `STAT0.STAT1`, with the
   exact commands, a live count of the proposals arriving).
5. Review names: per-block summary, accept or reject per block, Accept all and undo
   of the last batch (a decision of the command line is a batch too), each after a
   confirmation that names the counts.
6. Save: the build folder for the user's own STEP 7 (the new `Symbols.sdf`, the
   sources, `order.txt`, short steps for SIMATIC Manager), "Check the compiled
   project" (`sclbench verify --record`: equal/differs, missing, and stamp
   conflicts to open and save), and the HTML report. No VM
   and no STEP 7 connection is needed. On Windows with s7daemon running, "Write into
   STEP 7" builds again and asks the daemon's `write_build` (`tools/s7daemon/README.md`
   "The write of a build"). The card picks one of three modes from what SIMATIC Manager has open
   (`sys/daemon/write.rs`, `choose`), and says which in its first lines:
   - a copy this project file wrote before (its sync folder's `s7sync.ini` names the
     `.sclb` and the build written last): `Write changes since this write`. The build is
     made with `--patch` against that build, so `patch.txt` holds only the sources that
     changed and those naming them; the daemon copies the project aside, commits the
     sources on branch `sclbench`, imports them one by one and runs `verify BEFORE COPY
     --expect-changed` on the blocks it wrote. A patch that compiles nothing is refused as
     `patch.txt compiles nothing`, shown muted, and step 6 stays done: nothing changed since
     the last write;
   - else the active project when it is neither the original nor a copy written before
     and `verify` finds it equal to the original the project file keeps (compared on a
     background thread while the daemon says the project is quiet):
     `Write into X (PATH, your copy of the original)`, `order.txt` in full, the project
     copied aside first;
   - else a new copy `<original>_R` beside the original (`_R2`... when the name or its
     sync folder is taken), laid out from the original the project file keeps
     (`project restore`), added to the Manager and written into. The original is never
     written. A project that is compared and found different, or not yet compared, is
     named in a note and a new copy is made. A target line names the open project's full
     path, not only its name, and a `Make a new copy instead` button switches any open-
     project target to a fresh copy for this write (`Write into X instead` returns).
   A project folder (no `.sclb`) has no original kept: the button is greyed. The original
   whose blocks a failed source gets back is the one open in the Manager, else the folder
   the project file was imported from when it is on this PC, else the `.sclb`'s own original
   laid out again under `%LOCALAPPDATA%\s7daemon\write\originals\<stem>-<hash>`.
   The card shows two bars (the steps of the mode, the phase going on with its count),
   the time, and Cancel (taken between steps; the import is not stopped). It follows the
   daemon's `progress`, `step` and `done` events (the watcher's subscription, never a wait
   in a frame; the words of steps and phases are one table in `crates/link/src/words.rs`)
   and ends with written and failed counts, whether failed blocks got their originals
   back, verify's counts, Show failed, Open log and Report.
   Blocks that differ from the original are the result of a write, not a failure: one row
   each names the block, the number of differing code lines, the state (`to decide` or
   `accepted`) and a `Compare` button. Compare opens the original and written code side by
   side in one scroll under the column titles `Original` and `Written copy`, highlights only
   differing code lines (no symbol names, label names, comments, titles or compiler stamp),
   and has previous/next difference, an optional reason and Accept; previous/next moves from
   one group of adjacent differing lines to the next (wrapping). Withdraw takes the decision
   back (Accept is hidden once accepted); the decision's time is shown in local time as the
   names review shows stamps, and only an error is in the warning colour. Compare, Accept
   and Withdraw read the projects in the background with a visible "reading"; the comparison
   draws a virtual list. A block that differs in verify's fields but in no code line shows
   verify's own words instead of an empty comparison; a missing or extra block, one whose
   source failed in the import, and one `verify` does not call `differs` cannot be accepted.
   The overview also holds the blocks verify calls missing and those whose source failed by
   name; the failed sources come from the ledger's import run(s) that wrote the copy (only
   the outcome `failed` counts; a planned put-back is not a failure; the newest outcome of
   each block counts across several imports into one copy, so a later compiled or put-back
   block is no failure, and the file beside the copy is a fallback), and such blocks are
   shown in the panel by name without Accept. While any is missing or failed,
   step 6 is yellow `needs you` with `N blocks missing, N sources failed` (only the parts
   that apply), also after every other difference is accepted or when no row differs. A block
   with an edit in force in the `.sclb` is shown as `edited by you` with Compare, not counted
   as to decide and not acceptable. Decisions live in the `.sclb` (schema 10) with both
   content hashes (hash version and verify's field list kept), both code sides, who (OS
   user) and when (UTC). The hash covers the compared content (MC5CODE, SSBPART with only its
   excused own-number/alignment bytes normalized, LOCDATALEN; DB origin, positional layout
   and stored values; UDT shape; language and NAME/FAMILY/AUTHOR/VERSION), never member
   names, symbols, comments, titles, labels, ADDINFO, dates or stamps. The same content
   after another write stays accepted; either side changing, another hash version or
   another field list makes the row `to decide` again with "block changed". Only a copy an
   import/write of this `.sclb` recorded is used, not a newer hand verify of another
   project (a patch's verify names its backup as `orig` and still that copy as `new`).
   Step 6 is yellow `needs you` with `N blocks differ: compare and accept` while any
   differs undecided, green `done` with the accepted count once all are decided, and reports
   a gone or unreadable written copy instead of turning green. A block whose original is
   kept (schema 11 `keep_original`) shows as `original kept, not in the copy yet` when it still
   has a differing row (counted separately as `kept_not_written`; step 6 is yellow `needs you`
   with `N kept originals not written yet: write into STEP 7 again`, undecided first when both),
   is not to decide, and a kept equal block without a row leaves step 6 done with `N originals
   kept`; the HTML report and `status` count kept blocks briefly without reading the overview.
   `verify`, its exit code and
   the ledger keep the difference; the HTML report lists accepted blocks that still hold
   with who, when and why, others apart as `no longer valid`, and says when the copy could
   not be read and decisions were not checked. The same functions are the command line
   `sclbench accept-diff list|accept|withdraw` (`--reason`, `--expect HASH` over block,
   both side hashes and fields; `--json`; the list prints `missing` and `source failed`
   blocks and its JSON holds them) and `sclbench keep-original PLANT.sclb BLOCK [--reason]`
   / `--withdraw` / `list [--json]` (see "Keeping the original").
   On a differing FC or FB (to decide or accepted) `Keep the original` sits beside Compare
   and Accept; on a kept row `Put the original back now` sits beside the kept explanation.
   Either asks s7daemon for the `keep_original` dry run over the link and opens a
   confirmation in the panel (what happens, the sources cut and units left, the callers with
   `these can no longer be compiled by hand in STEP 7; sclbench's own writes still work`, the
   backup folder, a reason field, the action `Keep the original` / `Put the original back
   now` and Cancel). A refused dry run is shown whole in red and cannot be confirmed. While
   the keep runs (steps and progress as `write_build` sends them, about 17 s) no second start
   and no other write from the window is accepted; after success the summary and lists are
   read again and step 6 counts the kept original, the block leaving the differences; a
   failure shows its whole text in red with the backup folder and a `Copy the text` button.
   Without a running s7daemon, or with one of another pack (too old for `keep_original`), the
   button is greyed with the reason beside it and nothing is recorded silently. Under the
   differences `Kept originals` lists block, reason, who, local time and `Use the restored
   source again`, which withdraws the keep and says the restored source returns with the next
   write, nothing written now.
   A daemon gone during the write leaves "the copy is not verified ... may be
   half written" and a new copy offered. After a write by the daemon the build card folds
   the steps by hand under `Do it by hand in SIMATIC Manager`: they would read as still to do.
   Greyed with the reason on Linux, without the daemon (Start s7daemon), without the Manager,
   while the daemon runs something, or when it is of another pack.

**Keeping the original in one step.** `s7daemon-cli keep-original` (and the link op
`keep_original`) writes the `.sclb`'s kept original of an FC or FB into the copy it wrote last:
checks and dry-run plan (`sources` lists every source whose units are cut); backup of the whole
copy, every source's bytes and the sync files in `.<project>-s7backup`; the marker
`<sync>\.git\s7sync\keep-rollback-failed` written before the first change; every unit defining
the block cut out of every source in Sources (raw bytes staged for `add_source`, no compile; a
source with no units left is removed) with the same change in the sync source and base; the
original laid out from the `.sclb` in a fresh marked scratch copy and copied through the
online-restore path, scratch removed; a reread checks the block equals the original, no other
block changed, no source unit defines it and no new stamp conflict appeared (unreadable time
stamps fail); then generated text into the sync view, verify recorded into the ledger, sync
committed and the keep recorded last. The marker is removed after success or a verified return;
a run killed in between or a failed return leaves it and later writes into that copy refuse
with the backup folder and the marker file to delete. The request, progress, step and done
events and the lock are the same as `write_build`; a `backup` step names the backup folder
before the first change. GUI step 6 drives it through the link op `keep_original` (its dry
run fills the confirmation; the keep itself shows the steps and progress), and link protocol
2 makes a daemon of an older pack show as another pack, greyed with the update reason rather
than starting an op it does not know.

On Windows the top bar shows what s7daemon, the tray companion of SIMATIC Manager,
says (`crates/link`, `crates/gui/src/sys/daemon`), and its quick window's `0 More` → `E Project
evidence` holds the plant evidence kept in the project's `.sclb` (HMI panel backups and `.hmi` project databases added one
file at a time, the export beside the `.sclb`, and the line for an agent); its `menu` pipe and
Win32 menu carry the same rows (`4, 7, 8` under More with the same digits and working from the
main page, plus `E`; new command ids above `0x8000_0000`, old ids unchanged): a dot and a line (`STEP 7: Plant_A_R
(offline) · s7daemon`; green: it answers; amber: a run of it goes on; grey: not
running, or of another protocol: `s7daemon 0.2 (older: writing off)`), and in its
popover the daemon's version and time up, the Manager's projects, the one whose
`.sclb` is this project, its sync folder, and `Show s7daemon window`, `Open sync
folder`, `Start s7daemon` (when `s7daemon.exe` lies beside the GUI and does not
run). The GUI looks for the daemon at the start and every 5 s while its window has
the focus, on a thread of its own; while one answers it stays subscribed and each
`state` redraws the bar. The other way, the daemon's `9 Open in sclbench` starts
`sclbench-gui --open PATH [BLOCK]`: one GUI runs per session (the mutex
`Local\sclbench-gui`), so a second start hands its `open` to the first over
`\\.\pipe\sclbench-gui-<session>` and ends; the first opens that project (not
while a naming run or the chain goes on in the one shown) and that block in the
Workbench. On Linux there is no dot and no single instance.

## Platforms

The users run sclbench on their own Windows PC beside STEP 7 V5.x
(`x86_64-pc-windows-gnu`); Linux is the development host, where the STEP 7 steps
run in a Windows virtual machine. Both build and pass their tests; only command
lines, paths and markers are tested without Windows. Per-user files live in one
place per platform (`crates/cli/src/project/platform.rs`): settings (`llm.toml`,
`llm.key`, `vm.toml`) in `~/.config/sclbench/` or `%APPDATA%\sclbench\`, the reply
cache of `name` in `$XDG_CACHE_HOME/sclbench/llm` (else `~/.cache/sclbench/llm`) or
`%LOCALAPPDATA%\sclbench\cache\llm`; the Standard Library interface table sits beside
the cache (`sysif.txt` and `sysif.meta`). Paths shown or stored are plain (`C:\dir`,
never `\\?\C:\dir`): the prefix is dropped when the path is shorter than 260
UTF-16 code units, as Windows counts the limit.

The STEP 7 steps (`vm import|smoke|status`, `chain run`) run where `vm.toml`'s
`mode` says (`project/vm/site.rs`):

- `guest` (the Linux default) drives a VM through the qemu guest agent: files go
  through a shared folder, a scheduled task of the interactive user starts the job
  (COM cannot run in the agent's session 0). Each guest command writes a marker of
  its own first (`vm/guest.rs`; the reason is in its comment: qemu-ga reuses a
  stale status for a reused pid). A command the host gives up on is stopped and its
  status fetched.
- `local` (the Windows default; no `vm.toml` needed) runs as the current user on
  the paths as given, with working copies under `%LOCALAPPDATA%\sclbench\work`:
  the import and smoke test are `s7daemon-cli import-build` and `plcsim-smoke`
  over `s7com32.exe`; status runs in 32-bit PowerShell. Helpers running before a
  job (`s7sclapx`, `s7kafapx`, `s7wsvapx`, `s7tgtopx`, and the import's
  `s7daemon-cli`, `s7com32`) are the user's own editors or writes, so the job
  refuses and names them; `--kill-step7` stops them, as the guest mode always does.
- What imports a build is `s7daemon-cli import-build` over `s7com32.exe`; it is
  the only import (`vm import`, `chain run`, and the daemon's write call
  `ops::import_build` directly; an old PowerShell import setting in `vm.toml` is
  refused). The daemon's own write into STEP 7 follows `helper` in `s7daemon.ini`: `rust` (the default)
  drives STEP 7 through `s7com32.exe` (the C helpers when it is missing), `c` through the
  fallback one-shot helpers `s7read32.exe` and `s7write32.exe`. STEP 7 COM cannot open a
  project from a mapped or network drive (`Projects.Add` lists no programs), so
  `import_build` copies `--original`/`--other` from such a path to `import-work/staged`
  before copying blocks and removes the copy after the run; a VirtIO-FS share is
  reported as a fixed drive by Windows, so its file system name is checked as well
  as the drive type. `s7com32.exe` waits for the
  process of an editor a compile started to end (up to 15 s), and tries a
  `Compile()` once more after 5 s when the editor did not start.
- A job is guarded in both modes. Before it, the titled windows of the interactive
  session (`EnumWindows`: a dialog a process opens over its main window is another
  window) are classed by process (`vm/dialogs.rs`): `s7...apx`, `s7tgtopx`,
  `s7elonls64` and `SCSDialogX` block, others are only shown. A blocking one is
  closed (guest) or refused (local without `--kill-step7`). STEP 7 finding no
  licence key is named apart: closing the dialog helps nothing, so the job refuses
  and says to restart the machine and not to activate a trial key. `vm status`
  exits 1 on a blocking window.
- A stall (the log not growing and STEP 7's compilers `s7kafapx`/`s7sclapx`
  making no CPU progress for `stall_minutes`; a long `Compile()` call is work
  even when the log stands still, while a hidden modal dialog leaves the process
  alive but idle), the time limit or a cancel fetches the job's log, summary JSON
  and buffer into `--out`, closes the blocking windows, ends the process tree
  (`taskkill /T /F`) and fails, naming the log's last line and the likely cause.
  A stall whose JSON is whole (it parses and has `finished`) is a finished job
  without its end line: warned of and taken as done.
  A job ends on a line of its own script (`markers.rs`: `sclb-import-done`, and
  `HH:mm:ss done` after the smoke test's JSON), never on `Stop-Transcript`'s
  footer, which is written in the console's language.
- One writer into STEP 7 per session: s7daemon's tray runs, `s7daemon-cli
  export|import|compare` and a local `sclbench vm import` hold the mutex `Local\s7daemon-write` (`crates/link`,
  `lock.rs`; a file lock where there is no such mutex, for the tests), and a second
  is refused with `wait: <who> is writing <project>`. The channel between the GUI
  and the tray is a named pipe of the session (`\\.\pipe\s7daemon-<session id>`,
  `PIPE_REJECT_REMOTE_CLIENTS`, a DACL of the current user only, the first instance
  made with `FILE_FLAG_FIRST_PIPE_INSTANCE`), JSON lines; on Linux the same
  protocol runs over a Unix socket in the tests of both sides.
- The write right on `NotiFile.dat`/`RegFile.dat` is required; without it STEP 7
  waits 5 x 250 ms per file. `--fix-acl` changes nothing there, and the refusal
  prints the `icacls` line for an administrator.

The Windows pack ran once with STEP 7 (import, export, build, a local `vm import`).
The GUI opens natively since its shaders are compiled ahead
(`third_party/gpui-shaders.ps1`); under wine it panics at start (gpui finds no system
font). Children (the jobs, `docs --json`) get `CREATE_NO_WINDOW`, and a release GUI is
`windows_subsystem = "windows"`. A file is opened by `ShellExecuteExW`, not `cmd /C
start` (which reads `&`, `(`, `)` and `%` in a path as its own syntax), on a thread of
its own in a single-threaded COM apartment; one with no program gets Windows' "Open
with", else it is shown selected in its folder, and the card says so.
`tools/win_pack.py` cross-builds both exes and the 32-bit COM helpers and packs
them with a README.

## S7-1500 memory cards

An S7-1500 / PLCSIM Advanced memory card holds a `SIMATIC.S7S/OMSSTORE` store. `crates/s7card` reads an OMSSTORE
file as `&[u8]` (typed errors, no I/O): concatenated objects (`0xA6`, four-byte id, flags, `0xA3` attributes,
`0xA4` seven-byte link records, paired `0xA1 ... 0xA2` sub-objects, 34-byte `0xAF 0x20` footer). Values are framed
by type: bool and small fixed values, u16, 4/8/16-byte integers, 5/9-byte big-endian VLQ (04/05), subtype+VLQ blobs,
UTF-8 strings, keyed/fixed arrays, and `0x17` nested structs (`00 00 <class:2>` with tagged fields ended by `00`).
An unknown type is a typed error naming offset, id, flags and type; the parser never searches for the next header.
Block kind comes from class folders `000009FA` UDT, `00000A0E` DB, `00000A12` FB, `00000A13` FC, `00000A32` OB;
metadata `0x8169` gives the name, `0x9359` the number (RID low 16 bits when absent, as for UDTs), `0x935B` the
language (1 STL, 2 LAD_CLASSIC, 4 SCL, 5 DB, 201 Motion_DB; missing gives UDT). Metadata and body objects join by
their four-byte id, never by order.

Documents are recognized by the wrapped zlib prefix `98 00 00 02 78 7D <Adler-32 dictionary id>`. Decompression uses
pure Rust zlib (zlib-rs in `flate2`), selects the preset dictionary by that id, verifies the output Adler-32 trailer,
and limits output size. The dictionaries are LGPL-3.0-or-later and stay outside the repository: `sclbench card`
looks in `--dicts DIR`, else `card-dicts` in the cache folder beside `sysif.txt`; a file's form (whole, or one trailing
newline removed) is chosen so its Adler-32 matches the hex prefix of its name.

`sclbench card list FOLDER|IMAGE [--dicts DIR] [--json]` lists blocks (kind, number, name, language, networks) and
totals, or names the missing dictionary folder. A folder or a card image file (`.img`, MBR + FAT32 with VFAT long
names) is accepted. The image reader is pure Rust and read-only: it seeks and reads the FAT table and directory
clusters, then reads file data cluster by cluster, never copying the whole image into memory. Cluster loops,
out-of-range clusters, directory loops and truncated files are typed errors. A document that fails to decompress is
counted in `failed`, named with its block and reason, and does not stop the listing (exit 1); an unparsable file in a
non-block class is likewise counted and named. `sclbench card xml FOLDER|IMAGE OUT [--dicts DIR]` writes the
remaining documents to a new or empty `OUT`, at `OUT/<kind>/<number>_<safe name>/<document>.xml` with Windows-safe
names that cannot leave `OUT`, names the failed ones and exits 1 if any failed; the card is never written. Encrypted
or know-how-protected content is not opened and is only reported as such.

`sclbench card text FOLDER|IMAGE OUT [--dicts DIR]` renders DB, UDT, FB, FC and OB blocks from the decompressed XML documents
(`crates/s7card/src/text`, `roxmltree`, no I/O) into `OUT/DB/<number>_<safe name>.db`, `OUT/UDT/<number>_<safe name>.udt`,
and `OUT/{FB,FC,OB}/<number>_<safe name>.awl|.scl` (UTF-8, `\n`). ID paths that do not resolve, nested defaults without a
literal form, and unrendered networks (`LAD_CLASSIC`, `Motion_DB`, etc.) stay visible as `??ID:...??`, `??VALUE ...??`,
and `// ?? network N: <LANG> not rendered` and are counted. A bad document is named on stderr without stopping the export
and makes the command exit 1.

`sclbench card tags FOLDER|IMAGE [OUT.csv] [--json] [--dicts DIR]` reads PLC tag tables from class `00000003`
(attribute `0x9370` tag-table `<IdentContainer>` and attribute `0x9372` `<TagLineComments>` dictionary, different from
the block documents under the same ids), reading `<SimpleType>` element text as the data type (falling back to the
width word when absent) and keeping `<SimpleAccess/@Width>` separately. It prints a table, JSON with all comment
languages, or writes a CSV (`Address;Tag;Type;Description;Device;Sheet`) readable by `sclbench io import`; rows the
importer cannot hold (such as `LREAL`) are omitted from the CSV only and counted in the total. `io import` accepts
`TIMER` on `T` addresses and `COUNTER` on `C` addresses. Rows are sorted by area, byte, and bit; absent
`ByteNumber`/`BitNumber` default to `0`; malformed rows stay visible as `??...??`, and comments without `RefID`, orphan
comments, duplicate LIDs, and duplicate names are counted.

### Card projects in a .sclb

```sh
sclbench import --card FOLDER_OR_IMAGE PLANT.sclb
sclbench status PLANT.sclb [--json] [--paths]
sclbench export PLANT.sclb [DIR] [--dicts DIR]
sclbench build PLANT.sclb OUT --target tia [--dicts DIR]
```

A new project holds one immutable original. For a folder this is every regular file by
relative UTF-8 path, including files outside OMSSTORE. Links and special files are
refused. For an image it is every byte, including sectors outside the file system.
Treat the project as sensitive as the card. Import validates the stored inventory
before publishing the file and refuses an empty inventory or an existing destination.

**Storage decision.** Keep the schema 11 base tables and a distinct `meta.format`
(`sclbench S7-1500 card`). Only this variant has `card_chunk(path, part, bytes)`,
with zero-based 1 MiB pieces of the sole `card-folder` or `card-image` original.
A whole image may exceed SQLite's blob limit. The FAT reader seeks directly into
the pieces. Folder reads use the kept OMS prefix. Older Classic binaries reject the
header. Classic projects need no migration. The separate header matters because
some commands write evidence without ever looking for a STEP 7 program.

**Block decision.** A block is a view of a metadata/body pair joined by object ID.
Its local identity is original, class and four-byte ID. Keep number, language, name,
comments and network coverage as attributes. Recompute text with the installed
reader and external dictionaries. Never invent MC7 or persist generated source as
an original. Status shows inventory without dictionaries. Export writes the existing
card text layout plus `INDEX.md` into a fresh or empty folder. Protected content stays
opaque. Unknowns, unrendered networks and failed documents limit what can be claimed.

**TIA build.** The stored folder or image feeds the same writer as `card build`.
With the same dictionaries, the files match byte for byte, including source order,
interface files, notes, tags, device selection and reasons for leaving blocks out.
The original path is only provenance. A card build requires an explicit output
folder and `--target tia`. The only additional option is `--dicts DIR`.

**Command boundary.** Other project commands currently refuse with
`S7-1500 card project: only status, export, docs and build --target tia are supported`. Refresh needs a
future export ownership check. Keep Classic lift, MC7 verification, patch, merge,
keep-original and STEP 7 builds unavailable even after more card commands arrive.
Their eventual diagnostic should say `requires a STEP 7 Classic project`.

**Planned layers.** Share docs and IO originals, compare PLC tags with IO by
address and type and show disagreements in evidence and HTML reports. Preserve
existing names and comments as evidence. Use proposals for missing names,
descriptions and explicit aliases, anchored to object and member IDs with their
original spelling and type checked before application. A rename must account for
references. Keep edits as revisions against a fingerprint of their source and
interface.
Compare two cards by class and number with name and interface evidence, reporting
ambiguous matches and opaque content separately. IDs are local to a card. Equal
renderings alone cannot prove equal programs.

## Not built

Everything below was designed and has no code. It is kept as it was planned; the
owner decides what stays a plan. Nothing outside this section may rely on it.

**WinCC flexible `.hmi` project databases and other ProSave formats.** Reading,
keeping and showing a `.hmi` project database is built for tags, alarms, their
texts, text lists and project languages: `sclbench hmi show FILE.hmi [--json]`
lists them read only, and `sclbench hmi add PLANT.sclb FILE.hmi` keeps the whole
file as `hmi-project`. Project screen layouts and constant tag limits are
available in `hmi show` only. LOB-stored
language texts are not read, Siemens system message texts are counted only, and
`hmi dump` and `hmi extract` do not use a kept `.hmi` yet (they name it as kept
and not used); export and context show its evidence through the same matcher as
a `.fwx`, with comments as rank 6 evidence and differences quoted from both
sources, and `hmi propose` names from its tags through the same checks as a
`.fwx`, showing comments beside its lines only as evidence. Reading a ProSave backup of a panel other than the
supported OP277 flash-image format is not built. Export the panel to `PDATA.FWX`
(or a supported OP277 ProSave `.psb` backup) for the other HMI commands.

**Workspace job** (the replacement of the text-sync tool: split, validate, build
monolith, call graph). Commands that do not exist: `validate [<view>]`, `graph`,
`build --monolith` (one source for all blocks), `diff`/`apply`/`restore` as
commands of their own (`view --diff`, `--apply`, `--restore` do it),
`blocks [--unused] [--unmatched]`, `exclude`/`include`, `next`, `show <block>`,
`anonymize --out DIR` (an anonymous copy for fixtures and pairs), `ui`. STL
sources for the blocks a build copies.

**Import by file.** `import` flags that take an upload and an offline text export
by file (`--upload FILE --offline FILE`, also `--sources`, `--symbols`) and warn
when a file looks like the other kind (positional interface names, no comments).
File names would not matter, only which file is the upload and which offline.
Today the offline project is a second `.sclb` or folder.

**Block origin.** Every block gets an origin with its evidence: `scl`, `stl`,
`lad/fbd`, `std-lib`, `unknown`, from the block's language attribute, else compiler
fingerprints (SCL prologue and ENO handling, L-stack temporaries, fixed loop and
CASE patterns), else the user. Recovery by origin: lifter then names for `scl`,
names and comments only for `stl`, none for `std-lib`. Only the language flag
exists. Interfaces are shared across languages (the formal parameter names of an
STL FC are the names an SCL caller uses), so naming follows the call graph
bottom-up whatever the language.

**Sources as evidence (rank 4).** Sources matched against offline blocks (AWL by
normalized text, SCL by interface layout and control-flow fingerprint until an
SCL to STL emitter allows an exact comparison); duplicates by hash, copies and old
versions flagged; a matching SCL source with its upload block is a training pair.
An SCL to STL emitter built from templates seen in pairs would check lifted SCL
without the Siemens compiler. Pairs compiled on request with chosen options would
fill the idiom catalog by compiler version and options.

**Unused blocks.** Reachability from all OBs over direct calls (`CALL`, `UC`, `CC`),
instance DBs and DB accesses: code blocks not reachable are marked `unused`, DBs
without references `unreferenced` (HMI and communication partners read DBs the
code never touches), blocks that indirect calls or DB numbers from memory could
reach are marked as such. Marked blocks could be excluded from views and builds on
request, as a layer. (`vars` and `symbols` say `unused` today, by their own count.)

**Missing materials.** A stored list of requests for the user or the customer: IO
addresses used in code with no entry in IO truth or the table, IO truth entries
never used, analog channels with unknown range (unless scaling calls reveal it),
blocks called or DBs opened that are not in the upload, conflicts between symbol
sources, agents' questions. Each with what is missing, where seen, a priority from
how much depends on it, a status `open`, `answered` or `not available` (an answer
becomes evidence with source `user`; `not available` stops the request coming back),
shown by `status`, rendered as `MISSING.md` and exported for the customer.
Commands `missing [--format md|csv]` and `answer <id>`. Built: the `next` lines of
`status` asking for an IO list and for documents, and `io check`.

**Symbol profiles.** Several symbol tables side by side, a view rendered with one:
`original` (the exported `.sdf` as it came), `io`, `anon` (anonymized names,
comments stripped), `recovered`; `view --symbols PROFILE --out DIR`; `symbols
list|import|derive`. Where no name is known the absolute address and positional name
are shown and no name is synthesized. Today a view renders the project's names.

**Project settings and decisions.** Settings stored in the project with a scope
(project, source file, block), a value, a source (`user`, `detected`) and a reason,
narrower scopes overriding wider ones, rendered as `.sclbench/project.toml` and
edited through `view --diff`/`--apply` or `sclbench config`: a naming convention for
new names (style, language, length), a comment language (translations as a comment
layer, the originals kept), the user's choice of SCL compiler options per project,
source or block (the options the code shows are detected per block and proposed),
accepted source per block, excluded blocks.

**Agents.** The project found upwards from the current directory by `.sclb` or
`.sclbench/view.toml`; `status` asking for comments not in the project language and
symbol conflicts; an MCP server as a thin wrapper over the same commands. `context`
with IO, related document excerpts and names of neighbours. `AGENTS.md` and
`MISSING.md` written into a view. Whether `project lift` should put the symbol
table's own names into lifted SCL as a build does is open.

**GUI.** The familiar layout: a project tree on the left following the SIMATIC
Manager structure (project, program, Sources, Blocks, Symbols), own icons and
wording. The Guide and Workbench exist; the tree does not.

**Readers.** Symbols, hardware and NetPro read from the project folder instead of
`.sdf` and `.cfg` exports. The open-source readers known to us are LGPL; their code
is not read when writing ours. An address the table names twice stays an address,
and two symbols the layer gives one name are not refused before the import.

**Open question.** Which interface names does a generated source of uploaded blocks
show exactly, and what survives in block headers? Needs a real upload export.
