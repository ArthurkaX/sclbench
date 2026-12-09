# sclbench design (draft)

## Goal

One Windows/Linux binary for SIMATIC S7 Classic (300/400) code. The work is
collecting every piece of evidence about a plant and turning it into a
readable, maintainable project where each name and comment says where it came
from.

Two jobs on one project store:

1. **Workspace** — what awl-text-sync does today: turn STEP 7 text exports
   into per-block files under git, validate edits, build import sources.
2. **Recovery** — turn STL of blocks uploaded from a PLC (originally written
   in SCL, sources lost) back into SCL: first structure with neutral names
   (`IN0`, `STAT3`, `TEMP5`), then meaningful names and comments proposed by
   an LLM agent and accepted by the user.

Priority: AWL/STL projects first, then STL → anonymous SCL, then agent work
on names and comments. Classic → TIA migration is out of scope for now.

## Inputs

The user hands over whatever exists, as it is. Only the upload is required.

A STEP 7 project usually holds several PLCs. The unit of work is the S7
program of one CPU: it has its own Blocks, Sources and symbol table. One
`.sclb` holds one plant (one STEP 7 project) with all its programs, so the
tree follows SIMATIC Manager (project → station → CPU → S7 program) and
links between PLCs can be analyzed in one place. Documents usually describe
the whole plant and belong to the project.

```
intake/
  project/           the STEP 7 project folder (.s7p and subfolders), if any
  docs/              plant descriptions, operator manuals, anything readable
  symbols/           IO truth shared by several PLCs (one IO list for the plant)
  <plc>/             one folder per S7 program, a short name chosen by the user
    upload/ALL.AWL   all blocks uploaded from the PLC: no names, current DB values
    offline/ALL.AWL  all blocks of the offline program: names and comments
    offline/*.sdf    the program's symbol table
    sources/         the program's Sources folder, noise and old versions included
    symbols/         IO truth for this PLC (wiring diagrams, lists)
    hw/              HW Config export (.cfg): modules, addresses, DP slaves,
                     analog ranges; connection table (NetPro) in any form
```

Connections between PLCs are configured in NetPro and are not part of any
block export; the code only shows connection IDs. Without `hw/` they are a
missing-materials request.

STL comes with English or German mnemonics depending on the export setting;
both are parsed.

There is a `<plc>/` folder even when the plant has a single PLC. Station,
CPU and program names as they are in STEP 7 are recorded in the project, not
in folder names. An H system is one program; multicomputing CPUs in one rack
are separate programs.

File names do not matter; what matters is which file is the upload and which
is offline. Today `sclbench import --step7 DIR PLANT.sclb` keeps one STEP 7
project folder whole; an offline project is a second `.sclb` (or folder) given to
`verify --reconcile` and to `--names-from` (see "Offline against upload"). Planned,
not built: `import` flags that take an upload and an offline text export by file
(`--upload FILE --offline FILE`) and warn when a file looks like the other kind
(positional interface names, no comments).

Exports are made the same way as for awl-text-sync: "Generate source" over
all blocks into one AWL file, plus the `.sdf` when there is one.

"Generate source" silently skips every block compiled from SCL, in the
offline program and in the upload alike: the language flag is part of the
block header and survives the download to the CPU. ALL.AWL therefore holds
only STL/LAD/FBD blocks, DBs, OBs and (offline only) UDTs; the SCL blocks,
which are the ones worth recovering, are missing from it. Their STL comes
from the project folder itself (below). Without it, every block referenced
by a call or an instance DB but absent from ALL.AWL is listed, and those
with an SCL source in `sources/` are marked as such rather than as missing.

When the STEP 7 project folder is available (`intake/project/`, the folder
with the `.s7p` file, copied while SIMATIC Manager is closed), it is the
richest input. Each block folder (`ombstx/offline/<id>/`) keeps every block
as dBase records: the MC7 code, the interface (types only for uploaded
blocks, which is where the positional names IN0/TEMP3 of an upload come
from), and for offline blocks names, comments and the block language. An
upload done into a project lands there as its own block folder with code
and interface only, SCL blocks included. The MC7 decoder is our own work,
built against the STL that "Generate source" writes for the same blocks;
STL blocks with both forms are the oracle, SCL blocks are what it serves.
Sources in the project (`s7asrcom/`) are read as well and are the same
kind of evidence as `sources/`.

The upload holds no UDTs: the compiler expands them into plain STRUCTs.
A UDT only exists in source, so restoring one never changes the compiled
block; it is a readability decision like a name. Candidates come from
repeated identical layouts (same field types, nesting and array bounds,
initial values ignored) across DBs, interfaces and `ARRAY OF STRUCT`
elements, and from the same layout on both sides of a parameter. Each
candidate is a hypothesis with its evidence; when the offline UDTs exist
they are the truth to measure the inference against. The export's INDEX.md
("Same layouts") lists each layout lying in two places or more and splits
its places by evidence: the ones the code passes into each other (an
actual to its STRUCT formal, a block move `SFC20`/`BLKMOV` from one to the
other, an assignment of the whole STRUCT in lifted SCL, directly or through
one another: `L3a`), each pair with the calls or statements that pass it,
against the ones alike in types only, which may mean something else (two
setpoint records of four REALs). A STL block's move or copy by pointer is
not read yet.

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
| 6    | documents                      | equipment names, modes, sequences         |
| 7    | agent proposals                | guesses, each with its reasoning          |

### Offline against upload

Every block is compared after names are reduced to positional ones, the way
an upload shows them:

| Result                                   | Action                                         |
|------------------------------------------|------------------------------------------------|
| code equal                               | offline is the truth, names carry over 1:1     |
| DB structure equal, values differ        | structure and names from offline, current values from upload as an `actual` layer (setpoints, recipes) |
| code differs                             | logic from upload, offline names as hints      |
| only in upload                           | recovery: lifter, then agent                   |
| only in offline                          | not loaded: noise or unfinished work, flagged  |

`sclbench verify OFFLINE UPLOAD --reconcile` reads a pair in this role (a flag,
not a subcommand: the arguments and the comparison engine are those of the
rebuild check, only the classes and the exit code differ). Classes: code equal,
code differs, DB equal, DB actual values (structure equal, live values differ:
listed, not a failure), DB layout differs, only offline, only upload, and UDTs
only offline as a count of their own (a PLC holds none). Exit 1 only for code
differs, DB layout differs and only upload. A code block only on one side whose
code and local data length equal those of one only on the other is shown as
"possibly renumbered", never as a match. Differing blocks show both sides'
code timestamps ("newer by date" — evidence, not proof, as a block can be
compiled again unchanged). `--html FILE` writes a self-contained HTML
reconcile report with per-class tables, dates, sizes, expandable side-by-side
STL, and changed DB values.

`sclbench import --step7 OFFLINE PLANT.sclb --role offline` stores the offline
project alongside the upload (`step7-offline`, replaceable with `--replace`).
`sclbench merge status|set|unset|report` records per-block merge decisions
(`offline`, `upload`, `merged-db`, `drop`) in `merge_decision` (schema 8),
enforcing class rules and FB/instance-DB coupling, and marks decisions `stale`
if either project is re-imported with changed block hashes or the block's class no
longer allows the choice. `sclbench merge build`
writes STEP 7 import sources (`order.txt`, `.scl`, `.awl`, `Symbols.sdf`) relative
to a copy of the offline project, adding `copy-other`, `generate-other`, and `drop`
verbs for blocks taken from the upload or removed; `merge status` and `merge build`
refuse a kept block that uses a dropped one, or one taken from the other side whose
interface differs (calls and DBs as decoded from MC7).
The sources it writes compile in the merged project, not in the upload: the upload's
blocks are lifted under the offline project's names wherever the interfaces are equal
(as `--names-from`), with the offline UDTs and the merged symbol table (offline rows win,
so an address is typed as the offline table types it); an instance DB marked `merged-db`
whose FB is taken from the upload follows its FB (written from the upload's source, or
`copy-other`); and `generate-other` covers, besides what a source names, the FBs a
generated FB holds as multi-instances; a kept instance DB of a generated FB that a source names
compiles from its source after the FB and its original goes back (`original`).

The merged project is made in STEP 7 from a copy of the offline project:
`sclbench vm import --original OFFLINE --other UPLOAD --build OUT --fetch MERGED`
(`import_build.ps1 -Other`; `--other` is required by a merged build and refused by any other,
checked on the host: a merged build is one with the three verbs or whose `order.txt` begins with
merge build's own first line, as one taking blocks from the upload only as sources still needs
the upload for a source that fails). The upload project is only read: `copy-other` blocks are
removed from the copy and copied from it before anything compiles (an instance DB after its
FB), `generate-other` blocks too, then compiled from their generated sources for the SCL that
names them and put back from the upload at the end, and `drop` blocks are removed after every
compile. A failed source's block comes back from the upload, the side the build took it from.
`import.json` gives each block its verb beside the outcome.

`sclbench merge verify PLANT.sclb MERGED` checks the fetched project against the decisions:
the project they describe is put together from the stored originals (each block from the
side it was taken from; a merged DB is the offline block with the upload's values; a dropped
block absent) and compared with the merged one by `verify`'s comparer. One line per block
(block, choice, `equal` | `differs` FIELDS | `missing` | `unexpected`), exit 1 on any that
is not equal. Verifying the offline project itself as the merged one lists exactly the
blocks not taken from it: those taken from the upload and the merged DBs differ, those only
in the upload are missing.

`--names-from FOLDER|PROJECT[:FOLDER]` (on `project stl`, `project lift` and
`project verify`) is the other use of an offline project: a block of an upload
that keeps no declaration text takes the names of the offline block of the same
kind and number whose interface matches (equal records, or equal decoded layout
under the pad and DB encoding rules `verify` uses). FOLDER is a block folder of
the same project, PROJECT another project's folder or `.sclb`. A block whose code
differs gets the names too, as they refer to the interface.

An offline block compiled from SCL exports as STL with names, so the lifter
gives named SCL even when the SCL source is lost.

### Sources

Sources are matched against offline blocks (which carry names), not against
the anonymous upload: AWL sources by normalized text, SCL sources by interface
layout and control-flow fingerprint until an SCL → STL emitter allows an exact
comparison. Duplicates by hash, copies and old versions are flagged. A
matching SCL source together with its upload block is also a ready training
pair.

### Block origin

Blocks of one program come from different languages and call each other
across them: an SCL block calls an FC written by hand in STL, an STL block
calls an SCL FC. Hand-written STL blocks usually have no file in Sources;
their source is the offline block itself.

Each block gets an origin, with the evidence for it:

| Origin     | Truth                         | Recovery                         |
|------------|-------------------------------|----------------------------------|
| `scl`      | SCL source, else lifted SCL   | lifter, then names               |
| `stl`      | the STL block (offline or upload) | names and comments only, no lifting |
| `lad/fbd`  | the STL block                 | as `stl`                         |
| `std-lib`  | library interface             | none, names are known            |
| `unknown`  | the STL block                 | decided by the user              |

Origin comes from the block's language attribute when the export carries it,
otherwise from compiler fingerprints (SCL prologue and ENO handling, L-stack
temporaries, its fixed loop and CASE patterns), otherwise from the user.

Interfaces are shared across languages: the formal parameter names of an STL
FC are the names an SCL caller uses, so naming follows the call graph
bottom-up whatever the language. The call graph has no cycles, so a build
orders UDTs first, then blocks in topological call order, an instance DB
after its FB; a block that does not lift is copied as the project holds it
(`sclbench build`).

### Source pairs

The most valuable material is an SCL source together with the STL compiled
from it, both with real names. Names do not change the compiled code: the
SCL compiler addresses locals by interface position and globals by address.
So nothing in the core keys on names. Code is held with operands resolved to
interface section and position or to absolute addresses; names are a layer.

Normalizing a named block the way an upload looks (positional interface
names, absolute addresses, no comments) must give the upload text exactly,
DB values aside. This is checked against real uploads and is the basis for
both matching and anonymization.

A pair is used three times:

- **idioms**: normalized STL against SCL structure feeds the idiom catalog
  and the lifter;
- **lifter test**: lifting the named STL and comparing with the SCL source
  gives readable diffs;
- **naming benchmark**: the real names are the expected answers when an agent
  names the normalized block.

