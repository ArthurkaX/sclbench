use std::fmt;

#[derive(Debug)]
pub enum DecodeError {
    UnsupportedEncoding(String),
    InvalidUtf8(std::string::FromUtf8Error),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedEncoding(name) => write!(f, "unsupported encoding: {name}"),
            Self::InvalidUtf8(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// Decode bytes using a supported STEP 7 text encoding.
pub fn decode(bytes: &[u8], encoding: &str) -> Result<String, DecodeError> {
    let enc = match encoding.to_ascii_lowercase().as_str() {
        "windows-1251" | "cp1251" => encoding_rs::WINDOWS_1251,
        "windows-1252" | "cp1252" => encoding_rs::WINDOWS_1252,
        "utf-8" | "utf8" => {
            return String::from_utf8(bytes.to_vec()).map_err(DecodeError::InvalidUtf8);
        }
        _ => return Err(DecodeError::UnsupportedEncoding(encoding.to_owned())),
    };
    Ok(enc.decode(bytes).0.into_owned())
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn encoding_names_and_errors() {
        let encodings: &[(&str, &[u8], Result<&str, &str>)] = &[
            ("windows-1251", b"abc", Ok("abc")),
            ("cp1251", b"abc", Ok("abc")),
            ("windows-1252", b"abc", Ok("abc")),
            ("cp1252", b"abc", Ok("abc")),
            ("utf-8", b"abc", Ok("abc")),
            ("utf8", b"abc", Ok("abc")),
            ("bogus", b"abc", Err("unsupported encoding: bogus")),
            (
                "utf8",
                b"\xff",
                Err("invalid utf-8 sequence of 1 bytes from index 0"),
            ),
        ];
        for (name, bytes, expected) in encodings {
            assert_eq!(
                decode(bytes, name).map_err(|error| error.to_string()),
                expected.map(str::to_owned).map_err(str::to_owned),
                "{name}"
            );
        }
    }
}
