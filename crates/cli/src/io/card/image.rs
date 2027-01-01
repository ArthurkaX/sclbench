//! Read-only MBR + FAT32 reader for S7-1500 memory card image files.
//!
//! Only the FAT and directory clusters are read while walking; file payloads
//! are read cluster by cluster when asked for, never copied whole.

use std::collections::HashSet;
use std::fmt;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const SECTOR_BYTES: u64 = 512;
const MAX_FAT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_DIRECTORY_BYTES: u64 = 64 * 1024 * 1024;
/// Same 256 MiB card import budget as the folder reader (largest real card
/// is about 24 MB of source plus inflated bytes, times ten rounded up).
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_DIRECTORY_DEPTH: usize = 64;
const FAT32_EOC: u32 = 0x0FFF_FFF8;
const FAT32_MASK: u32 = 0x0FFF_FFFF;
const MAX_FAT32_CLUSTERS: u64 = 0x0FFF_FFF5;

/// Why a card image or a file inside it could not be read.
#[derive(Debug)]
pub enum ImageError {
    Io(std::io::Error),
    Truncated {
        offset: u64,
        what: &'static str,
    },
    BadSignature {
        offset: u64,
        what: &'static str,
    },
    InvalidBpb {
        offset: u64,
        reason: &'static str,
    },
    InvalidLongName {
        offset: u64,
    },
    InvalidName {
        offset: u64,
    },
    ClusterLoop {
        path: String,
        cluster: u32,
    },
    ClusterOutOfRange {
        path: String,
        cluster: u32,
        max: u32,
    },
    DirectoryLoop {
        cluster: u32,
    },
    TruncatedFile {
        path: String,
        expected: u64,
        got: u64,
    },
    TooLarge {
        what: &'static str,
        bytes: u64,
    },
    TooDeep {
        path: String,
    },
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Truncated { offset, what } => {
                write!(f, "truncated {what} at image offset {offset:#x}")
            }
            Self::BadSignature { offset, what } => {
                write!(f, "missing {what} signature at image offset {offset:#x}")
            }
            Self::InvalidBpb { offset, reason } => {
                write!(f, "invalid FAT32 BPB at image offset {offset:#x}: {reason}")
            }
            Self::InvalidLongName { offset } => {
                write!(f, "invalid long file name at image offset {offset:#x}")
            }
            Self::InvalidName { offset } => {
                write!(f, "invalid file name at image offset {offset:#x}")
            }
            Self::ClusterLoop { path, cluster } => {
                write!(f, "{path}: cluster loop at cluster {cluster}")
            }
            Self::ClusterOutOfRange { path, cluster, max } => {
                write!(f, "{path}: cluster {cluster} out of range (max {max})")
            }
            Self::DirectoryLoop { cluster } => {
                write!(f, "directory loop at cluster {cluster}")
            }
            Self::TruncatedFile {
                path,
                expected,
                got,
            } => {
                write!(
                    f,
                    "truncated file {path}: expected {expected} bytes, got {got}"
                )
            }
            Self::TooLarge { what, bytes } => {
                write!(f, "{what} too large: {bytes} bytes")
            }
            Self::TooDeep { path } => write!(f, "directory nesting too deep: {path}"),
        }
    }
}

impl std::error::Error for ImageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

/// One file listed by the image's FAT directory tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageFile {
    pub path: String,
    pub cluster: u32,
    pub size: u32,
}

trait ImageReader: Read + Seek {}
impl<T: Read + Seek> ImageReader for T {}

/// A disk image or the same sectors kept in SQLite.
pub struct CardImage {
    inner: FatImage<Box<dyn ImageReader>>,
}

impl CardImage {
    pub fn open(path: &Path) -> Result<Self, ImageError> {
        let file = File::open(path).map_err(ImageError::Io)?;
        let image_len = file.metadata().map_err(ImageError::Io)?.len();
        Self::from_reader(file, image_len)
    }

    pub(super) fn from_reader(
        reader: impl Read + Seek + 'static,
        image_len: u64,
    ) -> Result<Self, ImageError> {
        let reader: Box<dyn ImageReader> = Box::new(reader);
        let inner = FatImage::new(reader, image_len)?;
        Ok(Self { inner })
    }