Compiled code also depends on the SCL compiler version and options (object
code optimization, array bound checks, OK flag, debug info). The idiom
catalog is keyed by them, and options visible in the code (bound checks,
OK flag handling) are recorded per block. Pairs compiled on request with
chosen options fill the catalog systematically.

Pairs from real projects stay outside the repository with their names.

### Unused blocks

Both the upload and the offline project often hold old blocks that are never
called. Reachability is computed from all OBs over direct calls (`CALL`,
`UC`, `CC`), instance DBs and DB accesses:

- code blocks not reachable from any OB are marked `unused`;
- DBs without references in code are marked `unreferenced`, not `unused`:
  HMI and communication partners read DBs the code never touches;
- indirect calls and DB numbers taken from memory make the analysis
  incomplete; blocks that could be reached that way are marked as such.

Marked blocks can be excluded from views and builds on request. Exclusion is
a layer; the original stays.

### Missing materials

The picture is rarely complete, and sclbench says what is missing instead of
guessing quietly. It keeps a list of requests for the user or the customer
(built so far: the `next` lines of `status` asking for an IO list and for documents;
the rest of this section, the stored requests with priority and status and `MISSING.md`,
is planned):

- IO addresses used in code with no entry in IO truth or the symbol table,
  with the places they are used;
- IO truth entries never used in code: spare channels or a wrong address;
- analog channels with unknown range, unless scaling calls in the code reveal
  it;
- blocks called or DBs opened that are not in the upload: the upload is
  incomplete;
- conflicts between symbol sources;
- questions from agents, such as which unit a low-confidence name belongs to.

Each request records what is missing, where it was seen, a priority from how
much depends on it (an IO used in many blocks, an input that names a whole
FB), and a status: `open`, `answered`, `not available`. An answer becomes
evidence with source `user`; `not available` stops the request from coming
back. The list is shown by `status`, rendered as `MISSING.md` in views and
exported for sending to the customer.

### Asked for at intake

Right after an upload is opened, sclbench asks the user for two things a
reverse run cannot recover from the bytes:

- **The IO table to fill.** `sclbench io template PLANT.sclb OUT.csv` writes
  every I/Q/PI/PQ address the code uses, sorted by area then address, one
  row each: `Address`, `Tag` and `Description` (empty, for the user), then
  for reference `Type` (as the code reads it: bit, byte, word, dword),
  `Symbol now` and `Comment now` (the upload's symbol table, if it has
  one), `Used in` (the first five blocks using it, then `+N more`). The
  user fills `Tag` and `Description` from wiring diagrams, the IO list of
  the panel builder or the plant itself, and gives it back with `io import`:
  the same header reads back without --sheet-cols, a row left empty is no
  skipped row and no row that needs a name, and the reference columns are
  ignored. The file is CSV with `;`, a UTF-8 BOM, CRLF line ends and a
  field quoted when it holds the separator, so Excel opens it with
  Cyrillic and umlauts intact.
- **Manuals and descriptions as text.** `sclbench docs PLANT.sclb add
  FILE...` keeps plant descriptions, operator manuals, function
  descriptions and alarm lists in the project as originals (UTF-8, UTF-16
  or cp1251/cp1252, read like an IO list). Text only: a PDF or Word file is
  refused with the way to get text (Word: Save As plain text; PDF: copy the
  text, or `pdftotext`). `docs PLANT.sclb` lists them. `export` writes them
  as `docs/` of the agent's folder (UTF-8), INDEX.md names them, and the
  `--agent` prompt tells the model to search them for equipment names,
  modes and sequences (evidence rank 6: a name from a document says which
  file and line in its why).

`status` lists both as a `next` line while they are missing (no IO list
imported; no documents). The `not available` status of a request (see
"Missing materials") is not built: the lines stay until a list or a document is kept.

## Project model

The project is one SQLite file, `<name>.sclb`, and the source of truth.

- The **originals** (upload, offline export, sources, symbol tables,
  documents, each with its encoding) are stored once and never changed.
  An original is a file set: a STEP 7 project folder is kept whole, every
  file by its path relative to the folder (`sclbench import --step7 DIR
  plant.sclb`), and the readers parse the stored copy exactly as the
  folder, so a better reader later reads more out of the same bytes. What
  is derived from the originals by rules (decoded STL, lifted SCL) is not
  stored; it is computed again by the version at hand. Every command that
  takes a STEP 7 project folder also takes a `.sclb`.
- Everything learned or decided later is a **layer** over them: block
  matches, symbol tables, variable names, comments, cross references, lifted
  SCL, actual values, exclusions. Each row records where it came from (`sdf`,
  `io-truth`, `offline`, `user`, `agent`, `std-lib`, `rules@<version>`) and
  its status (`proposed`, `accepted`, `rejected`; `replaced` for a name
  accepted until another was, `withdrawn` for a proposal its author took
  back undecided, alone or for a newer one it then names).
- A block is identified by program, type and number; a variable by its
  block and interface position or by its address; names are a layer.
  The name layer (schema 4: 3 added `superseded_by`, 4 a symbol's
  `data_type`; 6 a batch on each decision and the row an acceptance
  replaced; 7 when the decision was made) keys a variable by block folder, block and
  positional name (`STAT3`, `IN0`: the name STEP 7 gives it without a
  declaration text). An accepted name renames the declaration and every
  access in the decoded STL and the lifted SCL, of the block and of its
  callers; the logic and the originals stay as they are. A member of a
  STRUCT (or of an ARRAY OF STRUCT element) is keyed by its positional path
  without indices (`STAT2.STAT17.STAT18`) and named by its leaf alone; a
  member name is unique among its siblings. An FB's instance DBs show its
  variables and members under the layer's names too.
- The program's symbols are variables of the block `SYMBOLS` in the same
  layer, keyed by the address as the symbol table spells it (`M 10.3`,
  `PIW 256`, `FB 315`, `DB 15`): every I/Q/M/PI/PQ address, timer, counter
  and FC/FB/DB the code uses or the table names, and any such address an
  agent names from the wiring before a block uses it. An accepted name
  stands in place of the table's in the STL; in lifted SCL it stands
  quoted in place of the address (`"pump_on" := TRUE`,
  `"Conveyor"."ConveyorData"(..)`, `"ConveyorData".total`). `project lift`
  and the view put only the layer's names into lifted SCL; a build puts the
  table's own names in too where the layer gives none, as it compiles with
  the table imported (whether `project lift` should is still open). A name that reads as an
  address (`M10`, `t1`, `DB5`) is refused for any variable: an SCL source
  naming a variable so compiles to no block.
- Every change is kept in a history table.

### Edits (maintenance after the closure)

Once a plant runs on the rebuilt project, its owner maintains it: a comment,
a constant (a setpoint limit), a line of code, an initial value of a DB. The
change is made on the source a build writes, not on the blocks or the
originals, and kept in the `.sclb` as an **edit** (schema 9, table
`block_edit`), decided so:

- An edit is the whole text of one block's source: the lifted SCL of an FC
  or FB (its `.scl`) or the source of a DB or UDT (its `.awl`), as `build`
  writes them, LF line ends in the store. Only a block the build writes a
  source for can be edited; a copied block (not lifted, STL, an OB, a DB
  copied for its values) has no text sclbench owns, and is refused. A
  block's text, not a diff: what the owner sees in the build folder is what
  is kept, and STEP 7 compiles exactly that.
- The table is append-only, like the history: each edit is a new row; the
  newest row of a block is in force; a row without text takes the block
  back to the generated source. The rows before are the block's versions,
  and each also goes into `history` (`edit`, `edit-revert`). The originals
  and the name layer stay as they are.
- `build` writes the edit in force in place of the generated text (cp1252,
  CRLF, long lines broken as every file), says `edit` per block in its
  report and `N of them from edits` in its summary; `build --patch BASE`
  then compiles it and what names it, as for any changed source. The edit
  is used whatever the build generates now. An edit of a block the build
  copies now, or holds no more (a UDT the calls no longer synthesize under
  that number), is not built, and the report says so per edit.
- A source BASE's import refused leaves the original in the project while
  its text is BASE's own, so the patch compiles it again, with what names
  it, changed or not, and says so per block with the import's note. The
  import's result is looked up in one place, `BASE/<plc>/import.json`:
  `import_build.ps1` writes it there when it imports that folder, and `vm
  import` (and so `chain`) copies the summary it fetched back into the
  `--build` it imported, unless the script stopped with an error (nothing
  was imported then). The run ledger is not asked: its import runs do not
  name the build folder. Only the outcome `failed` counts: `put-back` is
  how a generated block and its instance DB go back by design. A failed
  block with no source in this build is named too. Without the file (a
  build not imported, imported before this rule or from another copy of
  its folder) the report says so and the patch takes what changed, as
  before; copying the import's summary there by hand is enough. A build
  writing a folder's files otherwise removes the folder's file, which
  described the import of the earlier build; one writing them unchanged
  keeps it.
- Each edit keeps the generated text it was made over (`base`). A build
  generating another text for that block (a name accepted since, a better
  lifter) builds the edit as stored and reports it as made over another
  generated text: the owner compares `edit --show-base` with
  `--show-generated` and edits again or takes it back. A name accepted after
  an edit therefore does not reach that block's own text until then; its
  callers still get it.
- Checks before an edit is kept are structural, as STEP 7 is the compiler:
  one block of the block's kind, named by number or as the generated source
  names it, its sections and statements closed (`VAR_INPUT`…`END_VAR`,
  `IF`…`END_IF`, `STRUCT`…`END_STRUCT`, brackets), its declarations read,
  nothing outside it but blanks, `//` comments and an option line. A source
  STEP 7 still refuses fails in the import, which puts the block of the
  project it copied back, and the next edit corrects it. `(* *)` comments are
  read as S7-SCL reads them with its default "Permit nested comments" (they
  nest, and `//` in one hides the rest of its line); a compiler with that
  setting off is unverified, and there is no option for it.
- The generated text (for the checks, `base`, `--show-generated`) is what
  `build` writes, and a block's text depends on the whole program: the
  UDTs the calls show, the member names of a DB passed whole, the names
  left out of a copied block, the cycles (an FB compiled first from a stub
  of its declarations). So `edit` prepares and builds the program as
  `build` does, every FC and FB lifted several times (seconds on a hundred
  blocks, minutes on a thousand), and lifting one block alone would give
  another text. `--build DIR` reads it from a build of the same `.sclb`
  already written instead, with no lift: its record names the `.sclb` and
  the same `--proposed`, the block's last line in `order.txt` is its own
  source (not `copy`, `library`, `generate`, nor a DB put back), and the
  file still has the hash the build wrote. A build that took one of the
  block's edits holds that edit's text; its `base` is the generated text
  then. A build older than the names gives an older text: the next build
  reports the edit as made over another generated text.
- What the build derives from an FB's declarations follows its edit: the
  stub an FB of a cycle compiles first from is the edit cut at its `BEGIN`
  (a `LABEL` section left out), not the lifted declarations, which the
  instance DBs and the readers compiled between would have taken; an
  instance DB's source leaves out the value of a variable the edit (of its
  FB, or of the FB of a multi-instance in it) no longer declares with the
  same name and type, which then takes the FB's initial value, while every
  other value stays the plant's; `generate` and the patch follow the
  edit's text, which names what the FB names. A variable the generated
  declarations do not show is kept: only a change seen leaves a value out.
  The text `edit` checks a block against is built with the other blocks'
  edits in force, as `build` writes it.
