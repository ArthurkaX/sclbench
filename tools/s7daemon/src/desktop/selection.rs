//! What is selected in SIMATIC Manager: the path of the tree's selected node and the list's
//! selected items of the active project window, read by `remote::read_selection` with TVM_/LVM_
//! messages, taken apart here into program, folder and blocks.
//!
//! Seen on the VM (`raw/a2-msg-blocks.txt`, `raw/c2-ui-after-editor-saveas.txt`):
//! `plant / SIMATIC S7-300 (english) / CPU314 / S7 Program / Blocks` with `[FC999]` selected.

use crate::blocks::parse_block;

/// The raw reading: tree path from the root, the list's selected items.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    pub tree: Vec<String>,
    pub list: Vec<String>,
}

/// An S7 program as the tree shows it: its name and its parent's (the CPU, or the project for a
/// program without station).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramRef {
    pub name: String,
    pub parent: String,
}

impl ProgramRef {
    /// The program a `LogPath` names, as the tree shows it: `PLANT\Station\CPU 314\S7
    /// Program(1)` is `S7 Program(1)` on `CPU 314`. STEP 7 gives the `online-list` answer's
    /// program as this path, which names the block folder of a project with several.
    pub fn from_log_path(path: &str) -> Option<ProgramRef> {
        let mut parts = path.rsplit('\\').map(str::trim).filter(|p| !p.is_empty());
        let name = parts.next()?.to_string();
        Some(ProgramRef {
            name,
            parent: parts.next().unwrap_or_default().to_string(),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Context {
    pub program: Option<ProgramRef>,
    /// The tree's selected node (`Blocks`, `Sources Files`, a station, the project).
    pub folder: Option<String>,
    /// Selected blocks of the list (`FC999`), when the node is a program's Blocks folder.
    pub blocks: Vec<String>,
    /// Selected sources of the list (`batch001`), when the node is a program's Sources folder.
    pub sources: Vec<String>,
    /// The program's symbol table is selected in the list (the program's node shows `Symbols`
    /// beside its folders).
    pub symbols: bool,
}

/// The names a program's folders carry, English and German (the English STEP 7 on the VM calls
/// the sources folder "Sources Files").
const BLOCKS: [&str; 2] = ["Blocks", "Bausteine"];
const SOURCES: [&str; 4] = ["Sources", "Sources Files", "Source Files", "Quellen"];
const SYMBOLS: [&str; 2] = ["Symbols", "Symbole"];
const PROGRAM_FOLDERS: [&str; 8] = [
    "Blocks",
    "Bausteine",
    "Sources",
    "Sources Files",
    "Source Files",
    "Quellen",
    "Symbols",
    "Symbole",
];

fn is_one_of(name: &str, set: &[&str]) -> bool {
    set.iter().any(|s| s.eq_ignore_ascii_case(name.trim()))
}

pub fn context(sel: &Selection) -> Context {
    let n = sel.tree.len();
    let folder = sel.tree.last().cloned();
    let at = |i: usize| sel.tree.get(i).cloned().unwrap_or_default();
    let program = if n >= 2 && is_one_of(&sel.tree[n - 1], &PROGRAM_FOLDERS) {
        // a program's folder is selected: the program is its parent
        Some(ProgramRef {
            name: at(n - 2),
            parent: if n >= 3 { at(n - 3) } else { String::new() },
        })
    } else if n >= 1 && sel.list.iter().any(|i| is_one_of(i, &PROGRAM_FOLDERS)) {
        // the program itself is selected: its list shows its folders
        Some(ProgramRef {
            name: at(n - 1),
            parent: if n >= 2 { at(n - 2) } else { String::new() },
        })
    } else {
        None
    };
    let in_blocks = folder.as_deref().is_some_and(|f| is_one_of(f, &BLOCKS));
    let in_sources = folder.as_deref().is_some_and(|f| is_one_of(f, &SOURCES));
    let blocks = if in_blocks {
        sel.list.iter().filter_map(|i| parse_block(i)).collect()
    } else {
        Vec::new()
    };
    let sources = if in_sources {
        sel.list
            .iter()
            .map(|i| i.trim().to_string())
            .filter(|i| !i.is_empty())
            .collect()
    } else {
        Vec::new()
    };
    // the table is an item of the program's list, not a folder of the tree
    let symbols = program.is_some()
        && !in_blocks
        && !in_sources
        && sel.list.iter().any(|i| is_one_of(i, &SYMBOLS));
    Context {
        program,
        folder,
        blocks,
        sources,
        symbols,
    }
}

impl Context {
    /// Something of a program is selected that "only the selected" can take.
    pub fn has_items(&self) -> bool {
        self.program.is_some()
            && (!self.blocks.is_empty() || !self.sources.is_empty() || self.symbols)
    }

    /// The selected items in a few words: `FC1, FB2`, `12 blocks`, `symbol table`.
    pub fn items_label(&self, max: usize) -> String {
        let (names, kind) = if !self.blocks.is_empty() {
            (&self.blocks, "blocks")
        } else if !self.sources.is_empty() {
            (&self.sources, "sources")
        } else {
            return if self.symbols {
                "symbol table".into()
            } else {
                String::new()
            };
        };
        if names.len() <= max {
            names.join(", ")
        } else {
            format!("{} {kind}", names.len())
        }
    }

    /// One line for the top of the menu.
    pub fn describe(&self) -> String {
        let place = match (&self.program, &self.folder) {
            (Some(p), Some(f)) if f != &p.name => format!("{} / {f}", p.name),
            (Some(p), _) => p.name.clone(),
            (None, Some(f)) => f.clone(),
            (None, None) => "nothing selected".into(),
        };
        if !self.blocks.is_empty() {
            match self.blocks.len() {
                1..=4 => format!("{place}: {}", self.blocks.join(", ")),
                n => format!("{place}: {}, … ({n} blocks)", self.blocks[..3].join(", ")),
            }
        } else if !self.sources.is_empty() {
            match self.sources.len() {
                1..=4 => format!("{place}: {}", self.sources.join(", ")),
                n => format!("{place}: {}, … ({n} sources)", self.sources[..3].join(", ")),
            }
        } else if self.symbols {
            format!("{place}: symbol table")
        } else {
            place
        }
    }
}

/// The message structures the Manager's controls read, laid out for the Manager's bitness (it is a
/// 32-bit program; the daemon is 64-bit). `text` is the address of the text buffer in the
/// Manager's memory.
pub mod layout {
    /// LVITEMW with LVIF_TEXT for item `item`, sub-item 0.
    pub fn lvitem(wide: bool, item: i32, text: u64, cch: i32) -> Vec<u8> {
        let mut b = Vec::new();
        for v in [1u32 /* LVIF_TEXT */, item as u32, 0, 0, 0] {
            b.extend(v.to_le_bytes());
        }
        if wide {
            b.extend([0u8; 4]); // alignment of pszText
            b.extend(text.to_le_bytes());
        } else {
            b.extend((text as u32).to_le_bytes());
        }
        b.extend(cch.to_le_bytes());
        b.resize(if wide { 88 } else { 64 }, 0);
        b
    }

    /// TVITEMW with TVIF_TEXT | TVIF_HANDLE for `item`.
    pub fn tvitem(wide: bool, item: u64, text: u64, cch: i32) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend(0x11u32.to_le_bytes());
        if wide {
            b.extend([0u8; 4]);
            b.extend(item.to_le_bytes());
        } else {
            b.extend((item as u32).to_le_bytes());
        }
        b.extend([0u8; 8]); // state, stateMask
        if wide {
            b.extend(text.to_le_bytes());
        } else {
            b.extend((text as u32).to_le_bytes());
        }
        b.extend(cch.to_le_bytes());
        b.resize(if wide { 56 } else { 40 }, 0);
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sel(tree: &str, list: &[&str]) -> Selection {
        Selection {
            tree: tree
                .split(" / ")
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect(),
            list: list.iter().map(|s| s.to_string()).collect(),
        }
    }

    /// The `LogPath` of `online-list`'s answer (the VM: `PLANT\SIMATIC 300(1)\CPU 319-3
    /// PN/DP\S7 Program(1)`) names the program the comparison read.
    #[test]
    fn a_log_path_names_its_program() {
        assert_eq!(
            ProgramRef::from_log_path(r"PLANT\SIMATIC 300(1)\CPU 319-3 PN/DP\S7 Program(1)"),
            Some(ProgramRef {
                name: "S7 Program(1)".into(),
                parent: "CPU 319-3 PN/DP".into(),
            })
        );
        // no CPU level (a program of the project itself) and a trailing backslash
        assert_eq!(
            ProgramRef::from_log_path(r"PLANT\S7 Program\\"),
            Some(ProgramRef {
                name: "S7 Program".into(),
                parent: "PLANT".into(),
            })
        );
        assert_eq!(ProgramRef::from_log_path(""), None);
        assert_eq!(ProgramRef::from_log_path(r"\\"), None);
    }

    /// Readings seen on the VM.
    #[test]
    fn real_blocks_folder() {
        let c = context(&sel(
            "plant / SIMATIC S7-300 (english) / CPU314 / S7 Program / Blocks",
            &["FC999"],
        ));
        assert_eq!(
            c.program,
            Some(ProgramRef {
                name: "S7 Program".into(),
                parent: "CPU314".into()
            })
        );
        assert_eq!(c.folder.as_deref(), Some("Blocks"));
        assert_eq!(c.blocks, vec!["FC999"]);
        assert_eq!(c.describe(), "S7 Program / Blocks: FC999");
        let c = context(&sel(
            "plant / SIMATIC S7-300 (english) / CPU314 / S7 Program / Blocks",
            &[],
        ));
        assert_eq!(c.describe(), "S7 Program / Blocks");
    }

    /// The Sources folder and the program itself, as read on the VM (vmtest 12-10).
    #[test]
    fn real_sources_and_program() {
        let c = context(&sel(
            "plant / SIMATIC S7-300 (english) / CPU314 / S7 Program / Sources Files",
            &["sclb_e2"],
        ));
        assert_eq!(
            c.program,
            Some(ProgramRef {
                name: "S7 Program".into(),
                parent: "CPU314".into()
            })
        );
        assert!(c.blocks.is_empty());
        assert_eq!(c.sources, vec!["sclb_e2"]);
        assert_eq!(c.describe(), "S7 Program / Sources Files: sclb_e2");
        let c = context(&sel(
            "plant / SIMATIC S7-300 (english) / CPU314 / S7 Program",
            &["Blocks"],
        ));
        assert_eq!(
            c.program,
            Some(ProgramRef {
                name: "S7 Program".into(),
                parent: "CPU314".into()
            })
        );
        assert_eq!(c.describe(), "S7 Program");
    }

    #[test]
    fn real_project_root() {
        let c = context(&sel("plant", &[]));
        assert_eq!(
            c,
            Context {
                program: None,
                folder: Some("plant".into()),
                blocks: vec![],
                sources: vec![],
                symbols: false,
            }
        );
        assert_eq!(c.describe(), "plant");
        assert_eq!(
            context(&Selection::default()).describe(),
            "nothing selected"
        );
    }

    #[test]
    fn program_selected_and_system_items() {
        let c = context(&sel(
            "plant / SIMATIC 300(1) / CPU 315-2 DP / S7-Programm(1)",
            &["Bausteine"],
        ));
        assert_eq!(c.program.unwrap().name, "S7-Programm(1)");
        assert!(c.blocks.is_empty());
        let c = context(&sel(
            "p / S7 Program / Bausteine",
            &[
                "System Data",
                "OB1",
                "SFC20",
                "FB2",
                "VAT_1",
                "FC5",
                "DB9",
                "FC6",
            ],
        ));
        assert_eq!(
            c.program,
            Some(ProgramRef {
                name: "S7 Program".into(),
                parent: "p".into()
            })
        );
        assert_eq!(c.blocks, vec!["OB1", "FB2", "FC5", "DB9", "FC6"]);
        assert_eq!(
            c.describe(),
            "S7 Program / Bausteine: OB1, FB2, FC5, … (5 blocks)"
        );
        // blocks selected in a folder that is not Blocks are no blocks
        assert!(
            context(&sel("p / S7 Program / Sources", &["FC5"]))
                .blocks
                .is_empty()
        );
    }

    /// The table is selected in the program's list; in the Blocks folder an item so named is no table.
    #[test]
    fn symbol_table_selected() {
        let c = context(&sel(
            "p / SIMATIC 300(1) / CPU 315-2 DP / S7 Program",
            &["Symbols"],
        ));
        assert!(c.symbols && c.has_items());
        assert_eq!(c.describe(), "S7 Program: symbol table");
        assert_eq!(c.items_label(3), "symbol table");
        let c = context(&sel("p / S7 Program", &["Sources", "Symbole"]));
        assert!(c.symbols);
        assert!(!context(&sel("p / S7 Program", &["Blocks"])).symbols);
        assert!(!context(&sel("p / S7 Program / Blocks", &["Symbols"])).symbols);
        assert!(!context(&sel("p / S7 Program / Blocks", &["OB1"])).symbols);
    }

    #[test]
    fn layouts() {
        // the 32-bit LVITEMW of the Manager's list view: mask, iItem, iSubItem, state, stateMask, pszText, cchTextMax
        let b = layout::lvitem(false, 7, 0x1234_0040, 260);
        assert_eq!(
            &b[..28],
            &[
                1, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x40, 0, 0x34, 0x12, 4,
                1, 0, 0
            ]
        );
        let b = layout::lvitem(true, 7, 0x1_0000_0040, 260);
        assert_eq!(&b[24..32], &0x1_0000_0040u64.to_le_bytes());
        assert_eq!(&b[32..36], &260i32.to_le_bytes());
        // TVITEMW: mask, hItem, state, stateMask, pszText, cchTextMax
        let b = layout::tvitem(false, 0xABCD, 0x40, 260);
        assert_eq!(
            &b[..24],
            &[
                0x11, 0, 0, 0, 0xCD, 0xAB, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x40, 0, 0, 0, 4, 1, 0, 0
            ]
        );
        let b = layout::tvitem(true, 0xABCD, 0x40, 260);
        assert_eq!(&b[8..16], &0xABCDu64.to_le_bytes());
        assert_eq!(&b[24..32], &0x40u64.to_le_bytes());
        assert_eq!(&b[32..36], &260i32.to_le_bytes());
    }
}
