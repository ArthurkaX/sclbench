//! The LZSS variant of WinCC flexible screen bodies: a flag byte (bit 7
//! first, 0 = literal, 1 = back reference), then either a literal or a
//! 12-bit offset plus a 4-bit length (0xF means a following byte, 0 means a
//! following u16). Every read is checked: a truncated stream, length 0, an
//! offset 0 or past the output, a wrong length or checksum is an error.

use std::fmt;

/// Screens are at most a few hundred kilobytes; a larger declared length is
/// corruption, not something to allocate.
const MAX_OUTPUT: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LzssError {
    TooLarge { expected: u32 },
    UnexpectedEnd,
    ZeroLength,
    BadOffset { offset: usize, output_len: usize },
    LengthMismatch { got: usize, expected: usize },
    TrailingInput { remaining: usize },
    ChecksumMismatch { got: u32, expected: u32 },
}

impl fmt::Display for LzssError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { expected } => {
                write!(f, "declared output length {expected} is too large")
            }
            Self::UnexpectedEnd => write!(f, "compressed stream ends in the middle of a token"),
            Self::ZeroLength => write!(f, "back reference of length 0"),
            Self::BadOffset { offset, output_len } => {
                write!(
                    f,
                    "back reference offset {offset} past the output ({output_len} bytes)"
                )
            }
            Self::LengthMismatch { got, expected } => {
                write!(f, "decompressed {got} bytes, expected {expected}")
            }
            Self::TrailingInput { remaining } => {
                write!(f, "{remaining} bytes left in compressed stream")
            }
            Self::ChecksumMismatch { got, expected } => {
                write!(f, "checksum 0x{got:08x}, expected 0x{expected:08x}")
            }
        }
    }
}

impl std::error::Error for LzssError {}

/// Decompresses `raw` to exactly `out_len` bytes; `checksum`, when given, is
/// the sum of the output bytes.
pub fn decompress(raw: &[u8], out_len: u32, checksum: Option<u32>) -> Result<Vec<u8>, LzssError> {
    decode(raw, out_len, checksum, false)
}

pub(crate) fn decompress_exact(
    raw: &[u8],
    out_len: u32,
    checksum: u32,
) -> Result<Vec<u8>, LzssError> {
    decode(raw, out_len, Some(checksum), true)
}

fn decode(
    raw: &[u8],
    out_len: u32,
    checksum: Option<u32>,
    exact: bool,
) -> Result<Vec<u8>, LzssError> {
    let expected = out_len as usize;
    if expected > MAX_OUTPUT {
        return Err(LzssError::TooLarge { expected: out_len });
    }
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < raw.len() && out.len() < expected {
        let flags = raw[pos];
        pos += 1;
        for bit in 0..8 {
            if pos >= raw.len() || out.len() >= expected {
                break;
            }
            if (flags >> (7 - bit)) & 1 == 0 {
                out.push(raw[pos]);
                pos += 1;
                continue;
            }
            let b0 = *raw.get(pos).ok_or(LzssError::UnexpectedEnd)?;
            let b1 = *raw.get(pos + 1).ok_or(LzssError::UnexpectedEnd)?;
            pos += 2;
            let offset = usize::from(b0) | (usize::from(b1 & 0x0f) << 8);
            let hi = b1 >> 4;
            let length = if hi == 0x0f {
                let first = *raw.get(pos).ok_or(LzssError::UnexpectedEnd)?;
                pos += 1;
                if first == 0 {
                    let lo = *raw.get(pos).ok_or(LzssError::UnexpectedEnd)?;
                    let hi = *raw.get(pos + 1).ok_or(LzssError::UnexpectedEnd)?;
                    pos += 2;
                    usize::from(u16::from_le_bytes([lo, hi]))
                } else {
                    usize::from(first)
                }
            } else {
                usize::from(hi) + 2
            };
            if length == 0 {
                return Err(LzssError::ZeroLength);
            }
            if offset == 0 || offset > out.len() {
                return Err(LzssError::BadOffset {
                    offset,
                    output_len: out.len(),
                });
            }
            if out.len().saturating_add(length) > expected {
                return Err(LzssError::LengthMismatch {
                    got: out.len().saturating_add(length),
                    expected,
                });
            }
            for _ in 0..length {
                let byte = out[out.len() - offset];
                out.push(byte);
            }
        }
    }
    if out.len() != expected {
        return Err(LzssError::LengthMismatch {
            got: out.len(),
            expected,
        });
    }
    if exact && pos != raw.len() {
        return Err(LzssError::TrailingInput {
            remaining: raw.len() - pos,
        });
    }
    if let Some(expected_sum) = checksum {
        let got: u32 = out.iter().map(|&b| u32::from(b)).sum();
        if got != expected_sum {
            return Err(LzssError::ChecksumMismatch {
                got,
                expected: expected_sum,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_and_back_reference() {
        // flag 0x40: literal 'A', then back reference offset 1 length 4
        // (hi=2 -> len 4); the expected length stops the stream there.
        let raw = [0x40, b'A', 0x01, 0x20];
        assert_eq!(decompress(&raw, 5, Some(5 * 65)).unwrap(), b"AAAAA");
        // flag 0x20: literals A B, then offset 2 length 4.
        let raw = [0x20, b'A', b'B', 0x02, 0x20];
        assert_eq!(
            decompress(&raw, 6, Some(3 * 65 + 3 * 66)).unwrap(),
            b"ABABAB"
        );
        // A plain literal-only stream: flag 0, bytes, flag 0, remainder.
        let raw = [0x00, 1, 2, 3, 4, 5, 6, 7, 8, 0x00, 9];
        assert_eq!(
            decompress(&raw, 9, Some(45)).unwrap(),
            vec![1, 2, 3, 4, 5, 6, 7, 8, 9]
        );
    }

    #[test]
    fn rejects_zero_offset_and_past_output() {
        // flag 1: back reference offset 0, length 2
        assert_eq!(
            decompress(&[0x80, 0x00, 0x00], 2, None),
            Err(LzssError::BadOffset {
                offset: 0,
                output_len: 0
            })
        );
        // literal then offset 2 past the 1-byte output
        assert_eq!(
            decompress(&[0x40, b'x', 0x02, 0x00], 3, None),
            Err(LzssError::BadOffset {
                offset: 2,
                output_len: 1
            })
        );
    }

    #[test]
    fn rejects_zero_length_and_truncation() {
        // flag 1: offset 1 (hi=0xF so a length byte follows), length byte 0
        // then a u16 length 0.
        let raw = [0x80, 0x01, 0xf0, 0x00, 0x00, 0x00];
        assert_eq!(decompress(&raw, 2, None), Err(LzssError::ZeroLength));
        assert_eq!(
            decompress(&[0x80, 0x01], 2, None),
            Err(LzssError::UnexpectedEnd)
        );
        assert_eq!(
            decompress(&[0x80], 1, None),
            Err(LzssError::LengthMismatch {
                got: 0,
                expected: 1
            })
        );
    }

    #[test]
    fn rejects_checksum_and_huge_length() {
        assert_eq!(
            decompress(&[0x00, b'a'], 1, Some(0)),
            Err(LzssError::ChecksumMismatch {
                got: 97,
                expected: 0
            })
        );
        assert_eq!(
            decompress(&[0x00, b'a'], u32::MAX, None),
            Err(LzssError::TooLarge { expected: u32::MAX })
        );
    }
}
