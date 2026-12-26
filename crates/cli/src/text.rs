//! Text helpers shared by the commands: decoding stored bytes for display,
//! spelling byte runs the way the reports show them, and the diagnostics of
//! the source readers as every command shows them.

use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE, WINDOWS_1251, WINDOWS_1252};
use sclbench_awl::{Diagnostic, DiagnosticView, decode};

/// Decodes stored text in `encoding`, falling back to lossy UTF-8; STEP 7
/// pads fixed-width fields with NUL, which never belongs to the text.
pub fn text(bytes: &[u8], encoding: &str) -> String {
    decode(bytes, encoding)
        .unwrap_or_else(|_| String::from_utf8_lossy(bytes).into_owned())
        .replace('\0', "")
}

/// A text the project stores as typed in the editor: a declaration text, a
/// block record's field. STEP 7 keeps it in the ANSI code page of the PC it
/// ran on (Spanish comments in one corpus project, Russian ones in others);
/// windows-1252 maps every byte, so nothing is lost, and a build written
/// back in cp1252 gives the stored bytes again. Lossy UTF-8 turned each
/// accented letter into U+FFFD.
pub fn stored_text(bytes: &[u8]) -> String {
    text(bytes, "windows-1252")
}

/// `text` in the code page of a STEP 7 import, and how many of its
/// characters it has none for (written `?`). Windows-1252 first, as
/// [`stored_text`] reads the texts the project stores; a character it lacks
/// takes its Windows-1251 byte, as the decoder spells the upper half of a
/// CHAR or STRING literal in 1251 (`sclbench_mc7` `step7_char`): the file
/// then holds the literal's own byte again, which is what the compiler
/// stores whatever the guest's code page. The two pages agree on the
/// punctuation they share except `€`, which 1252 writes as 0x80.
pub fn ansi(text: &str) -> (Vec<u8>, usize) {
    let mut out = Vec::with_capacity(text.len());
    let mut missing = 0;
    let mut buf = [0; 4];
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c as u8);
            continue;
        }
        let one = c.encode_utf8(&mut buf);
        let byte = [encoding_rs::WINDOWS_1252, encoding_rs::WINDOWS_1251]
            .iter()
            .find_map(|page| match page.encode(one) {
                (bytes, _, false) if bytes.len() == 1 => Some(bytes[0]),
                _ => None,
            });
        match byte {
            Some(byte) => out.push(byte),
            None => {
                out.push(b'?');
                missing += 1;
            }
        }
    }
    (out, missing)
}

/// Whether cp1252 (STEP 7's code page) holds every character of `text`.
pub fn cp1252_missing(text: &str) -> Option<char> {
    let mut buf = [0; 4];
    for c in text.chars() {
        let one = c.encode_utf8(&mut buf);
        let (_, _, unmappable) = encoding_rs::WINDOWS_1252.encode(one);
        if unmappable {
            return Some(c);
        }
    }
    None
}

/// Upper-case hex bytes separated by single spaces (`65 00`).
pub fn hex_bytes(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The encoding of a text file and the bytes after its byte order mark: UTF-16
/// by its mark (a spreadsheet's `Unicode text`), UTF-8 when the bytes are
/// valid UTF-8 (the mark or not), else Windows-1251 when that reads as
/// Cyrillic words and few of them mix Latin with Cyrillic letters, else
/// Windows-1252.
pub fn encoding_of(bytes: &[u8]) -> (&'static Encoding, &[u8]) {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return (UTF_16LE, rest);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return (UTF_16BE, rest);
    }
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if std::str::from_utf8(body).is_ok() {
        return (UTF_8, body);
    }
    match reads_as_cyrillic(&WINDOWS_1251.decode(body).0) {
        true => (WINDOWS_1251, body),
        false => (WINDOWS_1252, body),
    }
}

/// How many words mixing Latin with Cyrillic letters may stand against the
/// Cyrillic words before the text is no Cyrillic: one in four. A name like
/// such as `mA` or `ResetOK` (Cyrillic and Latin letters mixed) in a Russian manual is one word in hundreds. German read
/// as 1251 mixes letters in every word a umlaut is in (a German word with an o-umlaut read
/// as 1251 is all Cyrillic, one with an a-umlaut next to Latin letters mixes), so the two stand far apart.
const MIXED_SHARE: (usize, usize) = (1, 4);

