use super::*;
use crate::testfile::{Builder, screen};

#[allow(dead_code)]
#[path = "test_image.rs"]
mod test_image;
use test_image::{block, entry, image};

fn panel(screen_record: Vec<u8>) -> Vec<u8> {
    Builder::new()
        .section("SCREEN", 1, vec![screen_record])
        .build()
}

fn project_two_clusters() -> Vec<u8> {
    let small = panel(screen("Test", 320, 240, &[], true));
    let mut fwx = vec![0; CLUSTER_SIZE];
    fwx[..0x5c].copy_from_slice(&small[..0x5c]);
    fwx[0x1c..0x20].copy_from_slice(&((CLUSTER_SIZE + small.len() - 4) as u32).to_le_bytes());
    fwx.extend_from_slice(&small);
    let slot = fwx.len() - 4;
    let offset = dword(&fwx, slot) + CLUSTER_SIZE as u32;
    fwx[slot..].copy_from_slice(&offset.to_le_bytes());
    fwx
}

#[test]
fn timestamps_accept_both_day_widths() {
    assert!(valid_timestamp(b"Jan  8 200012:34:56"));
    assert!(valid_timestamp(b"Jan 18 200012:34:56"));
    assert!(!valid_timestamp(b"Jan 18 2000 12:34:56"));
}

#[test]
fn sector_split_live_transactions_gap_and_short_clusters() {
    let fwx = project_two_clusters();
    let backup = image(
        &[
            block(0x48, 2, 1, &entry(10, fwx.len())),
            block(0x48, 10, 5, &fwx[..0x5c]),
            block(0x48, 10, 2, b"older"),
            block(0x40, 10, 6, b"replaced"),
            block(0x48, 12, 1, &fwx[CLUSTER_SIZE..]),
        ],
        true,
    );
    let result = extract(&backup).unwrap();
    assert_eq!(result.bytes, fwx);
    assert_eq!(
        result.stats,
        Stats {
            sector_headers: 2,
            packed_blocks: 5,
            live_clusters: 3,
            replaced_clusters: 2,
            gaps: 1,
        }
    );
}

#[test]
fn refuses_wrong_block_sum_and_truncated_sector() {
    let mut packed = block(0x48, 2, 1, &entry(10, 100));
    packed[21] ^= 1;
    let backup = image(&[packed], false);
    assert!(matches!(
        extract(&backup),
        Err(PsbError::BlockDecode {
            source: LzssError::ChecksumMismatch { .. },
            ..
        })
    ));
    assert!(matches!(
        extract(&backup[..backup.len() - 1]),
        Err(PsbError::TruncatedSector { .. })
    ));
}

#[test]
fn refuses_missing_and_conflicting_entries() {
    let first = entry(10, 100);
    let mut two = first.clone();
    two.extend(entry(12, 100));
    for (bytes, expected) in [
        (vec![0; 32], PsbError::DirectoryMissing),
        (two, PsbError::DirectoryAmbiguous),
        (
            first,
            PsbError::MissingClusters {
                needed: 1,
                found: 0,
            },
        ),
    ] {
        let backup = image(&[block(0x48, 2, 1, &bytes)], false);
        assert_eq!(extract(&backup).err(), Some(expected));
    }
}

#[test]
fn refuses_fragment_with_wrong_section_offsets() {
    let fwx = project_two_clusters();
    let backup = image(
        &[
            block(0x48, 2, 1, &entry(10, fwx.len())),
            block(0x48, 10, 1, &fwx[..0x5c]),
            block(0x48, 11, 1, &vec![0xff; fwx.len() - CLUSTER_SIZE]),
            block(0x48, 12, 1, &fwx[CLUSTER_SIZE..]),
        ],
        false,
    );
    assert!(matches!(
        extract(&backup),
        Err(PsbError::SkippedPdataRecords { .. })
    ));
}

#[test]
fn refuses_wrong_compressed_screen_sum() {
    let mut record = screen("", 320, 240, &[], true);
    record[16] ^= 1;
    let fwx = panel(record);
    let backup = image(
        &[
            block(0x48, 2, 1, &entry(10, fwx.len())),
            block(0x48, 10, 1, &fwx),
        ],
        false,
    );
    assert!(matches!(
        extract(&backup),
        Err(PsbError::SkippedPdataRecords { count: 1, screen_error: Some(reason) })
            if reason.starts_with("compressed screen: checksum")
    ));
}

#[test]
fn refuses_truncated_packed_block_after_last_sector() {
    let packed = block(0x48, 2, 1, &entry(10, 100));
    let mut backup = image(&[], false);
    backup.extend_from_slice(&packed[..packed.len() - 1]);
    assert!(matches!(
        extract(&backup),
        Err(PsbError::TruncatedBlock { .. })
    ));
}

#[test]
fn refuses_equal_transactions_with_different_cluster_data() {
    let backup = image(
        &[
            block(0x48, 2, 1, &entry(10, 100)),
            block(0x48, 10, 4, b"first"),
            block(0x48, 10, 4, b"second"),
        ],
        false,
    );
    assert_eq!(
        extract(&backup).err(),
        Some(PsbError::ConflictingCluster { number: 10 })
    );
}
