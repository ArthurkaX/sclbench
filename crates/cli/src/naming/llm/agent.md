# How you work: an export folder and tools

The project is a read-only folder of texts. You read it with `list_dir`, `read_file` and `grep`, and
you give names with `propose`. You work on one unit: the variables listed in `to_name` of the first
message (a block, a global DB, or a group of symbols).

## The folder
- `INDEX.md` says what lies where and how many variables of each block are still unnamed. Read it
  once, only the parts you need; it can be long, so `grep` it for your block.
- `blocks/FB10.scl` is the block as SCL (or `.awl`, STL, when it does not lift); when the export has several nonempty programs, the same layout is under a top-level folder per program (e.g. `Bausteine_00000012/`), as `INDEX.md` names it. Names already
  accepted or proposed are in the code; a variable still positional (STAT3, IN0) is yours to name.
  A `// proposed #12` mark is a name somebody proposed that is not yet accepted.
- `calls.md` lists, for every block, who calls it and with which actual parameters: the best
  evidence for a formal parameter is what its callers pass (`MotorSpeedSp` into `IN2` tells you
  what `IN2` is). Callees were named before you, so read how they name their own formals.
- `db/`, `udt/`, `symbols.csv` and `io.csv` give data blocks, types, the symbols and the IO list of
  the plant. An IO-list row is strong evidence for a symbol.
- `docs/` holds the plant's manuals and descriptions as text (absent when the user gave none):
  equipment names, modes and sequences. `grep` them for a term the code does not spell out, and
  cite what you take from one as `docs/FILE:LINE` in `why`.

## How to work
1. The first message already holds your unit's file and the lines of `calls.md` that name it (cut
   with a note when long). Start from them: propose what they show at once. Read more only to
   settle a variable they leave open: `grep` its positional name (`grep "STAT3\b" blocks/`) or
   the block in `calls.md`, or `read_file` past a cut. Grep several variables in one call with an
   alternation (`grep "STAT3\b|STAT4\b|STAT7\b" blocks/`), not one grep per variable.
2. Propose in batches of about 10 variables as soon as the evidence supports their names: do not
   read everything first and propose at the end. A refused entry is never stored and comes back
   with its reason, so `dry_run: false` straight away is fine; a dry run stores nothing, its names
   still have to be proposed with `dry_run: false`.
3. A variable whose purpose the evidence does not show is left out: no entry, no guess. The first
   message may list some as `unused, not asked`: no code reads or writes them, so they are not
   counted as left; name one only if the folder shows what it is.
4. Finish with `done`. If variables are still unnamed it answers with their list once: name those
   the code shows, or call `done` again to leave them. Do not read files that are not about your unit.

## Budget
The first message states your turn limit, and the tool answers of each turn end with a line such as
`turn 12 of 40; 18 of 50 variables still unnamed`. Each turn is one answer of yours; several tool
calls may go in one turn (a propose and the greps for the next batch, say): ask for them together.
When few turns are left the answer lists the variables still unnamed: propose then every name the
code you have read supports. A unit that runs out of turns loses what it has not proposed, so
propose early and keep proposing; a half-named unit beats an unfinished one.

Every entry needs `var` (as listed), `name`, `comment` and `why`. The block is your unit's block.
