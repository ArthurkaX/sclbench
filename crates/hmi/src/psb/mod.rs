//! Extracts PDATA.FWX from an OP277 ProSave flash image.
use crate::lzss::{self, LzssError};
use std::collections::{BTreeMap, btree_map::Entry};
use std::fmt;

const SECTOR_SIZE: usize = 0x20000;
const SECTOR_HEADER: usize = 27;
const CLUSTER_SIZE: usize = 0x4000;
const MAX_IMAGE: usize = 128 * 1024 * 1024;
const MAX_CLUSTERS: usize = 4096;
const ENTRY_NAME: &[u8] = b"PDATA   FWX";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PsbError {
    ImageTooLarge,
    NoSectorHeaders,
    InvalidSectorLayout {
        offset: usize,
    },
    TruncatedSector {
        offset: usize,
    },
    TruncatedBlock {
        offset: usize,
    },
    BlockDecode {
        offset: usize,
        source: LzssError,
    },
    TooManyLiveClusters,
    ConflictingCluster {
        number: u16,
    },
    DirectoryMissing,
    DirectoryAmbiguous,
    InvalidDirectoryEntry,
    MissingClusters {
        needed: usize,
        found: usize,
    },
    InvalidPdata {
        reason: &'static str,
    },
    SkippedPdataRecords {
        count: usize,
        screen_error: Option<String>,
    },
}

