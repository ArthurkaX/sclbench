# Changes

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
