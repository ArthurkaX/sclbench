//! `sclbench verify` on a synthetic oracle project (`$HOME/Scratch/sclbench/oracle/awlp1`, two
//! FCs compiled from our own sources) and a copy with one byte of an FC's code
//! changed. The test passes without the project, as the repository does not
//! hold it.

use sclbench_s7p::SubblockKind;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn oracle_project() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let path = Path::new(&home).join("Scratch/sclbench/oracle/awlp1");
    path.is_dir().then_some(path)
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        match entry.file_type().unwrap().is_dir() {
            true => copy(&entry.path(), &target),
            false => {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }
}

fn verify(orig: &Path, new: &Path) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_sclbench"))
        .arg("verify")
        .args([orig, new])
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
    )
}

#[test]
fn a_changed_code_byte_is_found() {
    let Some(orig) = oracle_project() else { return };
    let (code, text) = verify(&orig, &orig);
    assert_eq!(
        (code, text.lines().last()),
        (
            0,
            Some("code equal 2/2, data equal 0/0, missing 0, extra 0")
        )
    );

    // FC924's ten code bytes, found in the memo file and changed in a copy
    let new = Path::new(env!("CARGO_TARGET_TMPDIR")).join("verify-awlp1");
    let _ = fs::remove_dir_all(&new);
    copy(&orig, &new);
    let memo = new.join("ombstx/offline/00000001/SUBBLK.DBT");
    let project = sclbench_s7p::Project::open(&orig).unwrap();
    let blocks = project.blocks(None).unwrap();
    let fc = blocks.iter().find(|b| b.number == 924).unwrap();
    let wanted = &fc
        .subblocks
        .iter()
        .find(|s| s.kind == SubblockKind::FcCode)
        .unwrap()
        .code;
    let mut bytes = fs::read(&memo).unwrap();
    let at = bytes
        .windows(wanted.len())
        .position(|w| w == wanted.as_slice())
        .unwrap();
    bytes[at + wanted.len() - 1] ^= 1;
    fs::write(&memo, bytes).unwrap();

    let (code, text) = verify(&orig, &new);
    assert_eq!(code, 1);
    assert!(text.contains("FC923\tequal\n"), "{text}");
    assert!(text.contains("FC924\tdiffers MC5CODE\n"), "{text}");
    assert!(
        text.ends_with("code equal 1/2, data equal 0/0, missing 0, extra 0\n"),
        "{text}"
    );
}