    pub fn files(&self) -> Vec<ImageFile> {
        self.inner.files()
    }

    pub fn read_file(&mut self, file: &ImageFile) -> Result<Vec<u8>, ImageError> {
        self.inner.read_file(file)
    }
}

struct FatImage<R> {
    source: R,
    image_len: u64,
    part_off: u64,
    bytes_per_sector: u64,
    cluster_size: u64,
    first_data_sector: u64,
    root_cluster: u32,
    max_cluster: u32,
    fat: Vec<u8>,
    files: Vec<ImageFile>,
}

impl<R: Read + Seek> FatImage<R> {
    fn new(mut source: R, image_len: u64) -> Result<Self, ImageError> {
        let mut mbr = [0u8; SECTOR_BYTES as usize];
        read_exact_at(&mut source, image_len, 0, &mut mbr, 0, "MBR")?;
        if mbr[510..512] != [0x55, 0xaa] {
            return Err(ImageError::BadSignature {
                offset: 0,
                what: "MBR (0x55AA)",
            });
        }
        let pe = &mbr[446..462];
        let lba_start = u32::from_le_bytes([pe[8], pe[9], pe[10], pe[11]]);
        let part_off =
            u64::from(lba_start)
                .checked_mul(SECTOR_BYTES)
                .ok_or(ImageError::InvalidBpb {
                    offset: 446,
                    reason: "partition offset overflows",
                })?;
        let mut bpb = [0u8; SECTOR_BYTES as usize];
        read_exact_at(&mut source, image_len, part_off, &mut bpb, 0, "VBR")?;
        if bpb[510..512] != [0x55, 0xaa] {
            return Err(ImageError::BadSignature {
                offset: part_off,
                what: "VBR (0x55AA)",
            });
        }

        let bytes_per_sector = u16_at(&bpb, 11) as u64;
        let sectors_per_cluster = bpb[13] as u64;
        let reserved_sectors = u16_at(&bpb, 14) as u64;
        let num_fats = bpb[16] as u64;
        let root_entries = u16_at(&bpb, 17);
        let total_sectors_16 = u16_at(&bpb, 19) as u64;
        let fat_size_16 = u16_at(&bpb, 22) as u64;
        let total_sectors_32 = u32_at(&bpb, 32) as u64;
        let fat_size_32 = u32_at(&bpb, 36) as u64;
        let root_cluster = u32_at(&bpb, 44);

        let bpb_err = |reason: &'static str| ImageError::InvalidBpb {
            offset: part_off,
            reason,
        };
        if !matches!(bytes_per_sector, 512 | 1024 | 2048 | 4096) {
            return Err(bpb_err("bytes per sector is not 512, 1024, 2048 or 4096"));
        }
        if sectors_per_cluster == 0
            || sectors_per_cluster > 128
            || !sectors_per_cluster.is_power_of_two()
        {
            return Err(bpb_err(
                "sectors per cluster is not a power of two in 1..=128",
            ));
        }
        if reserved_sectors == 0 {
            return Err(bpb_err("reserved sector count is zero"));
        }
        if num_fats == 0 {
            return Err(bpb_err("FAT count is zero"));
        }
        if root_entries != 0 || fat_size_16 != 0 {
            return Err(bpb_err(
                "BPB is not FAT32 (root entries or 16-bit FAT size set)",
            ));
        }
        if fat_size_32 == 0 {
            return Err(bpb_err("FAT32 size is zero"));
        }
        if root_cluster < 2 {
            return Err(bpb_err("root cluster is below 2"));
        }
        let total_sectors = if total_sectors_16 != 0 {
            total_sectors_16
        } else {
            total_sectors_32
        };
        if total_sectors == 0 {
            return Err(bpb_err("total sector count is zero"));
        }
        let first_data_sector = reserved_sectors
            .checked_add(
                num_fats
                    .checked_mul(fat_size_32)
                    .ok_or_else(|| bpb_err("FAT area overflows"))?,
            )
            .ok_or_else(|| bpb_err("FAT area overflows"))?;
        if first_data_sector >= total_sectors {
            return Err(bpb_err("data area starts outside the volume"));
        }
        let data_sectors = total_sectors - first_data_sector;
        let cluster_count = data_sectors / sectors_per_cluster;
        if cluster_count == 0 {
            return Err(bpb_err("no clusters"));
        }
        if cluster_count > MAX_FAT32_CLUSTERS {
            return Err(bpb_err("too many clusters for FAT32"));
        }
        let fat_bytes = fat_size_32
            .checked_mul(bytes_per_sector)
            .ok_or_else(|| bpb_err("FAT table size overflows"))?;
        if fat_bytes > MAX_FAT_BYTES {
            return Err(ImageError::TooLarge {
                what: "FAT table",
                bytes: fat_bytes,
            });
        }
        let fat_entries = fat_bytes / 4;
        if fat_entries < 3 {
            return Err(bpb_err("FAT table has no cluster entries"));
        }
        let max_by_count = cluster_count + 1;
        let max_by_fat = fat_entries - 1;
        let max_cluster = max_by_count.min(max_by_fat);
        if max_cluster < 2 || max_cluster > u64::from(FAT32_MASK - 1) {
            return Err(bpb_err("cluster count does not leave a usable cluster 2"));
        }
        let fat_offset = part_off
            .checked_add(
                reserved_sectors
                    .checked_mul(bytes_per_sector)
                    .ok_or_else(|| bpb_err("reserved area overflows"))?,
            )
            .ok_or_else(|| bpb_err("FAT offset overflows"))?;
        let fat_len = usize::try_from(fat_bytes).map_err(|_| bpb_err("FAT size is too large"))?;
        let mut fat = vec![0u8; fat_len];
        read_exact_at(&mut source, image_len, fat_offset, &mut fat, 0, "FAT table")?;
        let cluster_size = sectors_per_cluster
            .checked_mul(bytes_per_sector)
            .ok_or_else(|| bpb_err("cluster size overflows"))?;
        let mut image = Self {
            source,
            image_len,
            part_off,
            bytes_per_sector,
            cluster_size,
            first_data_sector,
            root_cluster,
            max_cluster: max_cluster as u32,
            fat,
            files: Vec::new(),
        };
        image.files = image.walk()?;
        Ok(image)
    }

    fn files(&self) -> Vec<ImageFile> {
        self.files.clone()
    }

    fn walk(&mut self) -> Result<Vec<ImageFile>, ImageError> {
        let mut files = Vec::new();
        let mut visited = HashSet::new();
        self.walk_dir(self.root_cluster, "", 0, &mut visited, &mut files)?;
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(files)
    }

    fn walk_dir(
        &mut self,
        cluster: u32,
        prefix: &str,
        depth: usize,
        visited: &mut HashSet<u32>,
        files: &mut Vec<ImageFile>,
    ) -> Result<(), ImageError> {
        if depth > MAX_DIRECTORY_DEPTH {
            return Err(ImageError::TooDeep {
                path: if prefix.is_empty() {
                    "/".into()
                } else {
                    prefix.to_owned()
                },
            });
        }
        if !visited.insert(cluster) {
            return Err(ImageError::DirectoryLoop { cluster });
        }
        let label = if prefix.is_empty() {
            "/".to_owned()
        } else {
            prefix.to_owned()
        };
        let raw = self.read_directory(cluster, &label)?;
        let entries = parse_directory(&raw)?;
        for entry in entries {
            let path = if prefix.is_empty() {
                entry.name.clone()
            } else {
                format!("{prefix}/{}", entry.name)
            };
            if entry.is_dir {
                self.walk_dir(entry.cluster, &path, depth + 1, visited, files)?;
            } else {
                files.push(ImageFile {
                    path,
                    cluster: entry.cluster,
                    size: entry.size,
                });
            }
        }
        Ok(())
    }

    fn read_directory(&mut self, start: u32, path: &str) -> Result<Vec<u8>, ImageError> {
        let clusters = self.chain(start, path, None, MAX_DIRECTORY_BYTES)?;
        let mut out = Vec::new();
        for cluster in clusters {
            let offset = self.cluster_offset(cluster, path)?;
            let mut buf = vec![0u8; self.cluster_size as usize];
            self.read_at(offset, &mut buf, "directory cluster")?;
            out.extend_from_slice(&buf);
        }
        Ok(out)
    }

    fn read_file(&mut self, file: &ImageFile) -> Result<Vec<u8>, ImageError> {
        let expected = u64::from(file.size);
        if expected == 0 {
            return Ok(Vec::new());
        }
        if expected > MAX_FILE_BYTES {
            return Err(ImageError::TooLarge {
                what: "file",
                bytes: expected,
            });
        }
        let clusters = self.chain(file.cluster, &file.path, Some(expected), expected)?;
        let mut out = Vec::new();
        for cluster in clusters {
            let remaining = expected - out.len() as u64;
            if remaining == 0 {
                break;
            }
            let want = remaining.min(self.cluster_size);
            let offset = self.cluster_offset(cluster, &file.path)?;
            let available = self.image_len.saturating_sub(offset).min(want);
            if available < want {
                return Err(ImageError::TruncatedFile {
                    path: file.path.clone(),
                    expected,
                    got: out.len() as u64 + available,
                });
            }
            let mut buf = vec![0u8; want as usize];
            if let Err(error) = self.read_at(offset, &mut buf, "file data") {
                return match error {
                    ImageError::Truncated { .. } => Err(ImageError::TruncatedFile {
                        path: file.path.clone(),
                        expected,
                        got: out.len() as u64,
                    }),
                    other => Err(other),
                };
            }
            out.extend_from_slice(&buf);
        }
        if (out.len() as u64) < expected {
            return Err(ImageError::TruncatedFile {
                path: file.path.clone(),
                expected,
                got: out.len() as u64,
            });
        }
        Ok(out)
    }

    fn chain(
        &self,
        start: u32,
        path: &str,
        needed_bytes: Option<u64>,
        max_bytes: u64,
    ) -> Result<Vec<u32>, ImageError> {
        if start < 2 || start > self.max_cluster {
            return Err(ImageError::ClusterOutOfRange {
                path: path.to_owned(),
                cluster: start,
                max: self.max_cluster,
            });
        }
        let mut seen = HashSet::new();
        let mut clusters = Vec::new();
        let mut cluster = start;
        loop {
            if !seen.insert(cluster) {
                return Err(ImageError::ClusterLoop {
                    path: path.to_owned(),
                    cluster,
                });
            }
            if cluster < 2 || cluster > self.max_cluster {
                return Err(ImageError::ClusterOutOfRange {
                    path: path.to_owned(),
                    cluster,
                    max: self.max_cluster,
                });
            }
            clusters.push(cluster);
            let collected = (clusters.len() as u64).saturating_mul(self.cluster_size);
            let max_clusters = max_bytes.div_ceil(self.cluster_size).max(1);
            if clusters.len() as u64 > max_clusters {
                return Err(ImageError::TooLarge {
                    what: if needed_bytes.is_some() {
                        "file"
                    } else {
                        "directory"
                    },
                    bytes: collected,
                });
            }
            if let Some(need) = needed_bytes
                && collected >= need
            {
                break;
            }
            let next = self.fat_entry(cluster, path)?;
            if next >= FAT32_EOC {
                break;
            }
            if next < 2 || next > self.max_cluster {
                return Err(ImageError::ClusterOutOfRange {
                    path: path.to_owned(),
                    cluster: next,
                    max: self.max_cluster,
                });
            }
            cluster = next;
        }
        Ok(clusters)
    }

    fn fat_entry(&self, cluster: u32, path: &str) -> Result<u32, ImageError> {
        let offset = usize::try_from(cluster)
            .ok()
            .and_then(|cluster| cluster.checked_mul(4))
            .ok_or_else(|| ImageError::ClusterOutOfRange {
                path: path.to_owned(),
                cluster,
                max: self.max_cluster,
            })?;
        if offset + 4 > self.fat.len() {
            return Err(ImageError::ClusterOutOfRange {
                path: path.to_owned(),
                cluster,
                max: self.max_cluster,
            });
        }
        Ok(u32::from_le_bytes([
            self.fat[offset],
            self.fat[offset + 1],
            self.fat[offset + 2],
            self.fat[offset + 3],
        ]) & FAT32_MASK)
    }

    fn cluster_offset(&self, cluster: u32, path: &str) -> Result<u64, ImageError> {
        if cluster < 2 || cluster > self.max_cluster {
            return Err(ImageError::ClusterOutOfRange {
                path: path.to_owned(),
                cluster,
                max: self.max_cluster,
            });
        }
        let data_start = self
            .part_off
            .checked_add(
                self.first_data_sector
                    .checked_mul(self.bytes_per_sector)
                    .ok_or(ImageError::InvalidBpb {
                        offset: self.part_off,
                        reason: "data area offset overflows",
                    })?,
            )
            .ok_or(ImageError::InvalidBpb {
                offset: self.part_off,
                reason: "data area offset overflows",
            })?;
        let byte_offset = u64::from(cluster - 2)
            .checked_mul(self.cluster_size)
            .ok_or(ImageError::InvalidBpb {
                offset: self.part_off,
                reason: "cluster offset overflows",
            })?;
        data_start
            .checked_add(byte_offset)
            .ok_or(ImageError::Truncated {
                offset: data_start,
                what: "cluster offset",
            })
    }

    fn read_at(
        &mut self,
        offset: u64,
        buf: &mut [u8],
        what: &'static str,
    ) -> Result<(), ImageError> {
        read_exact_at(&mut self.source, self.image_len, offset, buf, 0, what)
    }
}

