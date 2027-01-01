# Changes

## 0.7.0 (2027-01-01)

New:

- S7-1500 card blocks with LAD networks go into the TIA Portal project as ladder: `card build` writes an FB or
  a ProgramCycle, CyclicInterrupt or PostServo OB as SimaticML `NAME.xml` when every network in it is LAD or
  SCL made of elements sclbench knows (FB calls, TON, R_TRIG, PUT/GET, PID_Compact, the motion
  instructions, indexed array members). Another block is left out as before, with the reason.
- Axes: technology objects of motion are written to `tia-tech-objects.txt` and created by `tia create`. The
  parameters of positioning and synchronous axes (version 4.0) go along in `tia-tech-parameters.txt`; those of the drive
  and the encoder are listed in `tia-notes.txt`, to be set after the drive is connected.
- Cycle time, phase offset and priority of the card's OBs are written to `tia-ob-attributes.txt` and set in TIA Portal.
  A cyclic interrupt OB whose cycle time the card does not give is noted: TIA then uses its default 100 ms.
- Keep a card folder or image in a project with `sclbench import --card CARD PLANT.sclb`. `status` lists its
  blocks, `export` writes their texts, `docs` keeps the plant's texts beside them, and
  `build PLANT.sclb OUT --target tia` writes what `card build` does.
- `sclbench card diff A B [--json] [--text BLOCK] [--dicts DIR]` compares two cards (folder, `.img` or
  `.sclb`): blocks, tag tables and texts. A block with parts that could not be read is never called equal.
- Blocks get their symbol names in TIA Portal: `build --target tia` writes `tia-block-names.txt` and `tia create`
  renames the blocks after the import (`--keep-numbers` leaves FC10, DB20). Refused names are listed.
- `card build` writes the user's own IEC timer and counter DBs (`IEC_TIMER`, `IEC_COUNTER`) instead of leaving
  them out.
- `tia create` activates the project languages the imported blocks have texts in.
- `tia create` reports a DB as `FAILED` when TIA Portal made it without its members.

Fixed:

- `s7daemon-cli tia create` imports blocks whose names hold `[`, `]` or `..` (`Valves[0..100]`): TIA Portal refused
  them as names of an external source.
- `tia-verify` no longer reports false differences for the empty network TIA Portal adds to an empty block, system
  functions it writes by name, peripheral word addresses with a tag, and pointers into a DB. A header comment TIA Portal
  moves within the header is matched and counted in the report.
- `build --target tia` writes `{ S7_Optimized_Access := 'FALSE' }` in every block. Without it an S7-1500
  refused the blocks reading a DB by address: a real program of 90 blocks went from 69 imported to 87.
- `s7daemon-cli tia create` says how to get LAD and FBD on an S7-1500, where TIA Portal does not switch STL blocks:
  switch and compile on an S7-300/400 CPU, then `Migrate to S7-1500`.
- `sclbench card text` and `card build` write `VAR CONSTANT` sections, and `tia-left-out.txt` names technology objects.
- `card build` writes the blocks of a card whose LAD or FBD networks are all empty (often OB82, OB86, OB121); it left them out.
- The TIA sources of a card quote member names as TIA Portal does: names reading as a block or an address (`Fb`, `Fb1`,
  `T1`) and names with a trailing underscore. TIA Portal refused them, or made a DB with a member `Fb` empty.

## 0.6.0 (2027-01-01)

New:

- From an S7-1500 memory card to a TIA Portal project: `sclbench card build CARD OUT` writes a folder
  `s7daemon-cli tia create --build OUT` makes a project from, with the sources, the order to compile them
  in, the PLC tags and, when the card names it clearly, the CPU. A block that cannot be written whole (LAD, FBD and Motion
  networks, know-how protection, unread parts) is left out and listed in `tia-left-out.txt` with the reason.
- LAD and FBD in TIA Portal: `build --target tia` lists in `tia-graphic.txt` the blocks that were LAD or FBD
  in STEP 7, and `tia create` says how to switch them back in TIA's project tree. TIA redraws them
  itself, network by network; what it cannot draw stays STL. Tried on an S7-300 program, not on S7-1500.
  Comments of single STL rows are lost in the redrawn networks.
- `build --target tia` writes names instead of DB addresses (`"DB5".Speed` for `DB5.DBW 4`) where the DB's
  own layout proves the member; `tia-notes.txt` counts what was named and what was kept, with the reason.
