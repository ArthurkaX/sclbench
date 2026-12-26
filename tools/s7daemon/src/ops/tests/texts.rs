//! Explicit file exports use the existing sync, source ownership and stamps.
use super::*;
use crate::config::Texts;

const DB: &str = "DATA_BLOCK DB 1\nVERSION : 0.1\nBEGIN\n   a := 2;\nEND_DATA_BLOCK\n";

fn run(sync: &SyncDir, project: &ProjectRef, s7: &mut Fake) -> Report {
    export_with_texts(
        sync,
        project,
        s7,
        &mut Always(Resolution::Skip),
        None,
        Texts::Files,
    )
    .unwrap()
}

#[test]
fn missing_renderer_and_missing_snapshot_use_step7() {
    for snapshot in [true, false] {
        let (_tmp, sync, project) = setup("texts-missing");
        let mut s7 = Fake::new(&[("DB1", DB)]);
        s7.use_snapshot = snapshot;
        let r = run(&sync, &project, &mut s7);
        assert!(
            r.ok && r.summary.contains("warning:")
                && r.summary.contains("0 from files, 1 from STEP 7"),
            "{r:?}"
        );
        assert_eq!(s7.generate_calls, 1);
    }
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn renderer(tmp: &Tmp, sync: SyncDir) -> SyncDir {
        let exe = tmp.0.join("sclbench");
        fs::write(&exe,r#"#!/bin/sh
set -eu
test "$1 $2 $4 $6" = "project stl --generate-source --out"
echo call >> "$0.calls"
if test -f "$0.fail"; then exit 1; fi
while read -r folder name; do
    test "$folder" = 00000001
    mkdir -p "$7/$folder"
    file="$7/$folder/$name.awl"
    case "$name" in
        DB1) printf 'DATA_BLOCK DB 1\r\nVERSION : 0.1\r\nBEGIN\r\n   a := 2; \r\nEND_DATA_BLOCK\r\n\r\n' > "$file";;
        UDT2) printf 'TYPE UDT 2\r\nVERSION : 0.1\r\n\r\n\r\n  STRUCT \t\r\n   b : BOOL ;\t\r\n  END_STRUCT ;\t\r\nEND_TYPE\r\n\r\n' > "$file";;
        DB3) printf '%s\t%s\tREAD_ONLY\n' "$folder" "$name"; continue;;
        DB4) printf 'DATA_BLOCK DB 4\r\nBEGIN\r\n' > "$file";;
        DB5) continue;;
        DB7) printf 'DATA_BLOCK DB 7\r\nBEGIN\r\nEND_DATA_BLOCK\r\n\r\n' > "$file";;
        *) exit 2;;
    esac
    printf '%s\t%s\t%s\n' "$folder" "$name" "$(wc -c < "$file")"