fn read_exact_at<R: Read + Seek>(
    source: &mut R,
    image_len: u64,
    offset: u64,
    buf: &mut [u8],
    base: u64,
    what: &'static str,
) -> Result<(), ImageError> {
    let error_offset = base.saturating_add(offset);
    let end = offset
        .checked_add(buf.len() as u64)
        .ok_or(ImageError::Truncated {
            offset: error_offset,
            what,
        })?;
    if end > image_len {
        return Err(ImageError::Truncated {
            offset: error_offset,
            what,
        });
    }
    source
        .seek(SeekFrom::Start(offset))
        .map_err(ImageError::Io)?;
    source.read_exact(buf).map_err(|error| {
        if error.kind() == std::io::ErrorKind::UnexpectedEof {
            ImageError::Truncated {
                offset: error_offset,
                what,
            }
        } else {
            ImageError::Io(error)
        }
    })
}

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

struct DirEntry {
    name: String,
    is_dir: bool,
    cluster: u32,
    size: u32,
}

fn parse_directory(raw: &[u8]) -> Result<Vec<DirEntry>, ImageError> {
    let mut entries = Vec::new();
    let mut lfn_parts: Vec<Option<Vec<u16>>> = Vec::new();
    let mut lfn_expected: Option<u8> = None;

    for (index, entry) in raw.as_chunks::<32>().0.iter().enumerate() {
        let entry_offset = (index * 32) as u64;
        let first = entry[0];
        if first == 0x00 {
            break;
        }
        if first == 0xE5 {
            lfn_parts.clear();
            lfn_expected = None;
            continue;
        }
        let attr = entry[11];
        if attr == 0x0F {
            let seq = first & 0x1F;
            let last = first & 0x40 != 0;
            if seq == 0 {
                return Err(ImageError::InvalidLongName {
                    offset: entry_offset,
                });
            }
            if last {
                lfn_parts.clear();
                lfn_parts.resize(seq as usize, None);
                lfn_expected = Some(seq);
            }
            if lfn_expected != Some(seq) || lfn_parts.len() < seq as usize {
                return Err(ImageError::InvalidLongName {
                    offset: entry_offset,
                });
            }
            let units = lfn_units(entry);
            lfn_parts[seq as usize - 1] = Some(units);
            lfn_expected = if seq > 1 { Some(seq - 1) } else { Some(0) };
            continue;
        }
        if attr & 0x08 != 0 {
            lfn_parts.clear();
            lfn_expected = None;
            continue;
        }
        let name = if !lfn_parts.is_empty() {
            if lfn_expected != Some(0) {
                return Err(ImageError::InvalidLongName {
                    offset: entry_offset,
                });
            }
            let mut units = Vec::new();
            for part in lfn_parts.iter().flatten() {
                units.extend_from_slice(part);
            }
            lfn_parts.clear();
            lfn_expected = None;
            let mut end_at = units.len();
            for (i, unit) in units.iter().enumerate() {
                if *unit == 0 {
                    end_at = i;
                    break;
                }
            }
            String::from_utf16(&units[..end_at]).map_err(|_| ImageError::InvalidLongName {
                offset: entry_offset,
            })?
        } else {
            short_name(entry)
        };
        if name == "." || name == ".." {
            continue;
        }
        if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains('\0') {
            return Err(ImageError::InvalidName {
                offset: entry_offset,
            });
        }
        let is_dir = attr & 0x10 != 0;
        let hi = u16::from_le_bytes([entry[20], entry[21]]) as u32;
        let lo = u16::from_le_bytes([entry[26], entry[27]]) as u32;
        let cluster = (hi << 16) | lo;
        let size = u32::from_le_bytes([entry[28], entry[29], entry[30], entry[31]]);
        entries.push(DirEntry {
            name,
            is_dir,
            cluster,
            size,
        });
    }
    Ok(entries)
}

