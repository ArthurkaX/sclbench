//! Only the single-child SQL text tree found in the supported project
//! properties. No arbitrary page lookup and no recursive tree traversal.
use super::{
    Database, Error, iam,
    page::{Page, u16_at, u32_at, u64_at},
};
use std::borrow::Cow;

pub(crate) struct Lobs<'a> {
    data: &'a [u8],
    pages: usize,
    allocated: Vec<u32>,
    unit: u64,
}

impl<'a> Database<'a> {
    pub(crate) fn lobs(&self, table: &str) -> Result<Lobs<'a>, Error> {
        let unit = self.catalog.lob_unit(table)?;
        let allocated = iam::allocated_pages(self.data, self.pages, unit.auid, 1, unit.iam_page)?;
        Ok(Lobs {
            data: self.data,
            pages: self.pages,
            allocated,
            unit: unit.auid,
        })
    }
}

impl<'a> Lobs<'a> {
    fn record(&self, rid: &[u8], id: u64) -> Result<&'a [u8], Error> {
        let number = u32_at(rid, 0).ok_or(Error::Catalog {
            reason: "short LOB page pointer",
        })?;
        let bad = |reason| Error::Page {
            page: number,
            reason,
        };
        if u16_at(rid, 4) != Some(1) || self.allocated.binary_search(&number).is_err() {
            return Err(bad("LOB page outside table allocation"));
        }
        let page = Page::new(self.data, number, self.pages)?;
        if page.signature() != 1
            || page.kind() != 3
            || page.own_page() != number
            || u16_at(page.bytes(), 36) != Some(1)
            || page.object_id() != (self.unit >> 16) as u32
            || page.index_id() != (self.unit >> 48) as u16
        {
            return Err(bad("invalid LOB page identity or unsupported page type"));
        }
        let slot = u16_at(rid, 6).ok_or_else(|| bad("short LOB slot pointer"))?;
        let records = page.records(page.data_end()?)?;
        let row = records
            .get(usize::from(slot))
            .copied()
            .flatten()
            .ok_or_else(|| bad("missing LOB slot"))?;
        let len = usize::from(u16_at(row, 2).ok_or_else(|| bad("short LOB header"))?);
        let record = row
            .get(..len)
            .ok_or_else(|| bad("LOB length exceeds slot"))?;
        if record.len() < 14 || u16_at(record, 0) != Some(8) || u64_at(record, 4) != Some(id) {
            return Err(bad("LOB record identity mismatch"));
        }
        Ok(record)
    }

    pub(crate) fn read(&self, pointer: &[u8]) -> Result<Cow<'a, [u8]>, Error> {
        let bad = |reason| Error::Allocation {
            rowset: self.unit,
            reason,
        };
        match pointer.len() {
            16 => self.read_tree(pointer).map(Cow::Borrowed),
            len if len >= 24 => self.read_fragments(pointer).map(Cow::Owned),
            _ => Err(bad("unsupported LOB pointer")),
        }
    }

    fn read_tree(&self, pointer: &[u8]) -> Result<&'a [u8], Error> {
        let bad = |reason| Error::Allocation {
            rowset: self.unit,
            reason,
        };
        let id = u64_at(pointer, 0)
            .filter(|n| *n != 0)
            .ok_or_else(|| bad("invalid LOB id"))?;
        let root = self.record(&pointer[8..], id)?;
        if root.len() != 84
            || u16_at(root, 12) != Some(5)
            || u16_at(root, 14) != Some(5)
            || u16_at(root, 16) != Some(1)
            || u16_at(root, 18) != Some(0)
        {
            return Err(bad("unsupported LOB tree shape"));
        }
        let leaf = self.record(&root[28..36], id)?;
        if u16_at(leaf, 12) != Some(3) {
            return Err(bad("unsupported LOB leaf"));
        }
        let bytes = &leaf[14..];
        if u32_at(root, 24) != u32::try_from(bytes.len()).ok() {
            return Err(bad("LOB payload length mismatch"));
        }
        Ok(bytes)
    }

    fn read_fragments(&self, pointer: &[u8]) -> Result<Vec<u8>, Error> {
        let bad = |reason| Error::Allocation {
            rowset: self.unit,
            reason,
        };
        // In-row LOB root: type 4, level bytes 1 and 2 (both zero in every
        // observed cell; links go straight to data and another level stays
        // an error), an unused byte, UpdateSeq and the id. Both level bytes
        // are required zero rather than guessing which one is the level.
        let Some(links) = pointer.len().checked_sub(12) else {
            return Err(bad("unsupported LOB pointer"));
        };
        if pointer.len() < 24
            || !links.is_multiple_of(12)
            || links / 12 > 5
            || pointer[0] != 4
            || pointer[1] != 0
            || pointer[2] != 0
        {
            return Err(bad("unsupported LOB pointer"));
        }
        let fragments = links / 12;
        let id = u32_at(pointer, 8)
            .filter(|n| *n != 0)
            .map(u64::from)
            .and_then(|n| n.checked_shl(16))
            .ok_or_else(|| bad("invalid LOB id"))?;
        let mut payload = Vec::new();
        let mut previous = 0u32;
        for index in 0..fragments {
            let at = 12 + index * 12;
            let end = u32_at(pointer, at).ok_or_else(|| bad("short LOB fragment pointer"))?;
            let length = end
                .checked_sub(previous)
                .filter(|n| *n != 0)
                .ok_or_else(|| bad("LOB fragment end is out of order"))?;
            let rid = &pointer[at + 4..at + 12];
            let leaf = self.record(rid, id)?;
            if u16_at(leaf, 12) != Some(3) {
                return Err(bad("unsupported LOB leaf"));
            }
            let expected = usize::try_from(length)
                .ok()
                .and_then(|n| n.checked_add(14))
                .ok_or_else(|| bad("LOB payload length mismatch"))?;
            if leaf.len() != expected {
                return Err(bad("LOB payload length mismatch"));
            }
            payload.extend_from_slice(&leaf[14..]);
            previous = end;
        }
        Ok(payload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mdf::page::PAGE_SIZE;
    #[test]
    fn only_the_allocated_matching_single_leaf_is_read() {
        let mut page = [0u8; PAGE_SIZE];
        let mut pointer = [0u8; 16];
        pointer[0] = 42;
        pointer[12] = 1;
        page[0] = 1;
        page[1] = 3;
        page[6] = 2;
        page[22] = 2;
        page[24] = 7;
        page[36] = 1;
        page[PAGE_SIZE - 2] = 96;
        page[PAGE_SIZE - 4] = 180;
        let root = &mut page[96..180];
        root[0] = 8;
        root[2] = 84;
        root[4] = 42;
        root[12] = 5;
        root[14] = 5;
        root[16] = 1;
        root[24] = 3;
        root[32] = 1;
        root[34] = 1;
        let leaf = &mut page[180..197];
        leaf[0] = 8;
        leaf[2] = 17;
        leaf[4] = 42;
        leaf[12] = 3;
        leaf[14..].copy_from_slice(b"abc");
        let mut lobs = lobs_for(&page);
        assert_eq!(lobs.read(&pointer).unwrap().as_ref(), b"abc");
        for end in 0..pointer.len() {
            assert!(lobs.read(&pointer[..end]).is_err())
        }
        for offset in [
            0,
            1,
            6,
            22,
            24,
            32,
            36,
            98,
            100,
            108,
            112,
            120,
            128,
            130,
            182,
            184,
            192,
            PAGE_SIZE - 2,
        ] {
            let mut damaged = page;
            damaged[offset] ^= if offset == 22 { 3 } else { 4 };
            assert!(
                lobs_for(&damaged).read(&pointer).is_err(),
                "offset {offset}"
            );
        }
        lobs.allocated.clear();
        assert!(lobs.read(&pointer).is_err());
    }
    fn fragment_page() -> [u8; PAGE_SIZE] {
        let mut page = [0u8; PAGE_SIZE];
        page[0] = 1;
        page[1] = 3;
        page[6] = 2;
        page[22] = 3;
        page[24] = 7;
        page[36] = 1;
        page[PAGE_SIZE - 2] = 96;
        page[PAGE_SIZE - 4] = 140;
        page[PAGE_SIZE - 6] = 184;
        for (at, payload) in [(96, &b"abc"[..]), (140, &b"def"[..]), (184, &b"ghi"[..])] {
            let len = 14 + payload.len();
            let leaf = &mut page[at..at + len];
            leaf[0] = 8;
            leaf[2..4].copy_from_slice(&(len as u16).to_le_bytes());
            leaf[6..10].copy_from_slice(&0x1234u32.to_le_bytes());
            leaf[12] = 3;
            leaf[14..].copy_from_slice(payload);
        }
        page
    }

    fn single_pointer() -> [u8; 24] {
        let mut pointer = [0u8; 24];
        pointer[..8].copy_from_slice(&[4, 0, 0, 0, 1, 0, 0, 0]);
        pointer[8..12].copy_from_slice(&0x1234u32.to_le_bytes());
        pointer[12..16].copy_from_slice(&3u32.to_le_bytes());
        pointer[20..22].copy_from_slice(&1u16.to_le_bytes());
        pointer
    }

    fn fragment_pointer() -> [u8; 36] {
        let mut pointer = [0u8; 36];
        pointer[..8].copy_from_slice(&[4, 0, 0, 0, 1, 0, 0, 0]);
        pointer[8..12].copy_from_slice(&0x1234u32.to_le_bytes());
        pointer[12..16].copy_from_slice(&3u32.to_le_bytes());
        pointer[20..22].copy_from_slice(&1u16.to_le_bytes());
        pointer[24..28].copy_from_slice(&6u32.to_le_bytes());
        pointer[28..32].copy_from_slice(&0u32.to_le_bytes());
        pointer[32..34].copy_from_slice(&1u16.to_le_bytes());
        pointer[34..36].copy_from_slice(&1u16.to_le_bytes());
        pointer
    }

    fn three_link_pointer() -> [u8; 48] {
        let mut pointer = [0u8; 48];
        pointer[..8].copy_from_slice(&[4, 0, 0, 0, 1, 0, 0, 0]);
        pointer[8..12].copy_from_slice(&0x1234u32.to_le_bytes());
        for (index, (end, slot)) in [(3u32, 0u16), (6, 1), (9, 2)].into_iter().enumerate() {
            let at = 12 + index * 12;
            pointer[at..at + 4].copy_from_slice(&end.to_le_bytes());
            pointer[at + 8..at + 10].copy_from_slice(&1u16.to_le_bytes());
            pointer[at + 10..at + 12].copy_from_slice(&slot.to_le_bytes());
        }
        pointer
    }

    #[test]
    fn direct_fragment_pointers_validate_the_root_and_links() {
        let page = fragment_page();
        let lobs = lobs_for(&page);
        let mut single = single_pointer();
        for update in [1u32, 4, 70000] {
            single[4..8].copy_from_slice(&update.to_le_bytes());
            assert_eq!(lobs.read(&single).unwrap().as_ref(), b"abc");
        }
        for unused in [0x0b, 0x55] {
            single[3] = unused;
            assert_eq!(lobs.read(&single).unwrap().as_ref(), b"abc");
        }
        let pointer = fragment_pointer();
        assert_eq!(lobs.read(&pointer).unwrap().as_ref(), b"abcdef");
        let three = three_link_pointer();
        assert_eq!(lobs.read(&three).unwrap().as_ref(), b"abcdefghi");

        let mut bad = single;
        bad[1] = 1;
        assert!(lobs.read(&bad).is_err());
        let mut bad = single;
        bad[2] = 1;
        assert!(lobs.read(&bad).is_err());
        let mut bad = single;
        bad[0] = 5;
        assert!(lobs.read(&bad).is_err());
        assert!(lobs.read(&single[..12]).is_err());
        assert!(lobs.read(&single[..20]).is_err());
        let mut bad = single.to_vec();
        bad.push(0);
        assert!(lobs.read(&bad).is_err());
        let mut six = [0u8; 84];
        six[..12].copy_from_slice(&single[..12]);
        assert!(lobs.read(&six).is_err());
        let mut bad = single;
        bad[12..16].copy_from_slice(&4u32.to_le_bytes());
        assert!(lobs.read(&bad).is_err());
        let mut bad = pointer;
        bad[24..28].copy_from_slice(&3u32.to_le_bytes());
        assert!(lobs.read(&bad).is_err());
        let mut bad = single;
        bad[8..12].copy_from_slice(&0x1235u32.to_le_bytes());
        assert!(lobs.read(&bad).is_err());
        assert!(lobs.read(&pointer[..32]).is_err());
    }

    fn lobs_for(page: &[u8]) -> Lobs<'_> {
        Lobs {
            data: page,
            pages: 1,
            unit: 2 << 48 | 7 << 16,
            allocated: vec![0],
        }
    }
}
