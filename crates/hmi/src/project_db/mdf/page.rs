//! A bounded view of one 8192-byte page and the little-endian primitives
//! every page and record read goes through.

use super::error::Error;

pub const PAGE_SIZE: usize = 8192;
pub const HEADER_SIZE: usize = 96;

pub fn u16_at(bytes: &[u8], offset: usize) -> Option<u16> {
    let raw: [u8; 2] = bytes.get(offset..offset.checked_add(2)?)?.try_into().ok()?;
    Some(u16::from_le_bytes(raw))
}

pub fn u32_at(bytes: &[u8], offset: usize) -> Option<u32> {
    let raw: [u8; 4] = bytes.get(offset..offset.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(raw))
}

pub struct Page<'a> {
    number: u32,
    bytes: &'a [u8],
}

impl<'a> Page<'a> {
    pub fn new(data: &'a [u8], number: u32, pages: usize) -> Result<Self, Error> {
        let start = (number as usize)
            .checked_mul(PAGE_SIZE)
            .ok_or(Error::PageOutOfRange {
                page: number,
                pages,
            })?;
        let end = start.checked_add(PAGE_SIZE).ok_or(Error::PageOutOfRange {
            page: number,
            pages,
        })?;
        let bytes = data.get(start..end).ok_or(Error::PageOutOfRange {
            page: number,
            pages,
        })?;
        Ok(Self { number, bytes })
    }

    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }

    pub fn signature(&self) -> u8 {
        self.bytes[0]
    }

    pub fn kind(&self) -> u8 {
        self.bytes[1]
    }

    pub fn index_id(&self) -> u16 {
        u16_at(self.bytes, 6).unwrap_or(0)
    }

    pub fn slot_count(&self) -> u16 {
        u16_at(self.bytes, 22).unwrap_or(0)
    }

    pub fn object_id(&self) -> u32 {
        u32_at(self.bytes, 24).unwrap_or(0)
    }

    pub fn own_page(&self) -> u32 {
        u32_at(self.bytes, 32).unwrap_or(0)
    }

    /// Offset where the slot array starts (records must end before it).
    pub fn data_end(&self) -> Result<usize, Error> {
        let slots = usize::from(self.slot_count());
        let bytes = slots.checked_mul(2).ok_or(Error::Page {
            page: self.number,
            reason: "slot count overflows the page",
        })?;
        let end = PAGE_SIZE.checked_sub(bytes).ok_or(Error::Page {
            page: self.number,
            reason: "slot count overflows the page",
        })?;
        if end < HEADER_SIZE {
            return Err(Error::Page {
                page: self.number,
                reason: "slot array reaches into the page header",
            });
        }
        Ok(end)
    }

    pub fn slot_offset(&self, slot: usize) -> Result<u16, Error> {
        if slot >= usize::from(self.slot_count()) {
            return Err(Error::Page {
                page: self.number,
                reason: "slot index is beyond the slot count",
            });
        }
        let at = PAGE_SIZE
            .checked_sub((slot + 1).checked_mul(2).ok_or(Error::Page {
                page: self.number,
                reason: "slot index overflows the page",
            })?)
            .ok_or(Error::Page {
                page: self.number,
                reason: "slot index overflows the page",
            })?;
        u16_at(self.bytes, at).ok_or(Error::Page {
            page: self.number,
            reason: "slot offset is outside the page",
        })
    }

    /// Every slot's record, each bounded by the next greater physical slot
    /// offset or the slot array. Nonzero offsets are validated once per page;
    /// a duplicate offset is refused as a damaged page.
    pub fn records(&self, data_end: usize) -> Result<Vec<Option<&'a [u8]>>, Error> {
        let count = usize::from(self.slot_count());
        let mut placed: Vec<(usize, usize)> = Vec::new();
        for slot in 0..count {
            let offset = usize::from(self.slot_offset(slot)?);
            if offset == 0 {
                continue;
            }
            if offset < HEADER_SIZE || offset >= data_end {
                return Err(Error::Page {
                    page: self.number,
                    reason: "slot offset is outside the data area",
                });
            }
            placed.push((offset, slot));
        }
        placed.sort_unstable_by_key(|&(offset, _)| offset);
        if placed.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return Err(Error::Page {
                page: self.number,
                reason: "duplicate slot offset",
            });
        }
        let mut records = vec![None; count];
        for (index, &(offset, slot)) in placed.iter().enumerate() {
            let end = placed.get(index + 1).map_or(data_end, |&(next, _)| next);
            records[slot] = Some(&self.bytes[offset..end]);
        }
        Ok(records)
    }
}

pub fn u64_at(bytes: &[u8], offset: usize) -> Option<u64> {
    let raw: [u8; 8] = bytes.get(offset..offset.checked_add(8)?)?.try_into().ok()?;
    Some(u64::from_le_bytes(raw))
}
