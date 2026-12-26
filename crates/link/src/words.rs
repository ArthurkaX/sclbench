//! The words a person reads for a write's steps and phases: the ids the events carry
//! (`Step::name`, `Progress::phase`) in plain words, one table for both sides, so that the GUI's
//! card and the tray's tip say the same. An id this table does not know is shown as it is: a
//! newer daemon's phase still reads.

use crate::msg::{Target, WriteBuild};

/// The refusal of a patch that compiles nothing: nothing changed since the write it was cut
/// against. Not a failure: the GUI tells it apart from the other refusals by this start.
pub const NOTHING_TO_PATCH: &str = "patch.txt compiles nothing";

/// Whether a refusal is [`NOTHING_TO_PATCH`]: there was nothing to write.
pub fn nothing_to_write(why: &str) -> bool {
    why.starts_with(NOTHING_TO_PATCH)
}

/// A phase id as words: `compile` → `Compiling`.
pub fn phase(id: &str) -> &str {
    match id {
        "checks" => "Checking STEP 7",
        "copy" => "Laying out the copy",
        "list" => "Adding the copy to SIMATIC Manager",
        "same" => "Comparing the project with the original",
        "before" => "Copying the project aside",
        "original" => "Laying out the original from the project file",
        "sources" => "Putting the sources into the sync folder",
        "prepare" => "Preparing the import",
        "symbols" => "Importing the symbols",
        "compile" => "Compiling",
        "generated" => "Compiling generated sources",
        "put-back" => "Putting originals back",
        "restamp" => "Compiling kept blocks again",
        "drop" => "Removing dropped blocks",
        "ledger" => "Recording the import in the ledger",
        "verify" => "Verifying",
        "sync" => "Writing the sync folder",
        "snapshot" => "Reading the project",
        "online-list" => "Reading the CPU's blocks",
        "online-compare" => "Comparing with the project",
        "online-scratch" => "Copying the project to a scratch copy",
        "online-upload" => "Uploading the block from the CPU",
        "online-decode" => "Decoding the block",
        "generate" => "Reading blocks from STEP 7",
        "write" => "Writing files",
        "git" => "Committing",
        "ask" => "Waiting for your choice",
        other => other,
    }
}

/// Where a run is, as both sides write it: `Compiling FB12 · 34 of 103`, `Verifying`.
pub fn doing(id: &str, item: Option<&str>, done: Option<u64>, total: Option<u64>) -> String {
    let mut s = phase(id).to_string();
    if let Some(item) = item {
        s = format!("{s} {item}");
    }
    match (done, total) {
        (Some(d), Some(t)) => format!("{s} · {d} of {t}"),
        (Some(d), None) => format!("{s} · {d}"),
        _ => s,
    }
}

/// A step id as words, for `Step 4 of 6 · Import`.
pub fn step(id: &str) -> &str {
    match id {
        "checks" => "Checks",
        "copy" => "Copy",
        "list" => "Add to SIMATIC Manager",
        "same" => "Compare",
        "before" => "Copy aside",
        "sources" => "Sources",
        "import" => "Import",
        "verify" => "Verify",
        "sync" => "Sync folder",
        other => other,
    }
}

/// A new copy: laid out, listed, written, verified, synced.
pub const NEW_COPY: [&str; 6] = ["checks", "copy", "list", "import", "verify", "sync"];
/// The user's own copy of the original: found equal, copied aside, written.
pub const USER_COPY: [&str; 6] = ["checks", "same", "before", "import", "verify", "sync"];
/// The changes since a write, into the copy it made.
pub const PATCH: [&str; 5] = ["checks", "before", "sources", "import", "verify"];

/// The order file of the changes since a write.
const PATCH_ORDER: &str = "patch.txt";

/// The steps a write goes through, in their order (the `step` events it sends end them).
pub fn steps(w: &WriteBuild) -> &'static [&'static str] {
    match (&w.target, w.order == PATCH_ORDER) {
        (Target::Copy { .. }, _) => &NEW_COPY,
        (Target::Path { .. }, false) => &USER_COPY,
        (Target::Path { .. }, true) => &PATCH,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_as_words() {
        let table = [
            ("compile", "Compiling"),
            ("put-back", "Putting originals back"),
            ("drop", "Removing dropped blocks"),
            ("generate", "Reading blocks from STEP 7"),
            ("online-list", "Reading the CPU's blocks"),
            ("online-compare", "Comparing with the project"),
            ("online-scratch", "Copying the project to a scratch copy"),
            ("online-upload", "Uploading the block from the CPU"),
            ("online-decode", "Decoding the block"),
            ("generated", "Compiling generated sources"),
            ("original", "Laying out the original from the project file"),
            ("a-new-phase", "a-new-phase"),
        ];
        for (id, want) in table {
            assert_eq!(phase(id), want);
        }
        assert_eq!(step("import"), "Import");
        assert_eq!(
            doing("compile", Some("FB12"), Some(34), Some(103)),
            "Compiling FB12 · 34 of 103"
        );
        // a total without a count is not shown: nothing is counted yet
        assert_eq!(
            doing("prepare", None, None, Some(103)),
            "Preparing the import"
        );
        assert_eq!(
            doing("before", None, Some(7), None),
            "Copying the project aside · 7"
        );
        assert_eq!(step("later"), "later");
    }

    #[test]
    fn steps_by_target() {
        let w = |target, order: &str| WriteBuild {
            sclb: String::new(),
            build: String::new(),
            plc: "PLC".into(),
            target,
            order: order.into(),
            verify: true,
            original: None,
        };
        let copy = Target::Copy {
            copy_to: "D:\\S7\\A_R".into(),
            name: "A_R".into(),
        };
        let there = || Target::Path {
            path: "D:\\S7\\A".into(),
        };
        assert_eq!(steps(&w(copy, "order.txt")), NEW_COPY);
        assert_eq!(steps(&w(there(), "order.txt")), USER_COPY);
        assert_eq!(steps(&w(there(), "patch.txt")), PATCH);
        // every step has words of its own
        for id in NEW_COPY.iter().chain(&USER_COPY).chain(&PATCH) {
            assert_ne!(step(id), *id, "{id}");
        }
    }
}