- A UDT's edit reaches the same way what holds it: a DB's values (a global
  DB with a member of the UDT or an array of it, a DB of the UDT itself, an
  instance DB whose FB declares it, a UDT holding the UDT) are compared
  member by member through the edited declaration, not by the type's name,
  and a value whose member the edit removed or retyped is left out (the
  report's `values of P left out`, as for an FB). The patch compiles the
  UDT, every source naming it, and through `needs` what names those. A UDT
  the build writes itself (from a DB's layout, or synthesized from the
  calls) is edited as a block of the folder is.
- A copied block keeps the interface it was compiled with: STEP 7 takes it
  over as the project holds it, and a call to parameters laid out otherwise,
  or an access to a member moved, is wrong code with a time stamp conflict
  at best. So `build` refuses (exit 1, nothing written) when an edit changes
  what a copied block was compiled against: the parameters of an FB or FC
  it names (IN, OUT, IN_OUT by section, type and order, an FC's return
  type; a parameter renamed or an initial value moves nothing in MC7 and is
  no change), the members of a UDT it names, the variables of an FB
  whose instance DB is copied, the layout of an FB it holds as a
  multi-instance, or the variables of a DB it names that the edit moves,
  where its code reads them. A copied FB holding a multi-instance of an FB
  the edit lays out otherwise (a static appended too: the multi-instance
  grows), or of a copied FB holding one, keeps the old offsets of its
  statics after it and the old layout inside it; the report names it with
  the static (`FB10 copied FB20 (STAT1)`). A copy's declarations are read
  as decoded (its text is a listing, no source), and its instance DBs,
  copied with it, move as any DB below. A DB's variables move from the
  first one the edit lays out otherwise (its type or place, one removed;
  one holding a UDT or a multi-instance whose FB the edit lays out
  otherwise, an append included) to the end of the old layout: the edit of
  an instance DB's FB (a copied FB too, by the UDTs and multi-instances
  its decoded declarations hold), of the UDT a DB is of or one its
  variables hold, of a global DB's own STRUCT; an edit declaring the DB of another type moves
  all of it (an instance DB's own edit naming another FB or a STRUCT of its own too), one
  appending moves nothing. The copy's code is decoded (the
  typed instructions, not the listing) and every place it reaches a DB is
  taken: `DB220.DBX 2.0`, a bare `DBW 4` through the `OPN DB` before it
  (kept across networks and followed over the jumps: at a label, what
  every jump there and the way before it leave open, at each entry of a
  jump list what its `JL` leaves open; a jump the listing
  does not resolve adds the entry's and one not known, an instruction not
  decoded, which may jump to any, one not known everywhere), an ANY by
  its span.
  It is stale when one falls at or past the first moved bit, and,
  conservatively, when the code does not show the byte or the DB: an
  address through a register or memory (`DBW [AR1,P#0.0]`), a pointer
  taken (`P#DB220.DBX 4.0`), the DB passed whole, `L DBLG`, a bare access
  opened by a number the code computes (`OPN DB [LW 4]`), an instruction
  not decoded; a block whose code the build cannot read is stale too. The report names each copy with the
  addresses that hit (four, the others counted) and the variable the move
  starts at (holdout D: OB1 reads `DBX 2.0`, `DBX 2.1` and `DBW 4` of an
  instance DB, outputs before the statics that hold the UDT edited, and is
  no longer refused). A view (`Data_view AT Data`) holds no bytes and
  moves nothing. A bare access with no `OPN` before it reads the DB the
  block was entered with (an STL FC: `OPN DB 220; UC FC 5`, FC5 `L DBW
  18`; the DI of an FC's caller too, and an FB's absolute `DIW 4`, which
  reads its own instance only as a caller doing `CALL FB 5, DB 5` leaves
  it and a global DB after `OPN DI 220; UC FB 5`, where through AR2 or
  `L DINO` it is the FB's own instance wherever it lies), one after `OPN #dbp` or `OPN DB
  [#dbp]` the DB a caller passes for that BLOCK_DB formal; the build
  follows both from the callers. A copied caller's code says what each
  call enters its callee with, as the CALL frame leaves the registers
  (`mc7` frames: an FC's staging may open its actuals' DBs, an FB's
  enters with the caller's DI in DB and leaves its instance open, a bare
  `UC`/`CC` keeps both), through the caller's own entry, over every copy
  to a fixpoint; a source, a copy whose code is not read and a
  multi-instance call are taken to enter each block they name with any
  moved DB they name, their instance DBs that move, or, for a source
  computing one (`WORD_TO_BLOCK_DB`), a DB not shown, but a source an FB
  in DI only with that FB's instance DBs that move and its own (SCL opens
  DI only by a call; a DB or a UDT, naming its FB or its UDTs, runs
  nothing and enters none); an indirect call
  (`UC FC [MW 2]`) enters every block. The report says where the DB came
  from (`FC5 (DBW 18 in DB220, which OB1 leaves open)`, `DBW 2 through
  #dbp in DB220, which FB3 passes`). A copied callee reading the DB
  through a pointer its caller passes is covered at the caller (a source
  compiles again; a copied caller passing the DB whole is stale itself).
  A copy reaching no moved DB is left. `--allow-stale-callers` writes the build all
  the same, the report's `stale` lines naming each such copy for the owner
  to change in STEP 7. A static added to an FB whose instance DBs are
  sources and whose callers are copied is no refusal: the calls stay as
  they were (a copy holding it as a multi-instance is one, above).
- `merge build` refuses a store with edits in force (`Offline against
  upload`): an edit is made over the text `build` writes, under the layer's
  names, with the UDTs synthesized from the upload's calls; a merge build
  lifts the upload under the offline project's names, with the merged
  symbol table and the offline UDTs, so neither the edit nor the
  declarations cut from it fit its sources. Sharing the stub code would
  compile a text no one has seen against names it does not use. Edits are
  maintenance after the closure, a merge comes before it: take them back
  (`edit --revert`) or build with `build`.
- The proof of a maintenance is a verify of the new import against the one
  before with `--expect-changed`: exactly the blocks meant to change differ.
  A comment in SCL changes no code (the debug information at most, a note):
  such a block compiles again and verifies equal, so it is not listed.

### Text view

Git and agents work on a folder, not on the database. `sclbench` writes a
**view**: a deterministic folder rendering of the project. The project is
primary, the view is secondary.

The working folder replaces awl-text-sync's `Exported/ Project/ Build/`:

```
Plant/
  plant.sclb           the project
  intake/              what the user dropped in, as is      (was Exported/)
  view/                rendered view, a git repository      (was Project/)
  build/               STEP 7 import files, cp1252          (was Build/)
```

```
<view>/
  AGENTS.md              generated: rules for agents, starts with `sclbench status`
  MISSING.md             generated: missing materials
  .sclbench/view.toml    which project, profile and revision this view came from
  <plc>/
    Blocks/ob1_Main.awl  one block per file, <type><number>_<name>.awl
    Source/fb6_Prog.scl  SCL sources or lifted SCL
    Symbols/Symbols.sdf  the symbol profile the view was rendered with
```

`build/` has the same `<plc>/` level, its files side by side (`sclbench build`):

```
<build>/
  .sclbench/build.toml   which project and names it was built from, a hash per file
  <plc>/
    order.txt            the compile order, one input a line
    fb6_Prog.scl         lifted SCL, one block per source
    db15.awl             DB and UDT sources
    Symbols.sdf          the symbol table
```

View files are UTF-8; builds for STEP 7 import are written in cp1252, as in
awl-text-sync.

Same idea as cds-text-sync's sync folder: the folder is a git repository,
editors and LLM agents see plain text.

Edits in a view work like a git working tree against the project:

- `sclbench view --diff` shows the changed view files against the project
  (`status` does not list them);
- the user or an agent decides: `view --apply` takes the names changed in the
  view's `Symbols.sdf` into the project as proposals (`--accept`: as names),
  `view --restore` re-renders files from the project and drops the changes;
- nothing is taken over or overwritten silently: rendering a view with
  unapplied changes is refused, and `apply` is refused when the view was
  rendered from an older revision and the same block changed in the project
  since.

### Symbol profiles

A project holds several symbol tables side by side; a view is rendered with
one of them. Where no name is known, the absolute address and the positional
interface name (`IN0`, `STAT3`) are shown, and the gap goes to missing
materials; no names are synthesized.

| Profile     | Contents                                                   |
|-------------|------------------------------------------------------------|
| `original`  | the exported `.sdf` as it came                             |
| `io`        | IO symbols only, the usual situation for an upload         |
| `anon`      | anonymized names for tests and datasets, comments stripped |
| `recovered` | accepted names from the user or an agent                   |

Planned, not built (`view` renders one profile, the project's names): switching is one command and rewrites only the view:

```sh
sclbench view --symbols original --out ../plant-view
sclbench view --symbols anon --out ../plant-anon
```

### Project settings and decisions

What the user settles as the rule for the end product is stored in the
project, not in a side file. Each setting has a scope (project, source file,
block), a value, its source (`user`, `detected`) and an optional reason.
Narrower scopes override wider ones. The view renders them as a readable
`.sclbench/project.toml`; edits there would go through `view --diff`/`--apply`
like any other view file, or through `sclbench config` (planned, not built).

- **Naming convention** for new names: style, language, length limits.
  Validation of proposed names follows it.
- **Comment language.** Real projects mix up to three languages in comments.
  Translating comments into the project language is an agent task like
  naming: translations are a comment layer, the original comments stay, and a
  view can be rendered with either.
- **SCL compiler version and options.** Real projects are a mix: blocks
  compiled at different times with different options, and the right options
  are found by trial against the upload. Options visible in code are
  detected per block and proposed; the user's choice is recorded per project,
  source or block. Builds write the options into each generated SCL
  source as its first line (`{Scl_OptimizeObjectCode:='y'; Scl_SetOKFlag:='n';
  Scl_MonitorArrayLimits:='n'; Scl_CreateDebugInfo:='n'}`, the pragma the
  oracle rounds compile with), so the end product compiles back to the same
  code; so far the options the code shows, not yet a choice the user
  recorded.
- **Accepted source per block**, **excluded blocks**: triage results the
  user confirmed are decisions of the same kind.

### Run ledger

Every step of the chain leaves a record in the `.sclb` (schema 5), so a report or the GUI shows what was done
to the project and with what result, and `history` keeps the line of each:

- `run(id, at, kind, tool, args, verdict, summary, note)`: `kind` is `build`, `import`, `verify`, `smoke`,
  `compare` (the two diagnostic buffers of the chain's smokes) or `name` (a run of `sclbench name`);
  `tool` the sclbench version and commit; `verdict` `ok`, `differs` or `failed`; `summary` one human line.
- `run_item(run, item, outcome, note)`: one per block (`FB20`, `DB5`) or per step. Outcomes: build `scl`,
  `awl`, `copy`, `generate`, `library`; import `compiled`, `failed`, `kept`, `put-back`; verify `equal`,
  `differs`, `missing`, `extra` (note: the first difference); smoke one item per step, `ok` or `fail`.
- `sclbench build PLANT.sclb OUT` records a build (only when PLANT is a `.sclb`, verdict `ok`: a build that
  writes is a build; its cycles and refused blocks are in its items and its output).
  `sclbench verify ORIG NEW --record STORE.sclb` records a verification: `ok` when code and data are equal,
  else `differs`; a project that cannot be read records nothing. Their output is unchanged.
- `sclbench vm import|smoke|status` drive the VM (a flat local `vm.toml`: domain, shared folder, work root,
  user, the two scheduled tasks): the scripts of the binary (`include_str!` of `tools/step7`) are copied into the
  guest, leftover STEP 7/PLCSIM processes are killed, the write right on `NotiFile.dat`/`RegFile.dat` is required,
  the task of the interactive user (COM cannot run in the agent's session 0) is started and its log watched (a
  log not growing for `stall_minutes` fetches the job's log, summary and buffer into `--out`, lists the user's
  windows, stops the processes and fails; with a whole summary JSON the job is finished and only its end line is
  missing: a warning, its task ended, and it goes on as done). `--record STORE`
  adds the fetched `import.json` / `LOG.json` as below. `vm import --fetch DIR` copies the imported project
  back (guest copy → `vm-out/` of the shared folder → DIR, new or empty), for `sclbench verify` on the host.
  `vm import --onto GUEST_DIR` is a maintenance: a copy of the project a previous import made (GUEST_DIR,
  `imported_guest` of `chain.json`; only read) instead of `--original`, `import_build.ps1 -OrderFile patch.txt`
  over it (`build --patch BASE`, BASE that import's build); `--original` stays the project a failed block is
  put back from. Refused without the build's `patch.txt`, with `--other`, or when `--name` would put the copy
  where GUEST_DIR is (the copy is removed before it is made). `chain run` has no maintenance mode: an edit is
  `edit` → `build --patch` → `vm import --onto` → `verify --expect-changed` → `vm smoke` (docs/WORKFLOW.md).
- The import and the smoke test run in the VM, so `sclbench runs STORE add --kind import|smoke --from FILE`
  reads what their scripts wrote today (`import_build.ps1`: a line per block and `compiled N, failed M, kept K`;
  `plcsim_smoke.ps1`: `OK|FAIL step : text` lines, `download blocks : ok N failed M retries R` (a download
  lost on the connection is tried again over a reopened project, at most twice; `retries` may be absent), `state end`, and
  `FILE.diag.txt` or `NAME-diag.txt` beside it). Import: a block's last line wins (a generated source compiled
  and the original put back is `put-back`); `ok` with no failed block, `differs` with some, `failed` without
  the closing line or with an `ERROR`. Smoke: `ok` when the download took blocks, none failed, no step failed
  and the log ends with `done`; `differs` when some blocks failed; else `failed`.
- `sclbench runs STORE [--json] [--items ID]` lists runs, newest first, or one run's items; `status` shows
  the last run of each kind.
- `sclbench chain run` records each of its steps as a run of its own; `args` begins with `chain=ID step=STEP`,
  which ties the runs of one chain together without a new column. The comparison of the two diagnostic buffers
  is the kind `compare` (items `event N`: `equal`, `differs`, `missing`, `extra`); `kind` is a text code, so a
  new kind needs no migration, and the report and the GUI show a card per kind (`RunKind::ALL`).

### Chain

`sclbench chain run PLANT.sclb` runs the closure in order: `build` → `import` → `verify` → `smoke-orig` →
`smoke-new` → `compare`. Build and verify are this binary's own code (as `sclbench build` and `sclbench verify`);
the import and the two smoke tests are `sclbench vm`'s code (`vm import` with `--fetch WORK/import/project`,
`vm smoke`; the local `vm.toml`) behind a small interface the tests replace; `compare` sets the two diagnostic
buffers side by side without their time stamps, separators and blank lines, event by event.

- A `failed` step stops the chain (exit 1); `differs` is recorded and the chain goes on, as the next steps
  tell more about the difference (exit 1 at the end). A step whose input is missing stops the chain before it
  runs and records nothing.
- The work folder (`--work DIR`, default `chain/` beside the `.sclb`) holds `chain.json` and each step's
  output: `build/` (and `build.txt`), `import/` (`NAME-import.json`, its transcript, `project/`: the imported project
  fetched back), `verify.txt`, `smoke-orig/` and `smoke-new/` (the smoke's JSON, log and diagnostic buffer),
  `compare.txt`. `chain.json` keeps the chain's id (its UTC start to the millisecond, `20261130T181500.123Z`, never
  the id of the chain before), the store it belongs to (a work folder serves one store), the guest path of the
  original, the smoke tests' `--template` and `--iface`, the run each step recorded with its verdict, summary and
  seconds, and what each step left for the later ones (the build folder, the imported project on the host and in
  the guest, the two buffers). The copies in the guest are named after the store's file name
  (`imp\NAMEimp`), so a chain run again replaces its own.
- `--from STEP` resumes with the outputs the state holds; `--only STEP` runs one step. A step run again forgets
  what it and every step reading it left (a new build forgets the import, the verification, the rebuild's smoke
  and the comparison; the original's smoke stays). A chain that starts with `build` gets a new id.
- An import made outside the chain comes in with `--imported HOST_DIR --imported-guest GUEST_DIR` together with
  `--from verify` or a later step, a smoke test made by hand with `--diag-orig FILE` / `--diag-new FILE` (its
  diagnostic buffer) for `compare`; each is refused with a step that would make it again.

## Agents

sclbench does not call an LLM; an agent calls sclbench. An agent dropped into
a view runs `sclbench --help` and `sclbench status` and knows which project
is open and what to do next. MCP may come later as a thin wrapper over the
same commands.

- The project is found the way git finds a repository: upwards from the
  current directory, by `.sclb` or `.sclbench/view.toml`.
- `status` reports progress and the next commands to run: blocks waiting for
  recovery, variables without names, comments not in the project language,
  symbol conflicts.
- Query commands take `--json`.
- Agents only propose. Rename and comment commands write `proposed` rows to
  the name and comment layers after validation (identifier rules, naming
  convention, uniqueness in scope, clashes with global symbols, code page,
  length); they cannot touch logic. The user accepts or rejects.

## Command line (draft)

| awl-text-sync     | sclbench                                  |
|-------------------|-------------------------------------------|
| `split`           | `sclbench import` + `view`                |
| `validate`        | `sclbench validate [<view>]`              |
| `build-split`     | `sclbench build` (one source per block)    |
| `build-monolith`  | `sclbench build --monolith` (not yet)     |
| `build-patch`     | `sclbench build --patch BASE`             |
| `call-graph`      | `sclbench graph`                          |
| `agent-docs`      | part of `view` (writes `AGENTS.md`)       |
| `ui`              | later                                     |

Built today: `import --step7`, `status`, `report`, `view` (with `--diff`, `--apply`,
`--restore`), `build`, `export`, `context`, `grep`, `vars`, `addr`, `symbols`, `names`,
`rename`, `propose`, `name`, `accept`, `reject`, `withdraw`, `recheck`, `edit`, `io`
(`import`, `check`, `template`), `docs` (`add`), `verify` (with `--reconcile`),
`chain`, `runs`, `vm`, `project` (`folders`, `blocks`, `dump`, `stl`, `lift`, `verify`),
`inspect`, `compare`. Planned, not built, so no command takes them: `validate`,
`graph`, `diff`/`apply`/`restore` as commands of their own (`view --diff`, `--apply` and
`--restore` do it), `blocks`, `exclude`/`include`, `next`, `show`, `missing`/`answer`,
`anonymize`, `build --monolith`, `symbols list|import|derive` (`symbols` only lists),
`view --symbols PROFILE`, `config`, the `MISSING.md` of a view.

New:

- `sclbench import --step7 DIR PLANT.sclb` — keep a STEP 7 project folder whole (built).
  Planned, not built: flags for an upload, an offline export, Sources and a symbol
  table as separate files (`--upload`, `--offline`, `--sources`, `--symbols`); the
  plant's texts go in with `docs add`, an IO list with `io import`.
- `sclbench status [--json] [--by-block] [--paths]` — progress and next
  steps, for users and agents; so far: the originals by kind, size and
  date (where they were imported from only with `--paths`: a path outside
  the `.sclb` may lead a naming agent to the project an upload came from,
  the truth it should not read), the symbol table counted by area
  (`symtable 93 symbols (DB 60, FB 20, FC 13; no I/Q/M), 0 with
  comments`: whether the inputs, outputs and flags have names to go by),
  per program the FCs' and FBs' variables and the global DBs' members by
  class, the blocks with most left to name, the rows of the name layer.
  Each variable is counted once, as the export's `INDEX.md` counts it
  (`project/name_counts.rs`, under the names accepted and the proposals
  the checks take, as the export shows them): `positional` (no name and
  no proposal the checks take: left to name), `proposed`, `accepted`,
  `inherited` (a member of a STRUCT passed whole to a formal of a
  multi-instance or a callee: S7-SCL calls it by that formal's member, so
  its name is given there and one of its own is refused), `own` (named by
  the project's own declarations; an FC's RET_VAL). `name layer: N
  accepted, M proposals waiting` counts rows (every block and the
  symbols, a stale proposal too), not variables. `--by-block` adds the
  table of `INDEX.md`, one line per FC, FB and global DB with variables.
- `sclbench report PROJECT --out FILE.html [--proposed]` — one
  self-contained HTML file (inline CSS and vanilla JS, no external
  requests) that opens from disk in any browser for sharing recovery
  progress with colleagues: the project summary (originals, block counts
  by type, lifting breakdown with grouped refusal reasons, FC/FB, DB and
  symbol naming progress from `status`, IO list coverage), recorded
  pipeline runs (build, STEP 7 import, verify, PLCSIM smoke), and a
  filterable, sortable block table where clicking any block reveals its
  syntax-highlighted STL, anonymous lifted SCL, and named lifted SCL
  (accepted names, or waiting proposals with `--proposed`). The footer
  carries the `sclbench` version, UTC date, and project file name only
  (no full local paths).
- `sclbench blocks [--unused] [--unmatched]` — triage results.
- `sclbench exclude <block>…` / `include` — drop marked blocks from views
  and builds.
- `sclbench next` — the next block to work on, in call graph order.
- `sclbench show <block>` — lifted code with everything known around it.
- `sclbench context plant.sclb <block> [--json] [--proposed] [--only SECTIONS]
  [--var NAME] [--values N|all] [--networks RANGE] [--lines RANGE]` — what an agent
  reads before naming: the block's header (NAME, FAMILY, AUTHOR, VERSION),
  the variables with their comments, the proposals waiting (with the comment
  each proposes), every call of the block (caller, instance DB or
  multi-instance static, actuals; an explicit line when nothing calls it)
  and the code, lifted SCL or STL. Callers are found in the typed
  instructions (CALL macro, `UC`/`CC`, multi-instance statics), the actuals
  in the caller lifted or, when it does not lift, in its STL's CALL as the
  decoder types them (marked `(from STL)`); an absolute DB address there
  (`DB15.DBW 6`, a one-element ANY `P#DB15.DBX 4.0 BYTE 1`) carries the
  member at it, as the STL listing comments it, and a lifted actual
  through a padded view (`STAT3_overlay.value`) the member the view
  shows (`STAT3.STAT5`). A `UC`/`CC` has the instance the DI register
  (its `OPN DI n`) and AR2 (`LAR2 P#DBX 0.0`, or past the start for a
  multi-instance, or the caller's own static when its DI never changes)
  hold; its actuals are none when the block has no parameters, read from
  the parameter list after a `UC`/`CC FC n` (an absolute address, a
  block number for a BLOCK_DB formal, `?` for a value staged in the
  caller's locals), and `actuals unknown` otherwise, as the code around
  the call passes them through the instance or the stack. An FB whose
  caller opens a BLOCK_DB formal as its instance (`OPN #dbp`, `CDB`,
  `LAR2 P#DBX 0.0`, `UC FB n`) has that formal as instance and what the
  caller's callers pass for it, one level up (`#dbp = DB 12 (OB1)`;
  `through` in --json). A multi-instance a lifted caller
  declares and never calls says so. For a formal with members (a STRUCT,
  a UDT), a `passed` line per caller names what is passed (`passed IO1
  FB10 STAT3.STAT5 (in DB10)`), with the caller's instance DBs when it
  is a static of the caller: the formal's members are that variable's.
  A lifted caller also shows where it
  uses the instance besides the call (outputs read, inputs set), a
  statement printed once however many instances it names. For an FB, each
  instance DB with its header, its values set apart from the
  declarations and the statements of other blocks naming it: an FB
  without parameters is known by what others read and write in its
  instance. A value is set apart when it differs from the initial value
  its declaration gives, or its type's default without one (`value DBn
  PATH (shown name) VALUE`, one line per array element, at most 40 per DB
  and a count of the rest, `--values N|all` for another limit): what the
  DB editor or the running program put there. The initial values are the FB's record's for an instance DB and
  the DB's own record's for a global DB, which holds them after its list
  as an FB's record does. `--proposed` shows the proposals waiting in the variables
  and the code as if accepted. Later: IO, related document excerpts, names
  of neighbours. `context plant.sclb SYMBOLS M10.3` gives a symbol
  (address, FC, FB or DB): its name, the proposals waiting and, per block
  using it, the statements or calls of its lifted SCL that name it, or the
  lines of its STL naming it when it does not lift. For a DB: its members,
  its declaration without the values, the values set apart from the
  declarations as for an instance DB, and the statements naming it, as for
  a symbol. Each such statement or call (a `use` line) carries the control
  flow it stands in, the heads of the statements around it from the outside
  in, as a last column `in CASE #x OF 5: | FOR #i := 1 TO 20 DO | IF #a THEN`
  (`within` in `--json`, absent at the top level): an ELSIF names the
  conditions before it (`IF #a .. ELSIF #b THEN`), an ELSE those it negates
  (`IF #a .. ELSE`), a CASE arm its labels, a REPEAT its `UNTIL`; a
  condition past 120 characters is cut there with `…`. The CASE label or
  loop around a use is often what tells what a member is for. A statement is
  printed once per place. The block's own variables get no such lines: its
  code is printed whole beside them. Consecutive use lines of one block
  inside the same statements share them: a `within BLOCK CHAIN` line says
  the shared heads once, and each use line below it ends `in …` and the
  heads below them only (`in … | CASE #x OF 5:`); a use line whose chain
  does not start `in …` stands alone. Of the ways to cut a block's lines
  into such groups the one printing the fewest characters is taken (two
  lines in one short `IF` stay apart). Every use line still starts `use
  BLOCK`, and `--json` keeps each chain whole.
  A large block's context is asked for in parts. `--only SECTIONS` (comma
  list) prints those kinds of lines and no others: `header` (with
  `refusal`), `vars`, `proposed`, `callers`, `passed`, `uses` (`use`, `within`
  and `stl` lines: of a DB, of the instance DBs, of the callers' instances),
  `instances`, `values`, `code`; the `block` line always comes first.
  `--var NAME` (repeatable) selects a variable and its members by
  positional or shown path, indices left out (`STAT2` gives `STAT2` and
  `STAT2.STAT5`, not `STAT21`); an instance DB's are its FB's variables.
  Then only their `var`, `proposed` and `value` lines are printed, a
  caller's actuals for them (the others as `…`), the `passed` lines of
  such a formal, the use lines naming them
  as a member of the DB or instance (an access path, indices left out,
  starting with the DB as lifted SCL names it, `DB15` or the accepted
  symbol quoted, or with the caller's multi-instance, then the variable's
  path), and for an FC or FB the lines of its code naming them (an access
  path starting with the variable's; a call's formal parameter `(IN3 :=`
  is no access), each after its line number in the whole code. A DB's
  declaration names a member by its last name only and is left out: the
  `var` lines give each member's type. `--only` and `--var` narrow `--json`
  the same way, the code lines as `code_lines`. `--networks RANGE` (1-based
  ranges such as `3-7`, `1,3-5`) selects STL `NETWORK` sections with a
  header telling the total (`code\tnetworks 3-7 of 12`, `networks_total` in
  `--json`), and `--lines RANGE` pages any block's code by 1-based line
  numbers (`code\tlines 1-200 of 615`, `code_total_lines` in `--json`);
  without them the default output is unchanged. The symbol form takes
  `--only` (`proposed`, `uses`) and no `--var`, `--networks` or `--lines`.
- `sclbench addr plant.sclb DB15.DBW 6 [...] [--folder ID] [--json] [--proposed]`
  — the member of a DB at one or more absolute addresses (`DBX 2.3`, `DBB`, `DBW`,
  `DBD`, with or without the space; SCL's `DB15.DX[2, 3]`, `DB15.DW6` too;
  `--json` always prints one JSON array of results, also for one address):
  its path under the names shown (`"Recipe".rows[2].speed`), its positional
  path and type, and for a member of a multi-instance the instance, its FB
  and the member's name there. The layout is the one `vars` and the DB's
  source read (`db_contents`); nothing is guessed: an access that is no one
  member says so, `part of` one (a `DBB` of an INT, a `DBW` of a STRING),
  `spans` several (a `DBW` over two BOOLs or two bytes of an ARRAY, with the
  innermost STRUCT or ARRAY holding them), `padding`, or `past the end`.
  A BOOL is whole only to a `DBX` of its own bit; a scalar to the load of
  its width at its first byte (block numbers, timers and counters: a word).
  The STL listings (`project stl`, `context`'s code and use lines, the
  view's `Blocks/`) end each line addressing a DB member absolutely with
  the same answer as a comment: `L DB15.DBW 6  // DB15.speed`, an
  argument of a `CALL` on its own line. A bare `DBW 6`/`DIW 6` is read
  through the `OPN DB n`/`OPN DI n` (or a qualified access, `CDB` swapping
  the two) before it in the same network, with no label, call, unknown
  instruction or `OPN` of a computed DB between; an FB's own instance
  (`DIW` with no `OPN DI` before it) and anything less certain gets no
  comment. A symbolic operand (`"Recipe".speed`) is already its own name.
  The lifted SCL (`context`'s code and use lines, the view's `Source/`)
  ends each line with an access by address of constant subscripts
  (`DB15.DX[2, 1]`, `DB15.DW[6]`, the DB by number or by its symbol) the
  same way, from the typed statement, several joined by `; `:
  `x := DB15.DW[6];  // DB15.speed`. `project lift` prints the source
  without them, as it compiles. Every FC and FB is tried, as a block marked
  STL can be SCL saved from the STL editor; one not marked SCL (`BLKLANG` not
  4) that does not lift reads `unsupported<TAB>NotScl { language: Stl }`
  (`Db`, `Other(n)`), not the lifter's reason for a block it was never meant for.
- `sclbench vars plant.sclb <block> [--json] [--depth N] [--var NAME]` —
  the variables of an FC or FB: positional name, section, name shown, type,
  proposals waiting. For a
  global DB its members at every depth, keyed by the positional path STEP 7
  prints for a DB without declaration text (`STAT0.STAT5.STAT6`, indexes
  left out) and shown under the declared one; the layer's names show in
  the DB's source (declaration and values) and wherever lifted SCL names a
  member. An instance DB's members are its FB's variables, and a
  multi-instance is one variable: its members are named in its FB. A
  member of a STRUCT passed whole to a STRUCT formal is shown under the
  formal member's name and marked so (S7-SCL compiles such a call only with
  the same member names): it is named in the callee, and `rename` says so.
  A build gives such a member the formal's name over the layer's too
  (report line `renamed`; the layer keeps its name): S7-SCL refuses the
  assignment or the call otherwise, and a callee copied as the upload holds
  it keeps its own member names.
  A member of an array element passed so is named the same way. A TEMP
  passed to two formals whose members are called differently takes the
  first one's names, and the lifted SCL passes the other a view of it with
  that formal's names (`TEMP3_IN1 AT TEMP3 : STRUCT ..`, the same code).
  `--depth N` lists the members down to depth N (1: the variables, 2: their
  members), a STRUCT or ARRAY at depth N with the count of the members it
  holds below at every depth (`(57 members below)`, `below` in
  `--json`): a DB of a thousand members is read top down. `--var NAME`
  (repeatable) lists that variable and its members only, as `context`
  selects them; the depth still counts from the top.
  For an FC or FB two columns after the type (`own`, `others` in
  `--json`: `{reads, writes, at_least}` or null) count how often the
  block's own code, then the other blocks through the FB's instance DBs,
  read and write each variable. A block that lifts is counted on its lifted
  SCL: an assignment's target and the actual of an OUT formal are written,
  the actual of an IN_OUT formal, a FOR counter and the instance a call
  statement names are read and written, everything else is read. An access
  counts for the deepest variable listed that its path names: a member for
  itself, never again for its STRUCT (a STRUCT passed whole counts for the
  STRUCT only); an element for its ARRAY; a multi-instance's members, not
  listed, for it. A block that does not lift is counted on its STL where the
  typed operands carry the variable (`A #start`, `T #rec.speed`, a call's
  actual by its formal's section); a raw cell counts for the declaration it
  lies in, as a lower bound, and an access by address register, a pointer
  to a variable or an unknown instruction leaves every variable it may
  reach a lower bound too (`r3+ w1+`). `-` is a count not known (no code)
  or not applicable (others for an FC, a TEMP or the result). Others are
  the instance DBs' users as `context` finds them: lifted, by `DB47.speed`
  or the DB's layer name, and by the DB layout of each access by address
  of constant subscripts (`DB47.DX[2, 1]`); in STL, by the DB layout of
  each absolute access (part of a member, or spanning several, a lower
  bound). The DB passed whole, or an address computed, leaves every
  variable a lower bound. Where the FB is a multi-instance of another FB
  (`drive : FB 10` in FB 12, at any depth), others also count FB 12's own
  code through `drive.speed` (its call of `drive` passes formals, which
  the FB's own code then works on; any other access of `drive` whole is a
  lower bound for every variable) and the users of FB 12's instance DBs,
  by `DB50.drive.speed` or by address resolved to a member under `drive`.
  A global DB's members are counted the same way, by the blocks using the
  DB (`own` is `-`: a DB has no code), and each line names those blocks
  after the counts: `writers FC2`, `readers FB10, FB12`, `maybe FC7` (a
  lower bound only: an address computed, the DB passed whole); `writers`,
  `readers` and `maybe` in `--json`. A member only read, or written by
  two blocks, is evidence an agent asked for (a parameter, a handshake).
  A variable is `unused` when every count is exact and none
  touches it, a member of it or the STRUCT it is in.
- `sclbench view plant.sclb [DIR]` — renders the view (Text view) into
  `DIR`, `view/` beside the `.sclb` by default: `<plc>/Blocks/` every
  block's STL or source, `<plc>/Source/` the lifted SCL, files named
  `<type><number>_<symbol>`, `<plc>/Symbols/Symbols.sdf` the symbol
  table as STEP 7 exports it (fields of SYMLIST's widths 24/12/10/80,
  CRLF; written UTF-8) with the layer's names, comments and types, then the symbols only the
  layer names (an instance DB typed by its FB, a timer `TIMER`, a
  counter `COUNTER`: the types STEP 7 gives them on import, oracle
  symimp1); `<plc>` is the block
  folder's name, its id for STEP 7's default `Blocks`. `.sclbench/view.toml` keeps an FNV-1a
  hash of every file written: a view with a file changed or deleted since
  is not rendered over, nor a folder with files but no record. Rendering
  again removes the files a rename left behind; `--restore` renders over
  the changes, dropping them. `status` shows the view beside the `.sclb`,
  its changed files, and whether names were accepted since it was rendered
  (the record keeps the accepted names' ids); `--diff` shows them against the project as it
  renders now (the lines between the common start and end). `--apply`
  takes the names changed in a `Symbols.sdf`, a lifted SCL file or the
  STL of a DB, FC or FB in `Blocks/` (read as SCL: a DB's declaration and
  values, a block's interface and its `CALL`s; an instance DB's names go
  to its FB) into the layer, each through `rename` and its checks, proposed or with `--accept`
  given. In SCL the file is compared token by token with the one rendered:
  only names may differ, each the same way everywhere; a quoted name or an
  address (`I12.5`, `DB10`) is a symbol; a member of an instance the
  block declares (`valve1.OUT7`, `valve1 : "Valve"`) or a formal
  parameter of a call (`FC5(x := ..)`, `valve1(IN0 := ..)`,
  `"Feeder"."FeederData"(IN0 := ..)`, in STL `CALL FC 222 (`, `CALL FB 10 ,
  DB 10 (`, `CALL #valve1 (`) is renamed in the FB or FC that
  declares it; a member of the block's own STRUCT is renamed by its path
  (`recipe.STAT6.STAT7`, indexes left out; its declaration inside
  `STRUCT .. END_STRUCT` has the same path), members before their root;
  a member of a DB (`DB41.line.count`, `"PlantData".cfg[2].total`) is
  renamed in that DB by its path below the root, in the FB for an instance
  DB; another name is a variable of the block. The STL interface's one-line
  `units : ARRAY [1..80] OF STRUCT;` opens no STRUCT. A var renamed
  differently in two files is skipped; the same rename in several files is
  taken once. Rows added, removed or moved, system blocks, a name changed in
  some places only, any other change of code and the STL of OBs and UDTs stay as
  the project has them (listed as skipped), and a file the project then
  renders as the view has it counts as rendered again. A `//` comment
  written or changed after a declaration (in a VAR section, a DB's STRUCT)
  is the variable's comment, taken as `rename --comment`; one removed, or
  outside the declarations, is skipped. The comment field of a
  `Symbols.sdf` row is the symbol's comment the same way; a symbol's
  comment holds 80 characters, the table's field (`rename` refuses a
  longer one). The record's names mark lists the
  accepted ids (`ids:3-7,9`): a file is compared with the project as it
  rendered then, so a name accepted since is no edit of it; a file the
  project now renders as it is is taken first, and a name or comment the
  project has already is listed as `already`.
- `sclbench build plant.sclb [OUT] [--folder ID] [--proposed]` — the import
  sources of the recovered project, `build/` beside the `.sclb` by
  default, a `<plc>/` folder per block folder (Text view), one source per
  block: every FC and FB that lifts as its lifted SCL (`project lift`'s
  text: the accepted names, their comments, no member notes; and the
  symbol table's names where the layer gives none, so a block, DB or
  address either names stands quoted: `"Tank".level`, `"Lamp"`) after a line
  of every compiler option (the ones the code shows, the oracle rounds'
  defaults for the rest), every DB and UDT as the view's `Blocks/` shows
  it (the layer's names; in an instance DB, the members of a
  multi-instance under the names of its FB, which compiles with them),
  `Symbols.sdf` as the view's (to import before the sources: SCL
  compiles a quoted symbol only from the program's table; a word neither
  the table nor the layer types whose every constant store in SCL code is
  of one type a word's row gives, `L 50; T MW 270`, gets that type and,
  unnamed, a row `Sym_MW270`: S7-SCL stores a constant into an absolute
  word as a WORD, `L W#16#32`, and only a typed row makes it `L 50`;
  a double word likewise by a DINT, TIME or TOD store, `L L#50`; a REAL
  store is no sign, as `REAL_TO_DWORD(1.5)` into an untyped one compiles
  to `L 1.5` too; report line `typed`), and `order.txt`:
  `BLOCK<TAB>FILE` a line, `BLOCK<TAB>copy` for a block taken over as the
  project holds it (STL, LAD, FBD, an OB, a system block, an SCL block the
  lifter refuses: listed with `copy` in the output). A copied FC or FB
  a source needs declared (an FC it calls, an FB it holds as a
  multi-instance or whose instance DB it reads, and their multi-instances
  in turn) that the project keeps without its declaration subblock (an
  upload's) is `BLOCK<TAB>generate`: compiled from STEP 7's generated
  source first, `decl/BLOCK.txt` its declarations as decoded for a know-how
  protected one (whose generated source lacks them), and put back as the
  original after the inputs. An instance DB of such an FB compiles from
  its source and ends in `<TAB>original` (the original goes back too). An
  SFC or SFB a source calls and the folder lacks is `SFCn<TAB>library`:
  taken from STEP 7's Standard Library first. The order puts a
  block after every block its text names by number or by a quoted symbol
  (callee before caller, UDT before what uses it, FB before its instance
  DBs; an FB reading its own instance DB by address does not need it
  first); a cycle is broken and told when a source would compile before a
  block it names. Files are cp1252 with CRLF: a character cp1252 lacks
  takes its cp1251 byte (the decoder spells CHAR literals in 1251, so the
  literal's byte comes back), any other is `?` with a warning. A line
  longer than 200 characters is broken at a space outside quotes (STEP 7
  compiles a source with a line of 255 or more to no block), a `//`
  comment going on with `//`. `--proposed` builds with the proposals
  waiting as if accepted. A folder with files but no `.sclbench/build.toml`
  is refused; building again over a build removes the files it no longer
  writes. `tools/step7/import_build.ps1` imports a build into a copy of the
  project in STEP 7 (`Symbols.sdf`, then `order.txt` line by line, a
  failed source's block copied back from the original, the compiler's
  errors in the log); the first upload rebuilt so compiled all its 75
  sources and `verify` found it equal. `tools/upload_gate.py --build` checks a build
  in STEP 7: the guest imports its `Symbols.sdf` (an `.sdf` among the
  oracle's inputs, imported before they compile), the lifted SCL and the
  changed DB sources compile under the names, and each lifted block's code
  is compared with the project's; the compiled program's SYMLIST comes
  back with the run. `--patch BASE` (BASE a build imported before, OUT
  itself say, read before the new build writes) adds `<plc>/patch.txt`:
  order.txt with every block that need not compile again as `copy`. A
  block compiles again when its file is not BASE's or its text names a
  block that compiles again (a caller, an instance DB, a user of a UDT, as
  STEP 7 checks each against the time stamp of what it names); a copied
  block a kept source needs declared is generated again first, with the
  instance DBs that go back with it; a block BASE compiled from source and
  the build copies now is a `restore` line (the project holds BASE's
  compile; the import takes the original's block again).
  `import_build.ps1 -OrderFile patch.txt` runs it on a copy of the project
  BASE's import made: one name changed in a real upload's FB compiles 37
  sources of its 771, in 19 s; its whole import takes 6 minutes (sources
  compiled in batches of up to 4 MB, those with debug information under
  60 KB together). `tools/step7/plcsim_smoke.ps1` then runs the original
  and the rebuilt project in PLCSIM: downloaded blocks, the mode after
  RUN and the diagnostic buffer, compared without its time stamps. Not yet: `--monolith` (one source for all blocks), STL sources for the
  blocks copied, the user's recorded option choices, excluded blocks; an
  address the table names twice stays an address, and two symbols the
  layer gives one name are not refused before the import. The oracle
  imports operand-leading: an address the program already names (a block
  copied with its symbol) takes the build's name (oracle symimp3).
- `sclbench chain run PLANT.sclb [--from STEP | --only STEP] [--work DIR] [--proposed] [--folder ID]
  [--original-guest DIR] [--template DIR] [--iface N] [--imported HOST_DIR --imported-guest DIR]
  [--diag-orig FILE] [--diag-new FILE] [--note TEXT]` — the closure build → import → verify → smoke
  of the original → smoke of the rebuild → their diagnostic buffers compared, each step a run in the
  ledger, resumable from any step (Project model, Chain).
- `sclbench edit PLANT.sclb [BLOCK] [--from FILE | --revert | --show | --show-base |
  --show-generated] [--folder ID] [--proposed] [--build DIR] [--note TEXT]` — maintenance
  (Project model, Edits): `--from` keeps FILE (cp1252 or UTF-8) as the
  block's source after the checks, `--revert` takes it back to the generated
  one, `--show` prints what a build writes for it now; BLOCK alone prints its
  versions, nothing the edits in force. `--proposed` when the build takes
  the proposals (the generated text, and so the block's name in it, is that
  build's). `--build DIR` takes the generated text from that build (no
  lift) instead of building the program again. BLOCK alone, `--show-base`
  and `--revert` find the block's folder by its edits in the store, so an
  edit of a block the build copies now (the lifter refuses it since) is
  still listed and taken back.
- `sclbench verify ORIG NEW [--folder ID] [--new-folder ID] [--json] [--record STORE.sclb]
  [--reconcile | --expect-changed BLOCK,…]` — the
  proof before a rebuilt project goes to the PLC: its code is the
  original's and its DBs hold the original's values. ORIG and NEW are
  STEP 7 project folders or `.sclb`s; the block folder is the only live
  one (NEW: or the one named like ORIG's), else `--folder` /
  `--new-folder`. Per OB, FC and FB: MC5CODE, the interface (SSBPART) and
  LOCDATALEN of the code subblock; per DB: the layout (its members as
  `mc7` decodes the interface, names unread; the same members in records
  of other length is the note `SSBPART-encoding`) and the stored values
  (MC5CODE); per UDT: the declaration text's types and members, without
  names, comments and initial values. SFC, SFB and VATs are not compared.
  Two interface differences no source can give are notes, not
  differences, with the rules of `tools/projcmp.py`: `SSBPART-pad` (the
  last byte, when the pairs leave one over: the original keeps what the
  buffer held, a fresh compile 00) and `SSBPART-number` (bytes 1-2, the
  block's own number in a few originals, 00 00 in every compile). Nor
  can a source give the 6-byte pointer an instance DB keeps for an
  IN_OUT STRUCT, ARRAY, STRING or DATE_AND_TIME: the CPU writes the
  actual parameter's address there at each call, an upload holds the
  last one, a rebuilt DB zeros; values differing only there are the note
  `in-out pointers`. Other
  notes: `info differs` (ADDINFO of the code subblock: the debug info and
  names an SCL compile keeps; reported apart, never as a code
  difference) and `language A->B` (the block's language flag). A line
  per block, `FC12<TAB>equal`, `equal (note, …)`, `differs
  FIELD,…`, `missing` (not in NEW) or `extra` (only in NEW), then
  `code equal N/M, data equal K/L, missing X, extra Y` (DBs and UDTs are
  data). Exit 0 when everything is equal, 1 on any difference, missing or
  extra block, 2 when a project or folder cannot be read or the
  arguments are wrong. `--json`: the same rows with `differs` and
  `notes` lists, and the summary. `--expect-changed FB5,DB3` after a
  maintenance: exit 0 when exactly these blocks are not equal (differ,
  missing or extra) and all the rest is; 1 on any other difference, a
  listed block equal on both sides or in neither project. Rows of listed
  blocks end in `, as expected` or `, expected to change`, the summary in
  `; expected changed K/N, unexpected U`; JSON adds `expected_change` per
  block, `expected_changed` and `passes`. ORIG is the project the previous
  import made (it holds what an import changes beside the code, a UDT the
  build wrote back, as the new one does), not the original. Checked on the first upload rebuilt
  through the oracle: of its 35 SCL blocks 34 equal, as `tools/projcmp.py`
  says.
- `sclbench symbols plant.sclb [--unnamed|--named] [--block B,…] [--json]` —
  the program's symbols: address, type, name shown, the table's name, the
  blocks using it, the comment (the layer's, else the table's: often the best evidence
  for a name); renamed as `rename plant.sclb SYMBOLS M10.3 pump_on`. The
  type is the one given with the layer's name (`rename --type`), else the
  one the table gives an address it names (a memory word `WORD` or `INT`,
  as the user chose), else the one of its width (`BOOL`, `BYTE`, `WORD`,
  `DWORD`); a block's is its kind. `(stored INT ×2)` after the users (and
  on `context SYMBOLS`'s symbol line; `stored` in JSON, every type) counts
  the constants SCL blocks load right before storing them into the
  address, by their format, when one differs from the type shown: SCL
  writes a constant into an untyped memory word as `W#16#32` whatever the
  source spells (`50`, `16#32`, `INT_TO_WORD(50)`, `WORD#50`; oracle
  lift618), so `L 50` there is a symbol typed `INT`. Arithmetic and
  comparisons are no such sign: `WORD_TO_INT` compiles to nothing, an
  untyped word compared as an INT reads as an INT symbol does. STL blocks
  are not counted: their author writes any constant into any word. Every
  FC, FB and DB of the program is listed, `unused` when no code calls or
  opens it and no table names it: an agent names it as any other.
  `--block FB10` keeps the symbols those blocks use and the blocks
  themselves, what an agent naming one block needs.
- `sclbench rename plant.sclb <block> <var> <name> [--why T] [--comment T]
  [--accept]` — a checked name (S7-SCL identifier, at most 24 characters,
  no `__`, not a keyword, unique in the block; a symbol of an operand, which
  the sources quote, any printable ASCII text of at most 24 characters
  without `"`, as an IO list writes its tags); proposed by default, given at
  once with `--accept`. The comment explains the variable: one line, shown
  by `vars` and after its declaration in lifted SCL (`speed : INT; // rpm`,
  a STRUCT's after `STRUCT`); a later name without a comment keeps it, and
  the name it has already with another comment is a new comment.
  `--type T` gives a symbol a data type with its name, one its address's
  width holds as the symbol table does (`BOOL`; `BYTE`, `CHAR`; `WORD`,
  `INT`, `S5TIME`, `DATE`; `DWORD`, `DINT`, `REAL`, `TIME`; not yet
  `TIME_OF_DAY`, no oracle run has one), a block's variable none. It
  stays with the symbol as a comment does, and the name it has already with
  another type is a new type. `symbols`, `context` and the `Symbols.sdf`
  row show it, and the lifted SCL reads the address as that type: an INT
  memory word stored `L 50` is `"speed" := 50`, not `INT_TO_WORD(50)`, as
  SCL compiles both to the same code only under an INT symbol. A build
  types an address the table types and the layer does not the same way
  (where its name comes from the table too). A type given to the name the
  author's own proposal waits with (same name and comment) takes that
  proposal's place, as `propose --replace` would, instead of waiting
  beside it.
- `sclbench propose plant.sclb --file F|- [--folder ID]` — an agent's batch:
  a JSON array of `{block, var, name, why, comment, folder, type}`, each
  checked as `rename` checks it with the earlier entries taken (`type` as
  `rename --type`); one line per entry,
  `#id` or `refused`, exit 1 when any is refused. `--quiet` leaves out the
  `#id` lines, `--refused` the warnings and notes too (the summary counts
  them): a batch of hundreds prints what needs fixing and its summary. A
  flag, not the batch's length, decides, so the same batch reads the same.
  A refusal ends with one name the checks take (`'En' is a keyword or type
  of S7-SCL; try 'Enable'`): a word of a table (`DateTime`, `Enable`), the
  name with `Value` or `No` after it, an address with `_` before its
  digits, the name cut or cleaned, a number after a taken one. The
  export's `INDEX.md` lists the words refused by class (keywords and
  types, standard functions, `A_TO_B` conversions, block kinds, block
  attributes, addresses, the form: no `_` at the end, no two `_`), drawn
  from the tables of `project/name_check.rs`, the one place they are
  written, so an agent knows them before its first batch. The reviewer decides on
  the why: an entry without one is proposed with a `no-why` line and
  counted in the summary (`5 proposed, 0 refused, 1 without why`). An entry
  for a variable with a proposal waiting is proposed beside it with a
  `note` line naming the earlier ids (the reviewer would see both); with
  `--replace` it takes the place of the agent's proposals waiting for that
  variable instead: they are `withdrawn` and name the new one
  (`superseded_by`, `(superseded by #265)` in `names`), the new row lists
  them (`(replaces #8)`), and the summary counts both kinds. A correction
  is new evidence, so it is a new row: the old one stays in the history.
- `sclbench propose plant.sclb --like SOURCE TARGET [--sub FROM TO] [--folder ID] [--dry-run]` — two
  FBs, FCs or DBs declared alike, two STRUCTs laid out alike, or two
  inclusive sibling ranges laid out alike (`DB26.STAT0..STAT13`,
  `DB40.STAT1.STAT2..STAT5`) (the same positional names, sections and
  types, in the same order: blocks copied one per drive or conveyor, or
  repeated halves of one block): every
  name SOURCE has, accepted or else the latest proposed, goes to TARGET's
  variable at the same position with SOURCE's comment and the why `as in
  SOURCE`, through the same checks and lines as `--file`. `--sub FROM TO`
  replaces `FROM` with `TO` in each copied name and comment (e.g.
  `--like DB26.STAT0..STAT13 DB26.STAT14..STAT27 --sub Bay1 Bay2`), and
  notes `(FROM -> TO)` in the why. Left out: the
  variables TARGET names already (accepted or proposed) and a name rejected
  there before; the `like` line first counts them. Blocks declared
  otherwise are refused with the first difference (`STAT3 VAR INT against
  STAT3 VAR REAL`), as names by position mean nothing between them. A side
  may be a STRUCT, `BLOCK.PATH` (positional, or the name shown):
  `--like DB40.STAT1 DB40.STAT9` carries the names of one record's
  members to another's, of one DB or of two, or of an FB's static or
  VAR_IN_OUT (`--like FB12.IO4 DB20.STAT28`: the record a caller passes
  to the formal). With a STRUCT on either side the members' layout is
  compared, not the section of the variable holding it: the members pair
  by place, depth and type (array bounds in the type, a member holding
  members a STRUCT whatever its type is spelled, a UDT's name included),
  not by positional name: a DB without declaration text numbers its members
  on through its records (`STAT1.STAT2` against `STAT9.STAT10`). One
  layout lies as an FB's VAR_IN_OUT, its static, a DB's member and a UDT
  alike; whole blocks and ranges still compare the sections, as an input
  and a static of one type at one place are different things. Two STRUCTs
  laid out otherwise are refused with the first member apart
  (`IO3 ARRAY[1..4] OF INT against STAT8 ARRAY[0..3] OF INT`). The
  STRUCTs keep their own names; the why is `as in DB40.STAT1`.
  `--dry-run` prints every entry as `--file --dry-run` does and stores
  nothing. The export's INDEX.md lists the STRUCTs laid out alike under
  "Same layouts", the places the code passes into each other apart from
  those alike only (`export`).
- `sclbench io template plant.sclb OUT.csv [--folder ID] [--force]` — the IO table
the user fills at intake ("Asked for at intake"): one row per I/Q/PI/PQ address the
code uses, sorted by area and address, `Address;Tag;Description;Type;Symbol now;
Comment now;Used in`. `Tag` and `Description` stay empty for the user; `Type` is the
width the address has (`bit`, `byte`, `word`, `dword`), `Symbol now` and `Comment now`
what the symbol table or the name layer gives the address today (empty while it has no
name), `Used in` the first five blocks using it then `+N more`. The address is spelled
the way `io import` reads it (`I 0.0`, `IW 256`, `PQW 300`). The file is CSV with `;`,
a UTF-8 BOM and CRLF line ends, so a spreadsheet opens it with Cyrillic and umlauts
intact, and a field holding `;` or `"` is quoted. OUT is refused when it exists
(`--force` writes over it).
- `sclbench io import plant.sclb FILE [--folder ID] [--sheet-cols address=N,name=N,comment=N,type=N]
  [--dry-run] [--json]` — the user's IO list as evidence of rank 2 (IO truth).
  FILE is a CSV or TSV (`;` `,` or TAB found from the first rows; UTF-8 with
  or without BOM, UTF-16 with a mark, else cp1251 when it reads as Cyrillic
  words and cp1252 otherwise) or a STEP 7 symbol table export (`.sdf`, by its
  name or its four quoted fields; its data types are taken when the address's
  width holds them). An `.xlsx` is not read: the agent converts it
  (`soffice --headless --convert-to csv FILE.xlsx`). The columns are found by
  a header row in the first rows (address/Adresse/operand, name/tag/
  symbol, comment/Kommentar/description, and optionally a type
  column: type/Datentyp/data type; the Russian and German words for them too), or given by `--sheet-cols` (from 1).
  A list with neither (no header row, or one in another language) has its
  columns told from the cells, from the first row holding an address: the
  address column is the one whose filled cells read as addresses (80 %), a
  type column the one whose cells are data types or `bit`, the name column
  one word a row (of two such, the one with more distinct texts: a unit
  column repeats itself), the comment column several words a row (half);
  the summary says `found from the cells` with the `--sheet-cols` line that
  reads the list the same way, and the list is kept with that line, so it
  reads the same later. When the cells do not tell them apart (no address
  column, two of them, two name columns alike) the error ends with the
  `--sheet-cols` line to try, guessed from the cells. A type column's cell is the symbol's data type when
  it names an elementary type other than the width the address has (`INT`
  on `PQW 256`: an analog output the code writes as a number); the
  template's `bit`/`word`, a `WORD` on a word and any other text give none. A header word begins a cell's
  words, so a template's `Symbol now` and `Comment now` name no column and a
  filled template reads back as it was written, without `--sheet-cols`. An
  address is read as
  `I 0.0`, `I0.0`, `E 0.0`, `%I0.0`, `%IX0.0`, `IW 256`, `EW256`, `PEW256`,
  `A 4.1`, `QW4`, `M 10,3` (decimal comma), `Z 3` and keyed as the layer keys a
  symbol (`I 0.0`, `IW 256`, `PIW 256`, `C 3`); a block's address (`FC 10`) is a
  symbol table's row and only counted. Each row is a proposal for the symbol:
  source `io-truth` (not `agent`: `propose --replace` leaves it alone, `names`
  shows it), name the tag, comment the description cut to 80 characters,
  why `IO list FILE:ROW: TAG | DESCRIPTION` (the whole description). The list
  is kept in the `.sclb` as an original of kind `io-list` (with the
  `--sheet-cols` it was read with), so `io check` and `status` read it again;
  the same bytes and columns are one list. One report line per row that is not
  a plain proposal: `skipped` (an address that reads as none, with the line),
  `duplicate` (a second row for an address: the first stands), `conflict` (the
  address is named another name than the tag already, by the table or the
  layer: nothing proposed), `truncated`, `name-needed` (the tag is empty but
  the description is not, or the tag fails `rename`'s checks or is taken: the
  layer has no proposal without a name, so the tag and description are the
  agent's request to name it), `already` (named so or proposed so: importing
  again changes nothing); a row with no tag and no description (one the user
  left empty in a template) is counted as `blank` in the summary alone,
  neither proposed nor counted as a row that needs a name.
  `proposed` lines carry the id and a note of an agent's proposal waiting
  beside. `--dry-run` reports as `would-propose` and changes nothing. The
  proposals are accepted as any: `accept` lists a program's symbols once for
  all its ids (some 1500 names of one list in seconds).
- `sclbench io check plant.sclb [--folder ID] [--json]` — the lists against
  the IO the code uses (Missing materials): `code-only` (used in code, not in
  any list; `unnamed` or `named X` by the table or the layer) and `list-only`
  (in a list, no code uses it: a spare channel or a wrong address, with its
  file and row). Addresses are compared by the bytes they cover (`IB 0` in code
  against `I 0.3` in the list); the areas are I, Q, PI, PQ and those the list
  holds (M, T, C). `status` shows the same counts in an `io` line per program.
  Example: `sclbench io import plant.sclb signals.csv --dry-run`, then
  without `--dry-run`, `sclbench names plant.sclb --block SYMBOLS --status
  proposed`, `accept`, `sclbench io check plant.sclb`.
- `sclbench docs plant.sclb` and
  `sclbench docs plant.sclb add FILE… [--replace] [--json]` — the plant's
  texts as evidence of rank 6 (documents): descriptions, manuals, function
  descriptions, alarm lists. Each file is kept as an original of kind
  `document`, one original per file, under its own name (the last part of its
  path), the bytes whole and unchanged. It is decoded like an IO list (UTF-16
  by its mark, UTF-8, else cp1251 when that reads as Cyrillic words and
  cp1252 otherwise) and its newlines are read as LF, so the line numbers of
  `docs/FILE:LINE` are the same in the export and in the store. Text only: a
  `.pdf`, `.doc`, `.docx`, `.xls`, `.xlsx`, `.odt` or `.ods` file is refused
  with the way to get text (Word: Save As plain text; PDF: copy the text, or
  `pdftotext FILE.pdf FILE.txt`), and so is a file with a NUL byte in it. A
  file of a name the project keeps already is refused unless `--replace`,
  which keeps the new bytes in place of the old (the earlier bytes are not
  changed: they are not a document of the project any more, and the history
  says so). `add` prints one line per file (`kept`, `replaced`, `already`,
  `refused` with the reason) and exits 1 if any was refused, the others kept
  regardless; the same bytes and name again add nothing (`already`). Without
  `add` the command lists each document: name, size, encoding, lines.
  `export` writes each as `docs/<stem>.txt` in UTF-8 with LF and names them
  in `INDEX.md` with their line counts; `export --refresh` keeps them in step
  with the store (a document replaced or added is drawn again, one removed is
  taken out). `status` counts them, and asks for them (`sclbench docs
  plant.sclb add …`) until the project holds one. The `--agent` prompt tells
  the model to search `docs/` for equipment names, modes and sequences, and
  to cite `docs/FILE:LINE` in the `why` of a name taken from one.
- `sclbench names-from plant.sclb OFFLINE [--folder ID] [--dry-run] [--json]` —
  the plant's own offline project as evidence (rank 3 where the code is equal,
  rank 5 where it differs): for every block of the store's folder that the
  offline folder has under the same kind and number and whose interface record
  is the same by `--names-from`'s rules, each variable's offline name and
  declaration comment become a proposal, source `offline`. The names are the
  ones `vars` lists, so a top-level variable keeps its name and a member its
  last segment (`State`, `xOff`); the positional name stays the key. OFFLINE
  is read by `--names-from`'s parser (a folder id, a project folder or
  `.sclb`, `PROJECT:FOLDER`). Symbols of the offline symbol table that name an
  address differently are proposed under `SYMBOLS`, the row kind `io import`
  and `rename` use. Every row is `proposed`, never accepted: the offline
  declaration is the authors' intent, and the reviewer decides whether the
  variable it declares is the one the upload's code handles. Blocks whose code
  differs get the rows too, the why saying so (`... interface equal, code
  differs`). A variable with a proposal waiting is left as it is, so a second
  run adds nothing; a variable the layer or the block's own text names
  differently, or a name the checks refuse, is reported with its reason.
- `sclbench names plant.sclb [--status S] [--source SRC,…] [--block B,…]
  [--var V,…] [--folder ID] [--json]`, `accept <id>…`, `reject <id>…` — review
  proposals. `--source` takes the source a name has (`user`, `agent`, `llm`,
  `io-truth`, `offline`), so an IO list's hundreds of rows are one review of
  their own. After the names shown, a warning line says the block a build
  writes no source for: the names are decided like any other and then left
  out of the sources, as `status` counts them in one `kept` line per program
  (the first five blocks, the whole list in `--json`; a `propose` batch ends
  with one such line). The reason says `is not SCL (copied as it is)` for a
  block written in STL, LAD or FBD, and the lifter's own only for an SCL
  block it refuses.
  `--var STAT2` takes `STAT2` and its members, not `STAT21`; a
  symbol is asked by its address as typed (`--block SYMBOLS --var M10.3`):
  the whole layer of a large project outgrows what an agent reads at once. `withdraw <id>…` takes proposals back
  before they are decided, all or none: a name accepted or rejected is the
  reviewer's decision and is refused with its status. A withdrawn proposal
  is not `replaced`, which marks a name taken once and keeps its comment
  until another is given; a withdrawn one never was taken. The status and
  the link need schema 3 (`superseded_by`); an older `.sclb` is upgraded
  when opened, under the write lock: commands opening it at once wait for
  the one upgrading it and find it done.
- `sclbench grep plant.sclb PATTERN [--folder ID] [--scl|--stl] [--block
  B,…] [-i] [--count] [--json] [--proposed]` — a regular expression (the
  `regex` crate's syntax) over the code an agent reads: the lifted SCL of
  every FC and FB that lifts, the STL of every other block (a DB's or UDT's
  source), under the names shown and with the STL's DB-member comments,
  exactly the texts of the view's files. One `BLOCK\tLINE\tTEXT` line per
  matching line, LINE counted from 1 in that text; `--count` one
  `BLOCK\tN` per block; exit 1 when nothing matches. `--scl` searches the
  lifted blocks only, `--stl` the STL of every block, lifted or not (a
  lifted block's absolute addresses and their member comments; nothing is
  lifted then). Finding the readers of a DB member or the calls of a block
  takes one command instead of a walk through the blocks. The blocks are
  lifted and decoded on every core with one lifter cache for the DB members:
  a program of some 560 blocks is searched in about a second.
- Planned, not built: `sclbench missing [--format md|csv]` and `answer <id>`
  (missing materials; an answer or `not available`); `symbols list|import|derive`
  (profiles; `symbols` lists the program's symbols today); `anonymize --out <dir>`
  (an anonymous copy for fixtures and pairs). Review of view edits is `view --diff`,
  `view --apply [--accept]` and `view --restore`.

## Guide (GUI)

The GUI opens on a guide for a PLC engineer; the existing views stay as the Workbench for experts, one
toggle in the top bar, and a link from a step into the Workbench comes back with "Back to Guide". All
wording is English and free of internal terms (no lift, store, unit: "reconstruction", "project file",
"names"). Each step's state is derived from the project file every time it is drawn, so reopening resumes
where the user was; nothing about the guide is kept in the GUI.

Without a project the window shows a welcome screen: Open STEP 7 project..., Open .sclb..., recent projects
(kept in `gui.conf`).

1. Project: a STEP 7 project folder (or a `.sclb`). The project file is created beside the folder
   (`<folder>.sclb`, Change location... when it cannot be written there). Shows stations, CPUs, programs,
   block counts. The original project is never changed; names are a layer that can be taken back.
2. Symbols, IO and documents (optional): the symbol table found, a preview; "Save IO table to fill"
   (`io template`: the IO the code uses, for the user to fill from wiring diagrams) and importing it or
   any IO list (.csv, .tsv, .sdf; an .xlsx gets "Save as CSV in Excel first") with its conflicts and
   skipped rows; "Add manuals and descriptions" (`docs add`, text files) with the list of those kept.
3. Reconstruction STL -> SCL: runs by itself on opening; progress and three counts (reconstructed as SCL;
   STL, LAD or FBD kept as they are; not reconstructed yet, kept as they are), the reasons in plain words,
   a block opens with STL and SCL side by side.
4. Names and comments, one of two ways: an OpenAI-compatible endpoint (URL, model, key kept only in the
   user's config with mode 0600 and never shown again, Test connection, Try on 3 blocks, Run, progress,
   Cancel, the host the code goes to and a warning on plain http); or the user's own agent (the export
   folder, a ready task to copy with the exact paths and commands, a live count of the proposals arriving).
5. Review names: per-block summary, accept or reject per block, Accept all with a confirmation that names
   the count, undo of the last batch after a confirmation that names its counts and when it was decided (a
   decision of the command line is a batch too).
6. Save: the build folder for the user's own STEP 7: the new symbol table (Symbols.sdf, to import over
   the old one), the sources to compile (SCL, DB and UDT sources) and order.txt, with short steps for
   SIMATIC Manager, and the HTML report. No VM and no STEP 7 connection is needed; the VM verification
   (import, PLCSIM) stays an advanced option.

## Platforms

The users run sclbench on their own Windows PC beside STEP 7 V5.x (`x86_64-pc-windows-gnu`); Linux is the
development host, where the STEP 7 steps run in a Windows virtual machine. The CLI builds and its tests pass
for both. Per-user files live in one place per platform, set in `crates/cli/src/project/platform.rs`:

| | Linux | Windows |
|---|---|---|
| settings (`llm.toml`, `llm.key`, `vm.toml`) | `~/.config/sclbench/` | `%APPDATA%\sclbench\` |
| reply cache of `name` | `$XDG_CACHE_HOME/sclbench/llm`, else `~/.cache/sclbench/llm` | `%LOCALAPPDATA%\sclbench\cache\llm` |

`~/` in a settings file is the home folder (`%USERPROFILE%` on Windows). Paths shown to the user or stored are
plain (`C:\dir`, never the verbatim `\\?\C:\dir`): the prefix is dropped when the path holds a drive letter and
is shorter than 260 UTF-16 code units, as Windows counts the limit (140 Cyrillic letters are 280 bytes but 140
units). A missing `%APPDATA%`/`%LOCALAPPDATA%` falls back to `%USERPROFILE%\AppData\Roaming` and `...\Local`,
not to "no home folder".

The STEP 7 steps (`sclbench vm import|smoke|status`, `chain run`) run where `vm.toml`'s `mode` says
(`crates/cli/src/project/vm/site.rs`, chosen once; `import` and `smoke` only see the `Site` trait). `guest`
(the Linux default, the development host) drives a VM through the qemu guest agent: files go through a shared
folder, a scheduled task of the interactive user starts the job. Each guest command writes a marker of its own
first (`vm/guest.rs`): qemu-ga finds a `guest-exec-status` by the first status it keeps with that pid, keeps one
until it is reported exited, and Windows reuses pids soon, so a status left unfetched (a call timed out or
interrupted on the host) answered a later command (12-07: a kill read the `schtasks /Query` of an earlier
`vm status`); an exited status without the marker is reaped by that answer and the pid asked for again, and is never taken for
the command's own (none left after it: the command fails with it, a script PowerShell cannot parse or another
host process's command). A command the host
gives up on (its time limit, too many answers of other commands) is stopped (`taskkill /F /T`, only a process
whose command line holds the marker) and its status fetched, both bounded; the error says what became of it. A
host process interrupted, or an agent that stopped answering, still leaves the status behind. `local` (the Windows default; no `vm.toml`
needed) runs the same `tools/step7/*.ps1`, embedded in the binary, as the current user in 32-bit PowerShell
(`%SystemRoot%\SysWOW64\WindowsPowerShell\v1.0`) on the paths as given, with the working copies under
`%LOCALAPPDATA%\sclbench\work`. The stall watch reads the log file itself; a stall, the time limit or a
cancelled run ends the launcher's process tree with `taskkill /T /F` and the leftover STEP 7 helpers
(s7sclapx, s7kafapx, s7wsvapx, s7tgtopx) by name. In local mode those helpers running before a job are the
user's own editors, so the job refuses (naming them; `--kill-step7` stops them, as the guest mode always does).
A window left open also stops a job (12-07: the "Communication Settings" of `SCSDialogX`, left by a stalled
smoke test, failed every AWL batch of the next import). The titled windows of the interactive session are
classed by process (`vm/dialogs.rs`): `s7…apx`, `s7tgtopx`, `s7elonls64` and `SCSDialogX` block, `TextInputHost` and
`powershell` are harmless, others are shown only. Before each job (so before each VM step of a chain) the
blocking ones are handled like leftover helpers: the guest mode closes their processes by PID and refuses if
one stays, local mode refuses without `--kill-step7`; a list that cannot be read refuses too. `vm status`
exits 1 on a blocking window. A stall closes them as well and reports the log's last line and the likely cause
(a blocking window other than PLCSIM's first); with no blocking window it says that the script itself may hang
(12-07: a smoke test past `stop PLCSIM` never wrote `done`). Before anything is stopped, a stalled or timed
out job's log, summary JSON and buffer are fetched into `--out`; a stall whose JSON is whole (it parses and has
`finished`) is a finished job without its end line, warned of and taken as done, in both modes. The scripts try
a refused log line again and never throw for it. A window list answered without an exit code or not written is
asked once more; in the guest the list's task left by an earlier look is stopped and removed first. The list
holds every visible window with a title (`EnumWindows`), not each process's main window: a dialog a process opens
over its main window is another window (12-08: S7kafapx's "Automation License Management - STEP 7" hung an import
and a list of main windows did not show it). That dialog, STEP 7 finding no licence key, is named apart: closing it
helps nothing, so a job refuses to start and says to restart the machine (it brought the key back) and not to
activate a trial key.
NotiFile.dat/RegFile.dat rights are read locally; `--fix-acl` changes nothing there and the refusal prints the
`icacls` line for an administrator. A job ends on a line of its own script (`markers.rs`: `sclb-import-done`,
and `HH:mm:ss done` after the smoke test's JSON is whole), the `transcript end` footer of older copies staying
accepted; `Stop-Transcript` writes that footer in the console's language, so it alone ends nothing reliably.
Only the command lines, paths and markers are tested without Windows. The pack was run once on Windows with
STEP 7 (12-03, in the VM): import, export, build and a local `vm import` (71 compiled, 0 failed; verify 259/260,
FC27 the known limit). Under wine the GUI panics at start (gpui finds no system font); natively it opens since
gpui's shaders are compiled ahead (`third_party/gpui-shaders.ps1`); the Guide was walked through on 12-09
(holdout D, a path with Cyrillic, `&` and brackets). Its children (the jobs and `docs --json`) and the local-mode
PowerShell get `CREATE_NO_WINDOW` (no console flashes), and a release GUI is `windows_subsystem = "windows"`.
A file is opened by `ShellExecuteExW`, not `cmd /C start` (which reads `&`, `(`, `)` and `%` in a path as its
own syntax), on a thread of its own in a single-threaded COM apartment: the shell pumps the calling thread's
messages, and called from a click handler it let gpui's window procedure be entered again, which panics where
it cannot unwind (12-09: "Open" on the IO table ended the GUI, 0xc0000409, once in six). A file no program
opens gets Windows' "Open with" (the association left as it is), else it is shown selected in its folder, and
the card says so beside its button (12-09: "Open report" did nothing and said nothing, `SE_ERR_NOASSOC`).
`tools/win_pack.py` cross-builds both exes and packs them with the scripts and a README.

## Later

- GUI for Windows and Linux with the familiar layout: the project tree on the
  left following the SIMATIC Manager structure (project, program, Sources,
  Blocks, Symbols), own icons and wording. A first one (`crates/gui`, gpui)
  shows blocks, lifted SCL and STL, names variables of a `.sclb` (F2) and
  decides the agents' proposals.
- SCL → STL emitter built from templates seen in pairs, to check lifted SCL
  without the Siemens compiler.
- MCP server mode.
- Symbols, hardware and NetPro read from the project folder instead of
  `.sdf` and `.cfg` exports. The open-source readers known to us are LGPL;
  their code is not read when writing ours.

## Open questions

1. Which interface names does a generated source of uploaded blocks show
   exactly, and what survives in block headers? Needs a real upload export.
