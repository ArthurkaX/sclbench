//! Decompression of OMSSTORE document blobs and the preset dictionary table.

use flate2::{Decompress, FlushDecompress, Status};
use std::collections::BTreeMap;
use std::fmt;

/// The wrapper written by OMSSTORE before every compressed XML document.
pub const BLOB_PREFIX: [u8; 4] = [0x98, 0x00, 0x00, 0x02];

/// Default upper bound for one decompressed document.
pub const DEFAULT_OUTPUT_LIMIT: usize = 64 * 1024 * 1024;

/// Why a compressed document could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZlibError {
    /// Not an OMSSTORE compressed document wrapper.
    BadPrefix,
    /// The dictionary id is not in the supplied table.
    UnknownDictionary { id: u32 },
    /// A dictionary's bytes do not have the Adler-32 id it is stored under.
    DictionaryChecksum { id: u32, actual: u32 },
    /// The input ends before a complete zlib stream.
    Truncated,
    /// The zlib stream or its framing is damaged.
    Damaged { reason: String },
    /// The output does not match the Adler-32 trailer.
    Checksum { expected: u32, actual: u32 },
    /// The decompressed document exceeds the configured limit.
    TooLarge { limit: usize },
}

impl fmt::Display for ZlibError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadPrefix => f.write_str("not an OMSSTORE compressed document"),
            Self::UnknownDictionary { id } => write!(f, "no dictionary for Adler-32 id {id:#010x}"),
            Self::DictionaryChecksum { id, actual } => {
                write!(f, "dictionary {id:#010x} has Adler-32 {actual:#010x}")
            }
            Self::Truncated => f.write_str("truncated zlib stream"),
            Self::Damaged { reason } => write!(f, "damaged zlib stream: {reason}"),
            Self::Checksum { expected, actual } => write!(
                f,
                "zlib checksum mismatch: stream {expected:#010x}, output {actual:#010x}"
            ),
            Self::TooLarge { limit } => write!(f, "decompressed document exceeds {limit} bytes"),
        }
    }
}

impl std::error::Error for ZlibError {}

