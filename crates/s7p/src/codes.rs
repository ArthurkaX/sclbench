//! The codes a subblock record carries: the editor a block was written in
//! (`BLKLANG`) and what the subblock holds (`SUBBLKTYP`). A code with no
//! known meaning is kept as read, so nothing a project holds is lost.

use crate::BlockType;
use serde::Serialize;

/// The editor a block was written in (`BLKLANG`): 1 STL, 4 SCL, as the
/// oracle's unlink patch shows; 2 LAD and 3 FBD; 5 the DB editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    Stl,
    Lad,
    Fbd,
    Scl,
    Db,
    Other(u32),
}

impl Language {
    pub fn from_code(code: u32) -> Self {
        match code {
            1 => Self::Stl,
            2 => Self::Lad,
            3 => Self::Fbd,
            4 => Self::Scl,
            5 => Self::Db,
            other => Self::Other(other),
        }
    }
    pub fn code(self) -> u32 {
        match self {
            Self::Stl => 1,
            Self::Lad => 2,
            Self::Fbd => 3,
            Self::Scl => 4,
            Self::Db => 5,
            Self::Other(code) => code,
        }
    }
}

/// As the table stores it: the number.
impl Serialize for Language {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u32(self.code())
    }
}

/// What a subblock record holds (`SUBBLKTYP`). A block's own subblock has
/// its block type's code (an FC's code 12, a DB's values 10); its
/// declaration text and its info texts (titles, comments, jump label names)
/// have codes of their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubblockKind {
    /// A UDT's declaration text.
    UdtText,
    /// An OB's `VAR_TEMP` text.
    ObText,
    FbText,
    FcText,
    DbText,
    SfcText,
    SfbText,
    ObCode,
    /// A DB's values (and its SSBPART layout).
    DbData,
    FcCode,
    SfcCode,
    FbCode,
    SfbCode,
    ObInfo,
    FbInfo,
    FcInfo,
    Other(u32),
}

impl SubblockKind {
    pub fn from_code(code: u32) -> Self {
        match code {
            1 => Self::UdtText,
            3 => Self::ObText,
            4 => Self::FbText,
            5 => Self::FcText,
            6 => Self::DbText,
            7 => Self::SfcText,
            8 => Self::ObCode,
            9 => Self::SfbText,
            10 => Self::DbData,
            12 => Self::FcCode,
            13 => Self::SfcCode,
            14 => Self::FbCode,
            15 => Self::SfbCode,
            17 => Self::ObInfo,
            18 => Self::FbInfo,
            19 => Self::FcInfo,
            other => Self::Other(other),
        }
    }
    pub fn code(self) -> u32 {
        match self {
            Self::UdtText => 1,
            Self::ObText => 3,
            Self::FbText => 4,
            Self::FcText => 5,
            Self::DbText => 6,
            Self::SfcText => 7,
            Self::ObCode => 8,
            Self::SfbText => 9,
            Self::DbData => 10,
            Self::FcCode => 12,
            Self::SfcCode => 13,
            Self::FbCode => 14,
            Self::SfbCode => 15,
            Self::ObInfo => 17,
            Self::FbInfo => 18,
            Self::FcInfo => 19,
            Self::Other(code) => code,
        }
    }

    /// The subblock with the code of a block of type `kind` (a DB's values);
    /// none for a UDT, a VAT or a type not known.
    pub fn code_of(kind: BlockType) -> Option<Self> {
        Some(match kind {
            BlockType::Ob => Self::ObCode,
            BlockType::Db => Self::DbData,
            BlockType::Fc => Self::FcCode,
            BlockType::Fb => Self::FbCode,
            BlockType::Sfc => Self::SfcCode,
            BlockType::Sfb => Self::SfbCode,
            BlockType::Vat | BlockType::Udt | BlockType::Unknown(_) => return None,
        })
    }

    /// The subblock with a block's declaration text (`VAR_INPUT ...`).
    pub fn text_of(kind: BlockType) -> Option<Self> {
        Some(match kind {
            BlockType::Fc => Self::FcText,
            BlockType::Fb => Self::FbText,
            BlockType::Db => Self::DbText,
            BlockType::Sfc => Self::SfcText,
            BlockType::Sfb => Self::SfbText,
            BlockType::Ob => Self::ObText,
            BlockType::Udt => Self::UdtText,
            BlockType::Vat | BlockType::Unknown(_) => return None,
        })
    }

    /// The info subblock of a code block: titles, comments, jump label names.
    pub fn info_of(kind: BlockType) -> Option<Self> {
        Some(match kind {
            BlockType::Fc => Self::FcInfo,
            BlockType::Fb => Self::FbInfo,
            BlockType::Ob => Self::ObInfo,
            _ => return None,
        })
    }
}

/// As the table stores it: the number.
impl Serialize for SubblockKind {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u32(self.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_round_trips_and_serializes_as_its_number() {
        for code in 0..64 {
            let language = Language::from_code(code);
            assert_eq!(language.code(), code);
            assert_eq!(serde_json::to_string(&language).unwrap(), code.to_string());
            let kind = SubblockKind::from_code(code);
            assert_eq!(kind.code(), code);
            assert_eq!(serde_json::to_string(&kind).unwrap(), code.to_string());
        }
        assert_eq!(Language::from_code(31), Language::Other(31));
        assert_eq!(SubblockKind::from_code(20), SubblockKind::Other(20));
    }

    #[test]
    fn subblocks_of_each_block_type() {
        use SubblockKind as S;
        for (kind, code, text, info) in [
            (BlockType::Fc, Some(12), Some(5), Some(19)),
            (BlockType::Fb, Some(14), Some(4), Some(18)),
            (BlockType::Ob, Some(8), Some(3), Some(17)),
            (BlockType::Db, Some(10), Some(6), None),
            (BlockType::Sfc, Some(13), Some(7), None),
            (BlockType::Sfb, Some(15), Some(9), None),
            (BlockType::Udt, None, Some(1), None),
            (BlockType::Vat, None, None, None),
            (BlockType::Unknown(99), None, None, None),
        ] {
            assert_eq!(S::code_of(kind).map(S::code), code, "{kind}");
            assert_eq!(S::text_of(kind).map(S::code), text, "{kind}");
            assert_eq!(S::info_of(kind).map(S::code), info, "{kind}");
        }
    }
}