fn lfn_units(entry: &[u8]) -> Vec<u16> {
    let mut bytes = Vec::with_capacity(26);
    bytes.extend_from_slice(&entry[1..11]);
    bytes.extend_from_slice(&entry[14..26]);
    bytes.extend_from_slice(&entry[28..32]);
    let mut units = Vec::with_capacity(13);
    for pair in bytes.as_chunks::<2>().0 {
        units.push(u16::from_le_bytes([pair[0], pair[1]]));
    }
    units
}

fn short_name(entry: &[u8]) -> String {
    let base_bytes = &entry[0..8];
    let ext_bytes = &entry[8..11];
    let base = String::from_utf8_lossy(base_bytes)
        .trim_end_matches(' ')
        .to_owned();
    let ext = String::from_utf8_lossy(ext_bytes)
        .trim_end_matches(' ')
        .to_owned();
    let nt_flags = entry[12];
    let base = if nt_flags & 0x08 != 0 {
        base.to_ascii_lowercase()
    } else {
        base
    };
    let ext = if nt_flags & 0x10 != 0 {
        ext.to_ascii_lowercase()
    } else {
        ext
    };
    if ext.is_empty() {
        base
    } else {
        format!("{base}.{ext}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn long_chain_image() -> FatImage<Cursor<Vec<u8>>> {
        let cluster_bytes = 512u64;
        let clusters_needed = (MAX_DIRECTORY_BYTES / cluster_bytes) as u32 + 4;
        let max_cluster = clusters_needed + 1;
        let mut fat = vec![0u8; (max_cluster as usize + 1) * 4];
        for cluster in 2..=clusters_needed {
            let next = if cluster == clusters_needed {
                FAT32_EOC
            } else {
                cluster + 1
            };
            let offset = cluster as usize * 4;
            fat[offset..offset + 4].copy_from_slice(&next.to_le_bytes());
        }
        FatImage {
            source: Cursor::new(Vec::new()),
            image_len: 0,
            part_off: 0,
            bytes_per_sector: cluster_bytes,
            cluster_size: cluster_bytes,
            first_data_sector: 0,
            root_cluster: 2,
            max_cluster,
            fat,
            files: Vec::new(),
        }
    }

    #[test]
    fn directory_chain_is_bounded_before_it_is_collected() {
        let mut image = long_chain_image();
        let error = image.read_directory(2, "/").unwrap_err();
        assert!(
            matches!(
                error,
                ImageError::TooLarge {
                    what: "directory",
                    ..
                }
            ),
            "{error:?}"
        );
    }

    #[test]
    fn a_file_size_over_the_import_budget_is_refused_before_its_chain() {
        let mut image = long_chain_image();
        let error = image
            .read_file(&ImageFile {
                path: "huge.bin".into(),
                cluster: 2,
                size: u32::MAX,
            })
            .unwrap_err();
        assert!(
            matches!(error, ImageError::TooLarge { what: "file", .. }),
            "{error:?}"
        );
    }
}
