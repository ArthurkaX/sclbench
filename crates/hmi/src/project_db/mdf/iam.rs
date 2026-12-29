//! Reading a table's allocated pages from its IAM page chain: each IAM page's
//! single-page pointer list and extent bitmap, linked through the page header
//! next-page pointer. Unallocated stale pages are never returned, so old
//! copies of rows cannot enter a table.

use super::error::Error;
use super::page::{HEADER_SIZE, Page, u16_at, u32_at};
use std::collections::BTreeSet;

/// One GAM interval: 63,904 extents of 8 pages each. The extent bitmap fixed
/// part is 7,988 bytes (63,904 bits); the trailing bytes of the record are not
/// bitmap.
const GAM_RANGE_PAGES: u32 = 511_232;
const GAM_EXTENTS: usize = 63_904;

/// General page header: next page number at 16 and its file id at 20.
const NEXT_PAGE_OFFSET: usize = 16;
/// Slot 0 fixed data starts four bytes after the slot offset; its IAM header
/// has the range start page at fixed offset 36 (+4 for the record header) and
/// its file id at +4.
const START_PAGE_OFFSET: usize = 40;
/// Single-page pointers start 46 bytes after the slot offset (four record
/// header bytes plus IAM header offset 42).
const POINTER_LIST_OFFSET: usize = 46;
const POINTERS: usize = 8;
const POINTER_SIZE: usize = 6;

pub(crate) fn allocated_pages(
    data: &[u8],
    pages: usize,
    rowset_id: u64,
    rcrows: u64,
    iam_page: Option<u32>,
) -> Result<Vec<u32>, Error> {
    let Some(first) = iam_page else {
        if rcrows == 0 {
            return Ok(Vec::new());
        }
        return Err(Error::MissingAllocation { rowset: rowset_id });
    };
    let mut allocated = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut current = first;
    loop {
        if !visited.insert(current) {
            return Err(Error::Allocation {
                rowset: rowset_id,
                reason: "IAM page chain loops",
            });
        }
        let next = read_iam_page(data, pages, current, rowset_id, &mut allocated)?;
        let Some(next) = next else {
            break;
        };
        current = next;
    }
    Ok(allocated.into_iter().collect())
}

fn read_iam_page(
    data: &[u8],
    pages: usize,
    number: u32,
    rowset_id: u64,
    allocated: &mut BTreeSet<u32>,
) -> Result<Option<u32>, Error> {
    let page = Page::new(data, number, pages)?;
    if page.signature() != 1 || page.kind() != 10 {
        return Err(Error::Allocation {
            rowset: rowset_id,
            reason: "IAM page does not have the IAM page type",
        });
    }
    if page.own_page() != number {
        return Err(Error::Page {
            page: number,
            reason: "own page number does not match the physical page",
        });
    }
    let slots = usize::from(page.slot_count());
    if slots < 1 {
        return Err(Error::Allocation {
            rowset: rowset_id,
            reason: "IAM page has no slot",
        });
    }
    let data_end = page.data_end()?;
    let body = page.bytes();
    let slot0 = usize::from(page.slot_offset(0)?);
    let pointer_end = slot0
        .checked_add(POINTER_LIST_OFFSET + POINTERS * POINTER_SIZE)
        .ok_or(Error::Allocation {
            rowset: rowset_id,
            reason: "single-page pointer list overflows",
        })?;
    if slot0 < HEADER_SIZE || pointer_end > data_end {
        return Err(Error::Allocation {
            rowset: rowset_id,
            reason: "single-page pointer list is outside the IAM page",
        });
    }
    check_range_start(body, slot0, number, rowset_id)?;
    read_pointers(body, slot0, pages, rowset_id, allocated)?;
    if slots >= 2 {
        let slot1 = usize::from(page.slot_offset(1)?);
        if slot1 != 0 {
            if slot1 < pointer_end {
                return Err(Error::Allocation {
                    rowset: rowset_id,
                    reason: "IAM slots overlap",
                });
            }
            read_bitmap(body, slot1, data_end, pages, number, rowset_id, allocated)?;
        }
    }
    read_next_page(body, rowset_id)
}

/// The IAM header names the start page of the range its extent bits cover.
/// The range is assumed to be the GAM interval containing this IAM page; a
/// different start page would make every extent bit mean another page.
fn check_range_start(body: &[u8], slot0: usize, number: u32, rowset_id: u64) -> Result<(), Error> {
    let assumed = (number / GAM_RANGE_PAGES) * GAM_RANGE_PAGES;
    let start = slot0
        .checked_add(START_PAGE_OFFSET)
        .ok_or(Error::Allocation {
            rowset: rowset_id,
            reason: "IAM start page overflows",
        })?;
    let start_page = u32_at(body, start).ok_or(Error::Allocation {
        rowset: rowset_id,
        reason: "IAM start page is outside the IAM page",
    })?;
    let start_file = u16_at(body, start + 4).ok_or(Error::Allocation {
        rowset: rowset_id,
        reason: "IAM start page file is outside the IAM page",
    })?;
    if start_file != 1 {
        return Err(Error::Allocation {
            rowset: rowset_id,
            reason: "IAM start page is not in the primary file",
        });
    }
    if start_page != assumed {
        return Err(Error::Allocation {
            rowset: rowset_id,
            reason: "IAM start page is not the start of the assumed range",
        });
    }
    Ok(())
}

