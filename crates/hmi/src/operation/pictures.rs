//! Embedded screen pictures from the `PICTURE` section.
//!
//! Each record holds a chunked LZSS stream (same token format as screen
//! bodies, checksummed by the byte sum of the concatenated output) whose
//! decoded payload is a 4-byte prefix followed by a Windows DIB
//! (`BITMAPINFOHEADER` + palette + pixel data).

use crate::lzss;
use crate::record::SkippedRecord;

const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;
const BMP_HEADER_LEN: usize = 14;
const DIB_HEADER_LEN: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub index: usize,
    pub prefix: u32,
    pub width: i32,
    pub height: i32,
    pub bpp: u16,
    pub compression: u32,
    pub colors_used: u32,
    /// Raw Windows DIB bytes (`BITMAPINFOHEADER` + palette + pixels).
    pub dib: Vec<u8>,
}

impl Picture {
    /// Wraps `self.dib` in a 14-byte BMP file header (`BM`) so image viewers
    /// can open it directly.
    pub fn to_bmp(&self) -> Option<Vec<u8>> {
        if self.dib.len() < DIB_HEADER_LEN {
            return None;
        }
        let header_size = read_u32(&self.dib, 0)? as usize;
        if header_size < DIB_HEADER_LEN || header_size > self.dib.len() {
            return None;
        }
        let palette_entries = if self.colors_used != 0 {
            self.colors_used as usize
        } else if self.bpp <= 8 {
            1usize << usize::from(self.bpp)
        } else {
            0
        };
        let pixel_off = BMP_HEADER_LEN
            .checked_add(header_size)?
            .checked_add(palette_entries.checked_mul(4)?)?;
        let file_size = BMP_HEADER_LEN.checked_add(self.dib.len())?;
        let mut out = Vec::with_capacity(file_size);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&u32::try_from(file_size).ok()?.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&u32::try_from(pixel_off).ok()?.to_le_bytes());
        out.extend_from_slice(&self.dib);
        Some(out)
    }
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let b = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let b = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn read_i32(data: &[u8], offset: usize) -> Option<i32> {
    read_u32(data, offset).map(|v| v as i32)
}

fn decode_chunks(rec: &[u8]) -> Result<Vec<u8>, String> {
    if rec.len() < 24 {
        return Err("picture header shorter than 24 bytes".into());
    }
    let total_out = read_u32(rec, 12).ok_or("missing picture output length")? as usize;
    let checksum = read_u32(rec, 16).ok_or("missing picture checksum")?;
    let mut comp_len = usize::from(read_u16(rec, 20).ok_or("missing chunk length")?);
    let mut out_len = u32::from(read_u16(rec, 22).ok_or("missing chunk output length")?);
    if total_out > MAX_TOTAL_BYTES {
        return Err(format!("picture output length {total_out} is too large"));
    }
    let mut pos = 24usize;
    let mut result = Vec::with_capacity(total_out);
    while result.len() < total_out {
        let end = pos
            .checked_add(comp_len)
            .ok_or("picture chunk length overflows")?;
        let chunk = rec
            .get(pos..end)
            .ok_or("picture chunk past the end of the record")?;
        let decoded = lzss::decompress(chunk, out_len, None).map_err(|e| e.to_string())?;
        result.extend_from_slice(&decoded);
        pos = end;
        if result.len() >= total_out {
            break;
        }
        comp_len = usize::from(read_u16(rec, pos).ok_or("missing next chunk length")?);
        out_len = u32::from(read_u16(rec, pos + 2).ok_or("missing next chunk output length")?);
        pos += 4;
    }
    if result.len() != total_out {
        return Err(format!(
            "decoded {} bytes, expected {total_out}",
            result.len()
        ));
    }
    let got_sum = result
        .iter()
        .fold(0u32, |acc, &b| acc.wrapping_add(u32::from(b)));
    if got_sum != checksum {
        return Err(format!(
            "picture checksum 0x{got_sum:08x}, expected 0x{checksum:08x}"
        ));
    }
    Ok(result)
}