/// Adler-32 as used by zlib preset dictionaries and stream trailers.
pub fn adler32(bytes: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in bytes {
        a = (a + u32::from(byte)) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

/// Preset dictionaries keyed by the Adler-32 id stored in every compressed blob.
#[derive(Debug, Clone)]
pub struct Dictionaries {
    map: BTreeMap<u32, Vec<u8>>,
    limit: usize,
}

impl Dictionaries {
    pub fn new() -> Self {
        Self {
            map: BTreeMap::new(),
            limit: DEFAULT_OUTPUT_LIMIT,
        }
    }

    pub fn with_limit(limit: usize) -> Self {
        Self {
            map: BTreeMap::new(),
            limit,
        }
    }

    /// Add a dictionary after checking that its Adler-32 matches `id`.
    pub fn insert(&mut self, id: u32, bytes: Vec<u8>) -> Result<(), ZlibError> {
        let actual = adler32(&bytes);
        if actual != id {
            return Err(ZlibError::DictionaryChecksum { id, actual });
        }
        self.map.insert(id, bytes);
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn get(&self, id: u32) -> Option<&[u8]> {
        self.map.get(&id).map(Vec::as_slice)
    }

    pub fn limit(&self) -> usize {
        self.limit
    }
}

impl Default for Dictionaries {
    fn default() -> Self {
        Self::new()
    }
}

/// True when a blob carries the compressed-document wrapper.
pub fn is_compressed(bytes: &[u8]) -> bool {
    bytes.len() >= 10 && bytes[..4] == BLOB_PREFIX && bytes[4] == 0x78 && bytes[5] == 0x7d
}

/// Decompress one wrapped OMSSTORE document using its preset dictionary.
pub fn decompress(wrapped: &[u8], dicts: &Dictionaries) -> Result<Vec<u8>, ZlibError> {
    decompress_with_limit(wrapped, dicts, dicts.limit)
}

pub fn decompress_with_limit(
    wrapped: &[u8],
    dicts: &Dictionaries,
    limit: usize,
) -> Result<Vec<u8>, ZlibError> {
    if !is_compressed(wrapped) || wrapped.len() < 14 {
        return Err(ZlibError::BadPrefix);
    }
    let id = u32::from_be_bytes([wrapped[6], wrapped[7], wrapped[8], wrapped[9]]);
    let dictionary = dicts.get(id).ok_or(ZlibError::UnknownDictionary { id })?;
    if adler32(dictionary) != id {
        return Err(ZlibError::DictionaryChecksum {
            id,
            actual: adler32(dictionary),
        });
    }

    let raw = &wrapped[10..wrapped.len() - 4];
    let trailer = &wrapped[wrapped.len() - 4..];
    let expected = u32::from_be_bytes([trailer[0], trailer[1], trailer[2], trailer[3]]);
    let mut inflate = Decompress::new(false);
    inflate
        .set_dictionary(dictionary)
        .map_err(|error| ZlibError::Damaged {
            reason: error.to_string(),
        })?;
    let mut output = Vec::new();
    let mut input_pos = 0usize;
    let mut buffer = [0u8; 8192];
    loop {
        let before_in = inflate.total_in() as usize;
        let before_out = inflate.total_out() as usize;
        let status = inflate
            .decompress(&raw[input_pos..], &mut buffer, FlushDecompress::None)
            .map_err(|error| ZlibError::Damaged {
                reason: error.to_string(),
            })?;
        let used = inflate.total_in() as usize - before_in;
        let made = inflate.total_out() as usize - before_out;
        input_pos += used;
        if output.len().saturating_add(made) > limit {
            return Err(ZlibError::TooLarge { limit });
        }
        output.extend_from_slice(&buffer[..made]);
        if status == Status::StreamEnd {
            break;
        }
        if used == 0 && made == 0 {
            return Err(ZlibError::Truncated);
        }
    }
    if input_pos != raw.len() {
        return Err(ZlibError::Damaged {
            reason: format!(
                "{} trailing byte(s) after the deflate stream",
                raw.len() - input_pos
            ),
        });
    }
    let actual = adler32(&output);
    if expected != actual {
        return Err(ZlibError::Checksum { expected, actual });
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Invented dictionary and two invented zlib streams with it. The bytes were
    // generated locally with Python zlib.compressobj(zdict=...) and contain no
    // real project data.
    const DICT: &[u8] = b"<SyntheticDictionary><Name>Alpha</Name></SyntheticDictionary>";
    const STREAM_HELLO: &[u8] = &[
        0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xc3, 0x2a, 0x16, 0xd1, 0xb3, 0xf1, 0x48, 0xcd, 0xc9,
        0xc9, 0xd7, 0xb7, 0x03, 0x00, 0x0b, 0xf3, 0x02, 0x9e,
    ];
    const STREAM_BIG: &[u8] = &[
        0x98, 0x00, 0x00, 0x02, 0x78, 0x7d, 0xc3, 0x2a, 0x16, 0xd1, 0xb3, 0x41, 0x08, 0xe6, 0x27,
        0x97, 0xe6, 0xa6, 0xe6, 0x95, 0xd8, 0x55, 0x0c, 0x13, 0x80, 0xec, 0x61, 0x98, 0xdf, 0x00,
        0x24, 0x5f, 0x6c, 0xd8,
    ];

    fn dicts() -> Dictionaries {
        let mut d = Dictionaries::new();
        d.insert(adler32(DICT), DICT.to_vec()).unwrap();
        d
    }

    #[test]
    fn wrapper_prefix_is_exact() {
        assert!(is_compressed(STREAM_HELLO));
        assert!(!is_compressed(&STREAM_HELLO[..9]));
        let mut bad = STREAM_HELLO.to_vec();
        bad[0] = 0;
        assert!(!is_compressed(&bad));
    }

    #[test]
    fn an_invented_stream_decompresses_and_checks_its_checksum() {
        let out = decompress(STREAM_HELLO, &dicts()).unwrap();
        assert_eq!(out, b"<Hello/>");
    }

    #[test]
    fn an_unknown_dictionary_is_an_error() {
        assert_eq!(
            decompress(STREAM_HELLO, &Dictionaries::new()),
            Err(ZlibError::UnknownDictionary { id: adler32(DICT) })
        );
    }

    #[test]
    fn a_truncated_stream_is_an_error() {
        let cut = &STREAM_HELLO[..STREAM_HELLO.len() - 3];
        let error = decompress(cut, &dicts()).unwrap_err();
        assert!(
            matches!(error, ZlibError::Truncated | ZlibError::Damaged { .. }),
            "{error:?}"
        );
        assert_eq!(
            decompress(&STREAM_HELLO[..8], &dicts()),
            Err(ZlibError::BadPrefix)
        );
    }

    #[test]
    fn a_damaged_stream_is_an_error() {
        let mut bad = STREAM_HELLO.to_vec();
        let last = bad.len() - 5;
        bad[last] ^= 0xff;
        let error = decompress(&bad, &dicts()).unwrap_err();
        assert!(
            matches!(
                error,
                ZlibError::Damaged { .. } | ZlibError::Checksum { .. }
            ),
            "{error:?}"
        );
    }

    #[test]
    fn a_checksum_mismatch_is_an_error() {
        let mut bad = STREAM_HELLO.to_vec();
        let last = bad.len() - 1;
        bad[last] ^= 0x01;
        let error = decompress(&bad, &dicts()).unwrap_err();
        assert!(
            matches!(
                error,
                ZlibError::Damaged { .. } | ZlibError::Checksum { .. }
            ),
            "{error:?}"
        );
    }

    #[test]
    fn output_limit_is_enforced() {
        let mut d = Dictionaries::with_limit(8);
        d.insert(adler32(DICT), DICT.to_vec()).unwrap();
        assert_eq!(
            decompress(STREAM_BIG, &d),
            Err(ZlibError::TooLarge { limit: 8 })
        );
    }

    #[test]
    fn a_dictionary_must_match_its_id() {
        let mut d = Dictionaries::new();
        assert!(matches!(
            d.insert(123, b"wrong".to_vec()),
            Err(ZlibError::DictionaryChecksum { .. })
        ));
    }
}