- `sclbench hmi diff A B --html FILE.html` writes the comparison of two panel projects as one printable page.
- `sclbench project failsafe PROJECT|PLANT.sclb [--out FILE.html]` lists the failsafe blocks of a program and
  prints the user's own for a safety engineer to read. It never generates F-blocks, and every page is
  marked `NOT VERIFIED - NOT SAFETY SOURCE`.

Fixed:

- `build --target tia` of a program with a symbol table named blocks by their symbols, which TIA Portal does
  not know, and the blocks using them were refused. They are now named as TIA names them (`"DB20"`,
  `"FC10"`); symbols of peripheral words and of system functions become their addresses and numbers.
- `s7daemon-cli tia create` imports once more, after a compile, the sources TIA Portal refused only
  because the blocks they use were not compiled yet. A block still not consistent is reported as `FAILED`.
- `sclbench tia-verify` no longer reports as different what TIA Portal only spells its own way on export.
- `sclbench card text` writes the block's comment, names the instruction of a system instance DB with its
  version, and quotes header values TIA Portal refuses bare.

## 0.5.0 (2026-12-31)

New:

- TIA Portal: `sclbench build --target tia` writes the recovered program as TIA external sources
  (`.scl`, `.awl`, `.db`, `.udt`) with the compile order, the I/Q/M/T/C tags, the CPU and notes on what
  was rewritten. Failsafe blocks and Siemens communication blocks calling SFC 131-134 are left out
  and listed with the reason.
- `s7daemon` tells whether SIMATIC Manager or TIA Portal is in front: the same hotkey opens TIA's own
  commands, export to a git folder and a new project from a build. `s7daemon-cli tia
  list|blocks|export|sync|create` does the same on the command line. Needs TIA Portal with Openness;
  tried with V18.
- `sclbench tia-verify BUILD EXPORT` compares the texts TIA Portal exports with the build. It compares
  texts, not behaviour or compiled code.
- S7-1500 memory cards: `sclbench card list|text|tags|xml` reads a card folder (PLCSIM Advanced too) or
  a `.img` image. SCL, STL, DB and UDT come out as text with their comments, the PLC tags as a table
  `io import` reads. LAD and FBD networks are named, not drawn; protected blocks are not opened. The
  dictionaries it needs are not included: README "S7-1500 memory cards" says where to get them.
- `io import` takes `TIMER` on `T` and `COUNTER` on `C` addresses.

## 0.4.2 (2026-12-30)

New:

- The comparison of a WinCC flexible panel with its `.hmi` project covers what screen buttons and
  fields do: click, press, release, select, change and finish input, with their functions, tags
  and bits, in order. `sclbench hmi show` lists them per screen. Before, buttons of `.hmi`
  projects were only named as not compared.
- Animations are read and compared at each paired widget: which tag drives it, colours, ranges
  and flashing of the appearance, the visibility and enable state with its range, and the range
  and distance of a vertical movement. `sclbench hmi show` names them (`appearance by TAG`,
  `visible by TAG`, `hidden by TAG`, `enabled by TAG`, `moves by TAG`) in text and JSON.
- `Compare panels…` opens from the welcome screen too, without a `.sclb` project. The folder of a
  file from disk stays visible after comparing (whole path in the tooltip), and `N`/`P` go on
  through the sections while no filter is set.

Fixed:

- `hmi diff` in 0.4.1 dropped the bit number of a panel's `SetBitInTag`/`ResetBitInTag`/
  `InvertBitInTag` action, so setting bit 3 and setting bit 5 compared equal. Compare such a pair
  again. The step of `IncreaseValue`/`DecreaseValue` is read as well.
- Panel widgets with a visibility, enable or movement animation were missing from `hmi show` and
  the comparison; they stand in their place now.
- A freshly saved `.hmi` project gives its screen sizes and field tags; before, they could be
  unread and shown as a difference (`0x0`, `none`).
- The condition of a visibility animation is no longer listed as a limit of its tag.
- What the compiler gives the `ACK` key and the alarm window key by default is explained as a
  compiler addition, not reported as a difference.

Not compared yet, and named with a count in each result: visibility by a single bit of a word,
animations that disable a widget, movements other than vertical, a few appearance details,
recipes of `.hmi` projects and pictures.

## 0.4.1 (2026-12-30)

New:

- The Guide's Evidence step has `Compare panels…`: two panels or `.hmi` projects, from disk or kept
  in the project, side by side in a window with a section each for screens, keys and buttons,
  tags, alarms, text lists, limits, connections and the rest. It only reads (opening files from
  disk does not add them to the `.sclb` or modify either file), says what was not compared, and
  never calls two panels equal while anything was left out. Compiler additions are explained once,
  the full not-compared list is on demand, and `Ctrl+F` filters the rows.