pub(crate) fn parse_pictures(
    records: &[Option<&[u8]>],
    skipped: &mut Vec<SkippedRecord>,
) -> Vec<Picture> {
    let mut pictures = Vec::new();
    for (index, record) in records.iter().enumerate() {
        let Some(rec) = record else { continue };
        let decoded = match decode_chunks(rec) {
            Ok(d) => d,
            Err(reason) => {
                skipped.push(SkippedRecord {
                    section: "PICTURE".into(),
                    index,
                    reason,
                });
                continue;
            }
        };
        if decoded.len() < 4 + DIB_HEADER_LEN {
            skipped.push(SkippedRecord {
                section: "PICTURE".into(),
                index,
                reason: "decoded picture shorter than prefix + BITMAPINFOHEADER".into(),
            });
            continue;
        }
        let prefix = read_u32(&decoded, 0).unwrap_or(0);
        let dib = decoded[4..].to_vec();
        let (Some(width), Some(height), Some(bpp), Some(compression), Some(colors_used)) = (
            read_i32(&dib, 4),
            read_i32(&dib, 8),
            read_u16(&dib, 14),
            read_u32(&dib, 16),
            read_u32(&dib, 32),
        ) else {
            skipped.push(SkippedRecord {
                section: "PICTURE".into(),
                index,
                reason: "truncated BITMAPINFOHEADER".into(),
            });
            continue;
        };
        pictures.push(Picture {
            index,
            prefix,
            width,
            height,
            bpp,
            compression,
            colors_used,
            dib,
        });
    }
    pictures
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lzss_literals(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for chunk in data.chunks(8) {
            out.push(0x00);
            out.extend_from_slice(chunk);
        }
        out
    }

    #[test]
    fn decodes_chunked_picture_and_wraps_bmp() {
        let mut payload = [0u8; 4 + DIB_HEADER_LEN + 8 + 4];
        payload[0..4].copy_from_slice(&1u32.to_le_bytes());
        let dib = &mut payload[4..];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes()); // biSize
        dib[4..8].copy_from_slice(&2i32.to_le_bytes()); // width
        dib[8..12].copy_from_slice(&1i32.to_le_bytes()); // height
        dib[12..14].copy_from_slice(&1u16.to_le_bytes()); // planes
        dib[14..16].copy_from_slice(&1u16.to_le_bytes()); // bpp = 1 (2 palette entries)
        dib[32..36].copy_from_slice(&2u32.to_le_bytes()); // colors_used
        let sum = payload
            .iter()
            .fold(0u32, |acc, &b| acc.wrapping_add(u32::from(b)));
        let (first, second) = payload.split_at(28);
        let c1 = lzss_literals(first);
        let c2 = lzss_literals(second);
        let mut rec = vec![0u8; 8];
        rec.extend_from_slice(&((rec.len() + 16 + c1.len() + 4 + c2.len()) as u32).to_le_bytes());
        rec.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        rec.extend_from_slice(&sum.to_le_bytes());
        rec.extend_from_slice(&(c1.len() as u16).to_le_bytes());
        rec.extend_from_slice(&(first.len() as u16).to_le_bytes());
        rec.extend_from_slice(&c1);
        rec.extend_from_slice(&(c2.len() as u16).to_le_bytes());
        rec.extend_from_slice(&(second.len() as u16).to_le_bytes());
        rec.extend_from_slice(&c2);

        let mut skipped = Vec::new();
        let pics = parse_pictures(&[Some(&rec)], &mut skipped);
        assert!(skipped.is_empty());
        assert_eq!(pics.len(), 1);
        assert_eq!(pics[0].width, 2);
        assert_eq!(pics[0].height, 1);
        assert_eq!(pics[0].bpp, 1);
        let bmp = pics[0].to_bmp().unwrap();
        assert_eq!(&bmp[..2], b"BM");
        assert_eq!(
            u32::from_le_bytes([bmp[10], bmp[11], bmp[12], bmp[13]]),
            14 + 40 + 8
        );
    }

    #[test]
    fn rejects_bad_checksum_without_panic() {
        let payload = vec![0u8; 4 + DIB_HEADER_LEN];
        let c = lzss_literals(&payload);
        let mut rec = vec![0u8; 8];
        rec.extend_from_slice(&0u32.to_le_bytes());
        rec.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        rec.extend_from_slice(&0xdeadbeefu32.to_le_bytes());
        rec.extend_from_slice(&(c.len() as u16).to_le_bytes());
        rec.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        rec.extend_from_slice(&c);

        let mut skipped = Vec::new();
        assert!(parse_pictures(&[Some(&rec)], &mut skipped).is_empty());
        assert_eq!(skipped.len(), 1);
        assert!(skipped[0].reason.contains("checksum"));
    }
}
