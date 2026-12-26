const SECTOR: &[u8] = b"\x00\xff\xff\xff\x01\x00\x00\x00Jan  8 200012:34:56";

pub fn block(tag: u8, number: u16, tx: u32, bytes: &[u8]) -> Vec<u8> {
    let mut raw = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let flags = raw.len();
        raw.push(0);
        for bit in 0..8 {
            if at == bytes.len() {
                break;
            }
            let byte = bytes[at];
            let run = bytes[at..]
                .iter()
                .take(256)
                .take_while(|&&b| b == byte)
                .count();
            if at > 0 && bytes[at - 1] == byte && run >= 4 {
                let count = run.min(255);
                raw[flags] |= 0x80 >> bit;
                raw.extend_from_slice(&[1, 0xf0, count as u8]);
                at += count;
            } else {
                raw.push(byte);
                at += 1;
            }
        }
    }
    let packed = raw.len() as u16;
    let unpacked = bytes.len() as u16;
    let sum: u32 = bytes.iter().map(|&byte| u32::from(byte)).sum();
    let mut header = vec![0; 29];
    header[0] = tag;
    header[1..5].copy_from_slice(&tx.to_le_bytes());
    header[5..7].copy_from_slice(&number.to_le_bytes());
    header[13..17].copy_from_slice(&(u32::from(packed) + 16).to_le_bytes());
    header[17..21].copy_from_slice(&u32::from(unpacked).to_le_bytes());
    header[21..25].copy_from_slice(&sum.to_le_bytes());
    header[25..27].copy_from_slice(&packed.to_le_bytes());
    header[27..29].copy_from_slice(&unpacked.to_le_bytes());
    header.extend(raw);
    header
}

pub fn entry(start: u16, size: usize) -> Vec<u8> {
    let mut bytes = vec![0; 32];
    bytes[..11].copy_from_slice(b"PDATA   FWX");
    bytes[26..28].copy_from_slice(&(start - 1).to_le_bytes());
    bytes[28..32].copy_from_slice(&(size as u32).to_le_bytes());
    bytes
}

pub fn image(blocks: &[Vec<u8>], split: bool) -> Vec<u8> {
    let mut image = SECTOR.to_vec();
    if split {
        let tail = blocks[0].len() - 9;
        image.resize(0x20000 - tail, 0xff);
        image.extend_from_slice(&blocks[0][..tail]);
        image.extend_from_slice(SECTOR);
        image.extend_from_slice(&blocks[0][tail..]);
        image.extend(blocks[1..].iter().flatten());
    } else {
        image.extend(blocks.iter().flatten());
    }
    image.resize(0x20000 * if split { 2 } else { 1 }, 0xff);
    image
}

pub fn backup(fwx: &[u8]) -> Vec<u8> {
    assert!(fwx.len() <= 0x4000);
    image(
        &[
            block(0x48, 2, 1, &entry(10, fwx.len())),
            block(0x48, 10, 1, fwx),
        ],
        false,
    )
}