- A WinCC flexible `.hmi` project gives its screens (texts, idle buttons, numeric and symbolic
  fields, with their place, caption or tag), its constant tag limits and what each key does on
  each screen: `sclbench hmi show FILE.hmi [--json]`. Texts longer than 100 characters are read
  whole; whatever cannot be read is counted with its reason. Button events, screen lifecycle
  events and recipes are not read yet.
- `sclbench hmi diff` and the window compare the screens, key actions and limits of a `.hmi`
  project with a panel or another project. What the compiler adds to a panel (an access level
  around an action, the acknowledgement after `ACK`) is explained once and is not a difference.
- `sclbench hmi diff` compares what keys and buttons do, naming screens and tags, on every
  screen and globally; widgets by caption, tag, text list and position; and limits by content.
  It names everything it did not compare or could not read, with counts and reasons (other devices,
  templates, unread items and parameters), also in JSON (`not_compared` with stable keys).
- Panel actions `SetLanguage`, `ActivatePreviousScreen` and `SetDeviceMode` are read and
  compared by value; `MessageWindow` ops 6 and 7 read as `ShowAlarmWindow()` and
  `HideAlarmWindow()`.
- `sclbench vm status` counts STEP 7's project list and, from 300 entries, says what STEP 7
  pays on every change of a block (about 0.8 ms per project); an unreadable list is reported as
  unknown, never as an error.

Fixed:

- `hmi diff` in 0.4.0 said nothing when only the action of a button or key had changed. Compare
  such a pair again.
- A caption with no text in one language on a panel is read as empty; before, an unrelated system
  message stood in its place in `hmi show`, the export and the comparison.

## 0.4.0 (2026-12-29)

New:

- The Guide's step 2 is Evidence: what is known of the plant besides the code, a section per
  kind (projects, panels, IO list, symbol tables, documents), what each file gave and what is
  still missing. `sclbench evidence PLANT.sclb` says the same on the command line, and quotes
  both sources where they name one address differently.
- The IO table is also an Excel workbook: `sclbench io template PLANT.sclb IO.xlsx` writes every
  address the code uses with its type, you fill in tag and description, and `io import` reads it
  back.
- WinCC flexible `.hmi` project databases (SQL Server data file versions 611 and 782) are read
  without WinCC flexible: tags with addresses and comments, bit alarms, text lists, languages.
  They are kept in the `.sclb` and serve as evidence beside the panel backups.
- `sclbench hmi diff A B` compares two panel files, for example a `.hmi` project with the backup
  of the panel: tags, alarms, text lists, languages and connections.

Changed:

- `io import` reads one strict table (`Address;Tag;Type;Description;Device;Sheet`) and no longer
  guesses the columns of any other list. Every unreadable row is listed before anything is
  written. STEP 7 symbol tables are read as before; an IO list kept by an earlier version has to
  be imported again from the template.

Better:

- s7daemon and the Guide say in plain words what a read IO list or panel gave; panel tags without
  a PLC address are named as such.

## 0.3.0 (2026-12-28)

New:

- After a write, step 6 lists the blocks that still differ from the original: Compare side by
  side, Accept with a reason (or Withdraw), and missing or failed blocks named without Accept.
  Accepting a difference keeps it accepted while the content is unchanged; the HTML report
  marks those no longer valid.
- `Keep the original` in step 6 keeps a lifted FC or FB as the original in later builds and in
  the written copy, with its cut sources, callers, backup and a reason; it can put the original
  back now, and a withdrawn keep has `Undo` while the copy is unchanged.
- The same keep from the command line is `sclbench keep-original` and
  `s7daemon-cli keep-original` (with `--dry-run`).
- The SFC/SFB interface table of STEP 7's Standard Library is chosen at run time: built in when
  present, else the user's cache, else on Windows made once from the user's STEP 7 library.
  Without one, system-block calls keep positional names and some SCL blocks that call them are
  copied. `sclbench sysif build STDLIB [--out FILE]` and `sclbench sysif status` make and
  inspect it.

Better:

- Step 6's write card names the open project's full path, offers `Make a new copy instead`, and
  scrolls its confirmation, refusal and failure into view; narrow windows wrap rows without
  breaking state words.