fn read_pointers(
    body: &[u8],
    slot0: usize,
    pages: usize,
    rowset_id: u64,
    allocated: &mut BTreeSet<u32>,
) -> Result<(), Error> {
    for entry in 0..POINTERS {
        let base = slot0 + POINTER_LIST_OFFSET + entry * POINTER_SIZE;
        let number = u32_at(body, base).ok_or(Error::Allocation {
            rowset: rowset_id,
            reason: "single-page pointer is outside the IAM page",
        })?;
        let file = u16_at(body, base + 4).ok_or(Error::Allocation {
            rowset: rowset_id,
            reason: "single-page pointer is outside the IAM page",
        })?;
        if number == 0 {
            continue;
        }
        if file != 1 {
            return Err(Error::Allocation {
                rowset: rowset_id,
                reason: "single-page pointer is not in the primary file",
            });
        }
        if number as usize >= pages {
            return Err(Error::PageOutOfRange {
                page: number,
                pages,
            });
        }
        allocated.insert(number);
    }
    Ok(())
}

fn read_bitmap(
    body: &[u8],
    slot1: usize,
    data_end: usize,
    pages: usize,
    number: u32,
    rowset_id: u64,
    allocated: &mut BTreeSet<u32>,
) -> Result<(), Error> {
    // Slot 1 is a record: its fixed-part end at +2 is relative to the record
    // start, and its fixed data after the four-byte record header is the
    // extent bitmap.
    let fixed_end = usize::from(u16_at(body, slot1 + 2).ok_or(Error::Allocation {
        rowset: rowset_id,
        reason: "extent bitmap record header is outside the IAM page",
    })?);
    if fixed_end < 4 {
        return Err(Error::Allocation {
            rowset: rowset_id,
            reason: "extent bitmap record has no fixed data",
        });
    }
    let record_end = slot1.checked_add(fixed_end).ok_or(Error::Allocation {
        rowset: rowset_id,
        reason: "extent bitmap record overflows",
    })?;
    if record_end > data_end {
        return Err(Error::Allocation {
            rowset: rowset_id,
            reason: "extent bitmap record is outside the IAM page",
        });
    }
    let bitmap_start = slot1 + 4;
    let bitmap = body
        .get(bitmap_start..record_end)
        .ok_or(Error::Allocation {
            rowset: rowset_id,
            reason: "extent bitmap is outside the IAM page",
        })?;
    if bitmap.len() > GAM_EXTENTS.div_ceil(8) {
        return Err(Error::Allocation {
            rowset: rowset_id,
            reason: "extent bitmap is larger than the IAM range",
        });
    }
    let range_start = (number / GAM_RANGE_PAGES) * GAM_RANGE_PAGES;
    for (byte_index, byte) in bitmap.iter().enumerate() {
        if *byte == 0 {
            continue;
        }
        for bit in 0..8 {
            if *byte >> bit & 1 == 0 {
                continue;
            }
            let extent = byte_index * 8 + bit;
            let start = range_start as u64 + (extent as u64) * 8;
            if start >= pages as u64 {
                // A set bit past the current file end names an extent whose
                // pages do not exist in this file: a stale allocation bit
                // left in the IAM page (for example after the file was
                // shortened). There is no page to read, so it is ignored.
                continue;
            }
            let end = (start + 8).min(pages as u64);
            for page_number in start..end {
                allocated.insert(page_number as u32);
            }
        }
    }
    Ok(())
}

fn read_next_page(body: &[u8], rowset_id: u64) -> Result<Option<u32>, Error> {
    let next_page = u32_at(body, NEXT_PAGE_OFFSET).ok_or(Error::Allocation {
        rowset: rowset_id,
        reason: "IAM next page is outside the IAM page",
    })?;
    let next_file = u16_at(body, NEXT_PAGE_OFFSET + 4).ok_or(Error::Allocation {
        rowset: rowset_id,
        reason: "IAM next page file is outside the IAM page",
    })?;
    if next_page == 0 {
        if next_file != 0 {
            return Err(Error::Allocation {
                rowset: rowset_id,
                reason: "IAM next page is zero but its file is not",
            });
        }
        return Ok(None);
    }
    if next_file != 1 {
        return Err(Error::Allocation {
            rowset: rowset_id,
            reason: "next IAM page is not in the primary file",
        });
    }
    Ok(Some(next_page))
}