impl fmt::Display for PsbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ImageTooLarge => write!(f, "ProSave image exceeds {MAX_IMAGE} bytes"),
            Self::NoSectorHeaders => {
                write!(f, "ProSave image contains no recognized flash sectors")
            }
            Self::InvalidSectorLayout { offset } => write!(
                f,
                "invalid flash sector spacing at image offset 0x{offset:x}"
            ),
            Self::TruncatedSector { offset } => {
                write!(f, "truncated flash sector at image offset 0x{offset:x}")
            }
            Self::TruncatedBlock { offset } => {
                write!(f, "truncated packed block at stream offset 0x{offset:x}")
            }
            Self::BlockDecode { offset, source } => write!(
                f,
                "cannot unpack block at stream offset 0x{offset:x}: {source}"
            ),
            Self::TooManyLiveClusters => {
                write!(f, "ProSave image exceeds {MAX_CLUSTERS} live clusters")
            }
            Self::ConflictingCluster { number } => write!(
                f,
                "live cluster {number} has conflicting copies at the same transaction"
            ),
            Self::DirectoryMissing => write!(f, "PDATA.FWX directory entry is missing"),
            Self::DirectoryAmbiguous => write!(f, "PDATA.FWX has conflicting directory entries"),
            Self::InvalidDirectoryEntry => write!(
                f,
                "PDATA.FWX directory entry has an invalid start cluster or size"
            ),
            Self::MissingClusters { needed, found } => write!(
                f,
                "PDATA.FWX needs {needed} clusters, found {found} in the assumed chain"
            ),
            Self::InvalidPdata { reason } => {
                write!(f, "reconstructed PDATA.FWX failed validation: {reason}")
            }
            Self::SkippedPdataRecords {
                count,
                screen_error,
            } => {
                write!(f, "reconstructed PDATA.FWX has {count} skipped records")?;
                if let Some(error) = screen_error {
                    write!(f, " ({error})")?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for PsbError {}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub sector_headers: usize,
    pub packed_blocks: usize,
    pub live_clusters: usize,
    /// Top-level replaced records and superseded live copies.
    pub replaced_clusters: usize,
    /// Number of absent cluster numbers skipped within the inferred chain.
    pub gaps: usize,
}

pub struct Extraction {
    pub bytes: Vec<u8>,
    pub stats: Stats,
}

struct Cluster {
    transaction: u32,
    conflict: bool,
    bytes: Vec<u8>,
}

/// Extracts only PDATA.FWX. The chain is inferred from ascending live cluster
/// numbers and the assembled file must pass the FWX parser without skips.
pub fn extract(data: &[u8]) -> Result<Extraction, PsbError> {
    if data.len() > MAX_IMAGE {
        return Err(PsbError::ImageTooLarge);
    }
    let (stream, sector_headers) = strip_sectors(data)?;
    let mut stats = Stats {
        sector_headers,
        ..Stats::default()
    };
    let clusters = read_clusters(&stream, &mut stats)?;
    let (start, size) = directory_entry(&clusters)?;
    let bytes = assemble(&clusters, start, size, &mut stats)?;
    let pdata = crate::Pdata::parse_strict(&bytes).map_err(|error| {
        let reason = match error {
            crate::Error::InvalidMagic { .. } => "wrong file signature",
            crate::Error::Truncated { what, .. } => what,
            crate::Error::BadSectionTable { reason } | crate::Error::BadStringStore { reason } => {
                reason
            }
        };
        PsbError::InvalidPdata { reason }
    })?;
    if !pdata.skipped.is_empty() {
        return Err(PsbError::SkippedPdataRecords {
            count: pdata.skipped.len(),
            screen_error: pdata
                .skipped
                .iter()
                .find(|record| {
                    record.section == "SCREEN" && record.reason.starts_with("compressed screen")
                })
                .map(|record| record.reason.clone()),
        });
    }
    Ok(Extraction { bytes, stats })
}

fn strip_sectors(data: &[u8]) -> Result<(Vec<u8>, usize), PsbError> {
    let mut previous = None;
    let mut cursor = 0;
    let mut count = 0;
    let mut stream = Vec::new();
    for (offset, header) in data.windows(SECTOR_HEADER).enumerate() {
        if !matches!(header[..8], [_, 0xff, 0xff, 0xff, 0 | 1, _, 0, 0])
            || !valid_timestamp(&header[8..])
        {
            continue;
        }
        if previous.is_some_and(|p| offset - p != SECTOR_SIZE) {
            return Err(PsbError::InvalidSectorLayout { offset });
        }
        if data.len() - offset < SECTOR_SIZE {
            return Err(PsbError::TruncatedSector { offset });
        }
        stream.extend_from_slice(&data[cursor..offset]);
        cursor = offset + SECTOR_HEADER;
        previous = Some(offset);
        count += 1;
    }
    if count == 0 {
        return Err(PsbError::NoSectorHeaders);
    }
    stream.extend_from_slice(&data[cursor..]);
    Ok((stream, count))
}

fn valid_timestamp(bytes: &[u8]) -> bool {
    let [
        month @ ..,
        b' ',
        day1,
        day2,
        b' ',
        y1,
        y2,
        y3,
        y4,
        h1,
        h2,
        b':',
        m1,
        m2,
        b':',
        s1,
        s2,
    ] = bytes
    else {
        return false;
    };
    matches!(month, [b'A'..=b'Z', b'a'..=b'z', b'a'..=b'z'])
        && (day1 == &b' ' || day1.is_ascii_digit())
        && [day2, y1, y2, y3, y4, h1, h2, m1, m2, s1, s2]
            .into_iter()
            .all(u8::is_ascii_digit)
}

fn read_clusters(stream: &[u8], stats: &mut Stats) -> Result<BTreeMap<u16, Cluster>, PsbError> {
    let mut clusters = BTreeMap::new();
    let mut prior_end = 0;
    for (offset, header) in stream.windows(29).enumerate() {
        let packed = usize::from(word(header, 25));
        let unpacked = word(header, 27);
        // Redundant lengths in the inner 16-byte header identify packed
        // streams even when there is no enclosing live cluster record.
        if dword(header, 13) as usize != packed + 16
            || dword(header, 17) != u32::from(unpacked)
            || !(1..=CLUSTER_SIZE).contains(&usize::from(unpacked))
            || !(1..=usize::from(unpacked) + 16).contains(&packed)
            || header[24] != 0
        {
            continue;
        }
        let start = offset + header.len();
        let end = start + packed;
        let raw = stream
            .get(start..end)
            .ok_or(PsbError::TruncatedBlock { offset })?;
        let bytes = lzss::decompress_exact(raw, u32::from(unpacked), dword(header, 21))
            .map_err(|source| PsbError::BlockDecode { offset, source })?;
        stats.packed_blocks += 1;
        if offset < prior_end {
            continue;
        }
        prior_end = end;
        match header[0] {
            0x40 => stats.replaced_clusters += 1,
            0x48 => {
                let transaction = dword(header, 1);
                insert_cluster(
                    &mut clusters,
                    word(header, 5),
                    Cluster {
                        transaction,
                        bytes,
                        conflict: false,
                    },
                    stats,
                )?;
            }
            _ => {}
        }
    }
    if let Some((&number, _)) = clusters.iter().find(|(_, cluster)| cluster.conflict) {
        return Err(PsbError::ConflictingCluster { number });
    }
    stats.live_clusters = clusters.len();
    Ok(clusters)
}

fn insert_cluster(
    clusters: &mut BTreeMap<u16, Cluster>,
    number: u16,
    cluster: Cluster,
    stats: &mut Stats,
) -> Result<(), PsbError> {
    let full = clusters.len() == MAX_CLUSTERS;
    match clusters.entry(number) {
        Entry::Vacant(entry) => {
            if full {
                return Err(PsbError::TooManyLiveClusters);
            }
            entry.insert(cluster);
        }
        Entry::Occupied(mut entry) => {
            let old = entry.get();
            match cluster.transaction.cmp(&old.transaction) {
                std::cmp::Ordering::Greater => {
                    entry.insert(cluster);
                }
                std::cmp::Ordering::Equal if cluster.bytes != old.bytes => {
                    entry.get_mut().conflict = true;
                }
                _ => {}
            }
            stats.replaced_clusters += 1;
        }
    }
    Ok(())
}

fn directory_entry(clusters: &BTreeMap<u16, Cluster>) -> Result<(u16, usize), PsbError> {
    let mut found = None;
    for cluster in clusters.values() {
        for entry in cluster.bytes.as_chunks::<32>().0 {
            if &entry[..11] != ENTRY_NAME {
                continue;
            }
            if found.is_some_and(|other| other != entry) {
                return Err(PsbError::DirectoryAmbiguous);
            }
            found = Some(entry);
        }
    }
    let entry = found.ok_or(PsbError::DirectoryMissing)?;
    let start = word(entry, 26);
    let size = dword(entry, 28) as usize;
    let start = start
        .checked_add(1)
        .filter(|&number| number >= 3)
        .ok_or(PsbError::InvalidDirectoryEntry)?;
    if !(1..=MAX_CLUSTERS * CLUSTER_SIZE).contains(&size) {
        return Err(PsbError::InvalidDirectoryEntry);
    }
    Ok((start, size))
}

fn assemble(
    clusters: &BTreeMap<u16, Cluster>,
    start: u16,
    size: usize,
    stats: &mut Stats,
) -> Result<Vec<u8>, PsbError> {
    let needed = size.div_ceil(CLUSTER_SIZE);
    let chain = clusters.range(start..).take(needed);
    let found = if clusters.contains_key(&start) {
        chain.clone().count()
    } else {
        0
    };
    if found != needed {
        return Err(PsbError::MissingClusters { needed, found });
    }
    let mut previous = usize::from(start) - 1;
    let mut bytes = Vec::with_capacity(size);
    for (&number, cluster) in chain {
        let number = usize::from(number);
        stats.gaps += number - previous - 1;
        previous = number;
        let count = (size - bytes.len()).min(CLUSTER_SIZE);
        let end = bytes.len() + count;
        bytes.extend_from_slice(&cluster.bytes[..count.min(cluster.bytes.len())]);
        bytes.resize(end, 0);
    }
    Ok(bytes)
}

fn word(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn dword(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

#[cfg(test)]
mod tests;
