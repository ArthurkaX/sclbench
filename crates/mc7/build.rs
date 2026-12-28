//! `src/sysif.txt` (the Standard Library's SFC and SFB interfaces) is not in
//! the repository: where it is missing this build embeds no table, and
//! sclbench loads a kept table from the user's cache (or makes one from
//! STEP 7's Standard Library on Windows); without any, stubs of system blocks
//! keep the positional names STEP 7's own STL prints (`IN0`, `OUT5`). A build
//! without it warns; `SCLBENCH_REQUIRE_SYSIF=1` refuses the empty embedded
//! table for gates and acceptance runs.

use std::io::ErrorKind;
use std::{env, fs, path::Path};

const MISSING: &str = "crates/mc7/src/sysif.txt is missing, so this build embeds no Standard Library interface table; sclbench uses the kept table in the user's cache, or makes one from STEP 7's Standard Library on Windows; without one SFC/SFB stubs keep positional names; run `sclbench sysif build STDLIB` or copy crates/mc7/src/sysif.txt from the main checkout";

fn main() {
    let source = Path::new("src/sysif.txt");
    println!("cargo:rerun-if-changed={}", source.display());
    println!("cargo:rerun-if-env-changed=SCLBENCH_REQUIRE_SYSIF");
    let text = match fs::read_to_string(source) {
        Ok(text) => text,
        Err(err) if err.kind() == ErrorKind::NotFound => {
            if matches!(env::var("SCLBENCH_REQUIRE_SYSIF").as_deref(), Ok("1")) {
                panic!("{MISSING}");
            }
            println!("cargo:warning={MISSING}");
            String::new()
        }
        Err(err) => panic!("cannot read {}: {err}", source.display()),
    };
    let out = env::var("OUT_DIR").expect("cargo sets OUT_DIR for a build script");
    fs::write(Path::new(&out).join("sysif.txt"), text).expect("OUT_DIR is writable");
}