/// Whether `text` read as 1251 is a Cyrillic text: it holds Cyrillic words
/// and the words mixing Latin with Cyrillic letters are a small share of
/// them, no larger than [`MIXED_SHARE`].
fn reads_as_cyrillic(text: &str) -> bool {
    let cyrillic = |c: char| ('\u{400}'..='\u{4FF}').contains(&c);
    let (mut cyr, mut mixed) = (0, 0);
    for word in text.split(|c: char| !c.is_alphabetic()) {
        let (has_cyr, has_latin) = (
            word.chars().any(cyrillic),
            word.chars().any(|c| c.is_ascii_alphabetic()),
        );
        match (has_cyr, has_latin) {
            (true, true) => {
                cyr += 1;
                mixed += 1;
            }
            (true, false) => cyr += 1,
            _ => {}
        }
    }
    let (num, den) = MIXED_SHARE;
    cyr > 0 && mixed * den <= cyr * num
}

/// A document read: what an agent greps and what `docs` counts.
pub struct Text {
    pub encoding: &'static Encoding,
    /// The decoded text, its byte order mark dropped, its line breaks LF.
    pub text: String,
    /// The lines of [`Text::text`]: an empty file has none.
    pub lines: usize,
}

pub fn read(bytes: &[u8]) -> Text {
    let (encoding, body) = encoding_of(bytes);
    let (decoded, _, _) = encoding.decode(body);
    let text = line_breaks(&decoded);
    let lines = text.lines().count();
    Text {
        encoding,
        text,
        lines,
    }
}

/// `text` with every line break LF: the export writes LF whatever the file
/// it came from had, so a line number is the same in both.
fn line_breaks(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Whether `bytes` is no text: a NUL byte in it. UTF-16 writes ASCII as a
/// letter and a NUL, so its byte order mark excuses them; without a mark a
/// UTF-16 file reads as no text, which the refusal says plainly enough.
pub fn is_binary(bytes: &[u8]) -> bool {
    match bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        true => false,
        false => bytes.contains(&0),
    }
}

/// A source reader's diagnostic (`sclbench_awl::Diagnostic`) as read from
/// `file`, the block's name in `encoding`: on stderr one line,
/// `FILE:LINE: MESSAGE` and then the stage, the kind, the column and the
/// block; in JSON the same facts as fields.
pub fn diagnostic<'a>(file: &'a str, d: &'a Diagnostic, encoding: &str) -> DiagnosticView<'a> {
    d.view(Some(file), |bytes| text(bytes, encoding))
}

/// The diagnostics of `file`, for a JSON record.
pub fn diagnostics<'a>(
    file: &'a str,
    all: impl IntoIterator<Item = &'a Diagnostic>,
    encoding: &str,
) -> Vec<DiagnosticView<'a>> {
    (all.into_iter())
        .map(|d| diagnostic(file, d, encoding))
        .collect()
}

/// Each diagnostic of `file` as its line on stderr.
pub fn print_diagnostics<'a>(
    file: &str,
    all: impl IntoIterator<Item = &'a Diagnostic>,
    encoding: &str,
) {
    for d in all {
        eprintln!("{}", diagnostic(file, d, encoding));
    }
}

#[cfg(test)]
mod tests {
    use super::{ansi, encoding_of, is_binary, read};

    #[test]
    fn the_encoding_of_a_text_is_read_from_its_bytes() {
        // (bytes, encoding): the marks first, then UTF-8, then the code pages
        let cases: [(&[u8], &str); 6] = [
            (b"\xFF\xFEa\x00", "UTF-16LE"),
            (b"\xFE\xFF\x00a", "UTF-16BE"),
            (b"plain ascii", "UTF-8"),
            (b"\xEF\xBB\xBFumlaut", "UTF-8"),
            (b"\xCE\xF1\xF2", "windows-1251"),
            (b"Absperrung \xfcber", "windows-1252"),
        ];
        for (bytes, encoding) in cases {
            assert_eq!(encoding_of(bytes).0.name(), encoding, "{bytes:?}");
        }
        // the mark itself is not part of the bytes read
        assert_eq!(encoding_of(b"\xEF\xBB\xBFumlaut").1, b"umlaut");
    }

