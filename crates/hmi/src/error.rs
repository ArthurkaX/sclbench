//! The crate's typed errors: a file that is not a PDATA.FWX, a truncated
//! header, or a section table or string store that does not fit its bytes.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidMagic {
        found: [u8; 4],
    },
    Truncated {
        what: &'static str,
        needed: usize,
        available: usize,
    },
    BadSectionTable {
        reason: &'static str,
    },
    BadStringStore {
        reason: &'static str,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMagic { found } => write!(
                f,
                "not a WinCC flexible PDATA.FWX file (expected magic ef be 0c 00, found {found:02x?}); a WinCC flexible .hmi project database is not a PDATA.FWX (only compiled .fwx files are read directly; supported OP277 ProSave .psb backups are extracted first)"
            ),
            Self::Truncated {
                what,
                needed,
                available,
            } => write!(
                f,
                "truncated WinCC flexible PDATA.FWX file while reading {what}: needs {needed} bytes, has {available}"
            ),
            Self::BadSectionTable { reason } => {
                write!(f, "corrupt PDATA.FWX section table: {reason}")
            }
            Self::BadStringStore { reason } => {
                write!(f, "corrupt PDATA.FWX string store: {reason}")
            }
        }
    }
}

impl std::error::Error for Error {}
