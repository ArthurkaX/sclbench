//! Only the single-child SQL text tree found in the supported project
//! properties. No arbitrary page lookup and no recursive tree traversal.
use super::{
    Database, Error, iam,
    page::{Page, u16_at, u32_at, u64_at},
};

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

    pub(crate) fn read(&self, pointer: &[u8]) -> Result<&'a [u8], Error> {
        let bad = |reason| Error::Allocation {
            rowset: self.unit,
            reason,
        };
        if pointer.len() != 16 {
            return Err(bad("unsupported LOB pointer"));
        }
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
        assert_eq!(lobs.read(&pointer).unwrap(), b"abc");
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
    fn lobs_for(page: &[u8]) -> Lobs<'_> {
        Lobs {
            data: page,
            pages: 1,
            unit: 2 << 48 | 7 << 16,
            allocated: vec![0],
        }
    }
}