    /// One word mixing Latin with Cyrillic letters (such as `mA` or `ResetOK` with Cyrillic and Latin letters mixed) is a
    /// name in a Russian manual, not a Latin text read as 1251; a text that
    /// mixes them in most words is the German one the 1251 reading made.
    #[test]
    fn a_cyrillic_text_tolerates_the_odd_mixed_word() {
        use encoding_rs::{WINDOWS_1251, WINDOWS_1252};
        let russian = "\u{41d}\u{430}\u{441}\u{43e}\u{441} 2: \u{43f}\u{443}\u{441}\u{43a} \u{43a}\u{43d}\u{43e}\u{43f}\u{43a}\u{43e}\u{439}, \u{43c}A \u{43d}\u{430} \u{432}\u{445}\u{43e}\u{434}\u{435}, \u{421}\u{431}\u{440}\u{43e}\u{441}OK \u{443} \u{448}\u{43a}\u{430}\u{444}\u{430}, \
                       \u{43b}\u{438}\u{43d}\u{438}\u{44f} 4 \u{43e}\u{441}\u{442}\u{430}\u{43d}\u{430}\u{432}\u{43b}\u{438}\u{432}\u{430}\u{435}\u{442}\u{441}\u{44f} \u{43f}\u{43e} \u{43c}\u{43e}\u{434}\u{443}\u{43b}\u{44e} 3, \u{43d}\u{430}\u{441}\u{43e}\u{441} 3 — \
                       \u{43d}\u{430}\u{43f}\u{43e}\u{440} \u{438} \u{440}\u{430}\u{441}\u{445}\u{43e}\u{434} \u{440}\u{430}\u{441}\u{442}\u{443}\u{442} \u{43c}\u{435}\u{434}\u{43b}\u{435}\u{43d}\u{43d}\u{43e}, \u{430} \u{43b}\u{438}\u{43d}\u{438}\u{44f} 5 \u{441}\u{442}\u{43e}\u{438}\u{442}.";
        // (text, how it is written, the encoding it must be read as)
        let cases: [(&str, &'static encoding_rs::Encoding, &str); 4] = [
            (russian, WINDOWS_1251, "windows-1251"),
            (
                "\u{41e}\u{43f}\u{438}\u{441}\u{430}\u{43d}\u{438}\u{435} \u{43d}\u{430}\u{441}\u{43e}\u{441}\u{430} \u{438} \u{43b}\u{438}\u{43d}\u{438}\u{438} 4",
                WINDOWS_1251,
                "windows-1251",
            ),
            // German read as 1251 mixes letters in every word a umlaut is in
            (
                "F\u{f6}rderband l\u{e4}uft \u{fc}ber die Anlage",
                WINDOWS_1252,
                "windows-1252",
            ),
            // no Cyrillic: Latin, whatever the marks
            (
                "F\u{fc}hrung \u{2013} Regelung",
                WINDOWS_1252,
                "windows-1252",
            ),
        ];
        for (text, page, encoding) in cases {
            let bytes = page.encode(text).0.into_owned();
            assert_eq!(encoding_of(&bytes).0.name(), encoding, "{text}");
        }
    }

    #[test]
    fn a_build_text_is_cp1252_then_cp1251() {
        // (text, bytes, characters without a byte)
        let cases: [(&str, &[u8], usize); 5] = [
            ("x := 1;", b"x := 1;", 0),
            (
                "// Geschwindigkeit \u{fc}ber",
                b"// Geschwindigkeit \xfcber",
                0,
            ),
            ("c := '\u{416}';", b"c := '\xc6';", 0),
            ("\u{20ac} \u{2013} \u{b0}", b"\x80 \x96 \xb0", 0),
            ("\u{6f22}", b"?", 1),
        ];
        for (text, bytes, missing) in cases {
            assert_eq!(ansi(text), (bytes.to_vec(), missing), "{text}");
        }
    }
    #[test]
    fn a_document_reads_as_its_encoding_and_lf() {
        use encoding_rs::{UTF_16LE, WINDOWS_1251, WINDOWS_1252};
        let cases: [(&[u8], &'static encoding_rs::Encoding, &str, usize); 5] = [
            (b"\xEF\xBB\xBFLevel\n", encoding_rs::UTF_8, "Level\n", 1),
            (b"\xFF\xFEP\x00u\x00m\x00p\x00\n\x00", UTF_16LE, "Pump\n", 1),
            (
                b"\xCE\xF1\xF2\xE0\xED\xEE\xE2\n",
                WINDOWS_1251,
                "\u{41e}\u{441}\u{442}\u{430}\u{43d}\u{43e}\u{432}\n",
                1,
            ),
            (
                b"Absperrung \xfcber\n",
                WINDOWS_1252,
                "Absperrung \u{fc}ber\n",
                1,
            ),
            (b"a\r\nb\rc\n", encoding_rs::UTF_8, "a\nb\nc\n", 3),
        ];
        for (bytes, encoding, text, lines) in cases {
            let read = read(bytes);
            assert_eq!(
                (read.encoding, read.text.as_str(), read.lines),
                (encoding, text, lines)
            );
        }
        assert_eq!(read(b"").lines, 0);
        assert_eq!(read(b"\n").lines, 1);
    }

    #[test]
    fn a_nul_byte_is_no_text_unless_the_file_is_utf16() {
        assert!(is_binary(b"a\0b"));
        assert!(is_binary(b"PK\x03\x04\0\0"));
        assert!(!is_binary(b"\xFF\xFEP\x00u\x00"));
        assert!(!is_binary(b"\xFE\xFF\x00P"));
        assert!(!is_binary(b"plain text\n"));
    }
}