done < "$5"
"#).unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        sync.with_sclbench(Ok(exe))
    }

    #[test]
    fn skip_blocks_owned_by_sources() {
        let (tmp, sync, project) = setup("texts-owned");
        let sync = renderer(&tmp, sync);
        let mut s7 = Fake::new(&[("DB1", DB), ("DB6", "owned")]);
        s7.use_snapshot = true;
        let source = "DATA_BLOCK DB 6\nVERSION : 0.1\nBEGIN\nEND_DATA_BLOCK\n";
        s7.add_source("owned", SourceKind::Awl, source);
        let r = run(&sync, &project, &mut s7);
        assert!(
            r.ok && r.summary.contains("1 from files, 0 from STEP 7"),
            "{r:?}"
        );
        assert_eq!(s7.generate_calls, 0);
        assert_eq!(
            normalize(&disk(&sync, "view/S7_Program/Sources/owned.awl")),
            source
        );
        assert!(!sync.root.join("view/S7_Program/Blocks/db6.awl").exists());
    }

    #[test]
    fn one_batch_no_com_and_no_change_on_switch() {
        let (tmp, sync, project) = setup("texts-only");
        let sync = renderer(&tmp, sync);
        let mut s7 = Fake::new(&[("DB1", DB), ("UDT2", "fallback")]);
        s7.use_snapshot = true;
        s7.symbols.insert("DB1".into(), "Tank".into());
        let r = run(&sync, &project, &mut s7);
        assert!(
            r.ok && r.summary.contains("2 from files, 0 from STEP 7"),
            "{r:?}"
        );
        assert_eq!(s7.generate_calls, 0);
        assert_eq!(
            normalize(&disk(&sync, "view/S7_Program/Blocks/db1_Tank.awl")),
            DB
        );
        assert!(disk(&sync, "view/S7_Program/Blocks/udt2.awl").starts_with("TYPE UDT 2"));
        assert!(run(&sync, &project, &mut s7).items.is_empty());
        assert_eq!(
            fs::read_to_string(tmp.0.join("sclbench.calls")).unwrap(),
            "call\n"
        );
        s7.bump_block("DB1");
        let r = export(
            &sync,
            &project,
            &mut s7,
            &mut Always(Resolution::Skip),
            None,
        )
        .unwrap();
        assert!(r.items.is_empty() && !r.summary.contains("texts:"), "{r:?}");
        assert_eq!(s7.generated_requests, [["DB1"]]);
    }

    #[test]
    fn only_refusals_missing_partial_and_code_go_to_generate() {
        let (tmp, sync, project) = setup("texts-mixed");
        let sync = renderer(&tmp, sync);
        let mut s7 = Fake::new(&[
            ("DB1", DB),
            ("DB3", "three"),
            ("DB4", "four"),
            ("DB5", "five"),
            ("DB7", "seven"),
            ("FC1", "fc"),
            ("FB2", "fb"),
            ("OB1", "ob"),
        ]);
        s7.use_snapshot = true;
        let r = run(&sync, &project, &mut s7);
        assert!(
            r.ok && r.summary.contains("1 from files, 7 from STEP 7"),
            "{r:?}"
        );
        assert_eq!(
            s7.generated_requests,
            [["DB3", "DB4", "DB5", "DB7", "FB2", "FC1", "OB1"]]
        );
        let reasons = &r
            .facts
            .iter()
            .find(|(key, _)| *key == "texts_fallback")
            .unwrap()
            .1;
        for why in [
            "READ_ONLY",
            "incomplete",
            "missing source status",
            "missing source body",
        ] {
            assert!(reasons.contains(why));
        }
        assert_eq!(
            normalize(&disk(&sync, "view/S7_Program/Blocks/db4.awl")),
            "four\n"
        );
    }

    #[test]
    fn a_changed_fb_or_udt_keeps_every_text_on_step7() {
        for (changed, from_files) in [("UDT2", 0), ("FB2", 0), ("FC1", 2)] {
            let (tmp, sync, project) = setup("texts-types");
            let sync = renderer(&tmp, sync);
            let mut s7 = Fake::new(&[("DB1", DB), ("UDT2", "udt"), ("FB2", "fb"), ("FC1", "fc")]);
            s7.use_snapshot = true;
            s7.change_on_reread = Some(changed.into());
            let r = run(&sync, &project, &mut s7);
            let counts = format!("{from_files} from files");
            assert!(r.ok && r.summary.contains(&counts), "{changed}: {r:?}");
        }
    }

    #[test]
    fn stamp_change_or_process_failure_never_accepts_the_candidate() {
        for changed in [true, false] {
            let (tmp, sync, project) = setup("texts-changing");
            let sync = renderer(&tmp, sync);
            let mut s7 = Fake::new(&[("DB1", "authoritative")]);
            s7.use_snapshot = true;
            if changed {
                s7.change_on_reread = Some("DB1".into())
            } else {
                fs::write(tmp.0.join("sclbench.fail"), "").unwrap()
            }
            let r = run(&sync, &project, &mut s7);
            assert!(
                r.ok && r.summary.contains("0 from files, 1 from STEP 7"),
                "{r:?}"
            );
            assert_eq!(s7.generated_requests, [["DB1"]]);
            assert_eq!(
                normalize(&disk(&sync, "view/S7_Program/Blocks/db1.awl")),
                "authoritative\n"
            );
            if changed {
                assert!(
                    r.facts
                        .iter()
                        .any(|(_, v)| v.contains("changed while reading"))
                )
            } else {
                assert_eq!(r.summary.matches("warning:").count(), 1)
            }
        }
    }
}
