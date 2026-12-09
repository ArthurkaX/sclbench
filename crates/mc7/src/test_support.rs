use crate::{Blocks, Instr, Interface, decode_code};

/// Decodes every prefix of `code` (a block cut anywhere must not panic and
/// must still carry each byte exactly once), then the whole code, whose
/// instructions are returned.
pub(crate) fn decode_every_prefix(code: &[u8], iface: &Interface, blocks: &Blocks) -> Vec<Instr> {
    for end in 0..=code.len() {
        let decoded = decode_code(&code[..end], iface, blocks, None);
        assert_eq!(decoded.coverage_faults(end), [], "{:02x?}", &code[..end]);
    }
    decode_code(code, iface, blocks, None).instructions
}

/// Bytes written in hex separated by white space, a pair each or several
/// pairs to a word (`68 01` or `6801`).
pub(crate) fn hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .flat_map(|word| word.as_bytes().chunks(2))
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}