- `Take from CPU` and `Update source`: several blocks of one SCL source that depend on each other
  are updated together when one alone would be refused; option lines no longer leak onto later
  units; source checks treat array-bound blanks, named symbols and DB member addresses and
  widths alike; source-only initial values are a take option.
- A DB source follows its DB text; unsynced edits and untouched units stay; a changed neighbour
  is proven already stale before an update refuses.
- Compare STEP 7 and disk shows a block without text neutrally as `no source in STEP 7`;
  Compare with upload names the upload, counts names, comments and titles alike, and calls the
  backup the project backup.
- s7daemon's quick window refreshes a sync state read before showing, says what runs, has one
  key legend, greys `Create .sclb` without a sync folder, shows settings values in use, sizes
  the confirm card and gives the merged-source card Confirm/Cancel; its messages say
  `reconstruct`.
- Compare with CPU and upload keep window focus on row click, select all with Ctrl+A and allow
  `/` in Search; status lines wrap and clear per comparison, a new `Show difference` waits
  behind a running one, `Name M` stays on marked STL blocks, and a failed run names its block
  and error.
- Workbench's counters sit in a wrapping status line; the write card puts the next run below the
  result and the guide scrolls to the bottom; A/B has `Browse...`; backticks are gone and "store"
  reads "project file".
- Progress bars are still and the elapsed time updates once a second: no per-frame animation in
  the window, so writes are much faster on a PC without a graphics card.

Fixed:

- A new copy of a project whose STEP 7 language is not installed (for example a project from a
  Windows of another language) gets an installed language first before STEP 7 opens it; the
  original and the user's own copy are left alone.
- `Take from CPU`: an empty CPU listing is no connection with what to check; an SCL OB is refused
  before the take; lift refusals are in words; a block only offline says to download or delete
  it; an `Update source` next step is named only when it applies.
- s7daemon's classic menu keeps its mnemonics and shows why a row is greyed; Commit drops the
  last run's line; a cancel during a write's import is remembered and stops before verify.
- Keep the original: the window's dry run is quiet; an interrupted or lost run says whether the
  copy changed and names the backup; a changed plan or stored original refuses the old
  confirmation.
- Keep the original: a failed run puts back only the files it wrote itself; work saved in the sync
  folder meanwhile, other commits and staged files stay, and what changed since is named. An
  interrupted one stops every later write into that copy until it is put in order.
  A setting s7daemon stored itself (the remembered upload) does not stop it.
- A project whose blocks cannot be listed refuses a take before any backup or write; a rollback
  removes a block only when it was proved absent before.
- A block has either an edit or a kept original, also with two commands at once; a build names both
  ways out for a file that holds both. A take refuses a block whose original is kept, before
  anything is written.
- Edits for the linked `.sclb` are queued on disk before the sync state moves, so a run stopped
  halfway loses none: `R Record edits in sclbench` records the rest.
- A compiler option changed only on disk is no longer overwritten without a word, and a replacement
  that would change the options of another block is refused.
- Step 6 reads its list and colour again after `Check` and when the window comes back to a changed
  copy.

## 0.2.0

New:

- `s7daemon`, a tray companion for SIMATIC Manager: the open project as text files in a git
  folder, synced both ways, with a conflict window.
- Compare the open project with the CPU (read-only) or with an uploaded project, see both texts
  side by side, and take single blocks into the project. The project is backed up before each
  take, in a hidden folder beside it.
- Names and comments that a taken block lost come back from the backup.
- The Guide's last step writes the build into STEP 7 itself: into a new copy of the original, or
  only the changes into the copy written before.
- `hmi`: tags, alarms and screens of WinCC flexible panel backups as evidence for names.
- `project stamps`: the time stamp conflicts STEP 7 would report. Imports now cure them where
  the block's code stays the same.
- `online compare`, `project sources`, `project restore`, `project diff-text`.

Better:

- `names-from` takes several offline projects, and finds a block that has another number there.
- `edit --check` says what `edit` and `build` would refuse, before anything is written.
- `build` writes correct sources for many more STL blocks, and copies a block whose text would
  not compile to the same code.
- The STEP 7 steps run in Rust programs over STEP 7's COM interface instead of PowerShell
  scripts, and import faster.

The format of the `.sclb` file is the same as in 0.1.0.

Not included: the interfaces of STEP 7's own SFCs and SFBs. Some SCL blocks that call one are
copied instead of lifted; "Build from source" in the README says how to add them.

Not tested: a real CPU (only PLCSIM), and TIA Portal projects (not supported).

## 0.1.0

First public build.
