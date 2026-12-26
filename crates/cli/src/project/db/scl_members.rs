//! The member an absolute DB access of lifted SCL hits. The lifter writes
//! an access by address as the code makes it (`DB15.DX[2, 1]`); a reader
//! of the code wants the member there, as the STL comment gives it
//! (`// DB15.ready`). The notes go after the line in what the tools show,
//! never into the lifted source (`project lift`), which compiles as it is.

use super::super::core::naming::Names;
use super::super::core::naming::lifted_name;
use super::db_layout::{Access, DbLayout, Overrun, Overruns};
use sclbench_lift::Expr;
use sclbench_mc7::Width;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

/// The names lifted SCL gives the DBs: `DB15`, and the layer's symbol of
/// one quoted, as [`super::code::program::Program`] gives the lifter.
pub(in crate::project) struct DbNames(BTreeMap<String, u16>);

impl DbNames {
    pub(in crate::project) fn of(names: &Names) -> Self {
        let quoted = names.globals().iter().filter_map(|(key, name)| {
            let db = key.strip_prefix("DB ")?.parse().ok()?;
            Some((format!("\"{name}\""), db))
        });
        DbNames(quoted.collect())
    }

    /// The DB the expression of an absolute access names: `DB15` or
    /// `"line_data"`; `None` for any other (a BLOCK_DB parameter).
    pub(in crate::project) fn db(&self, e: &Expr) -> Option<u16> {
        let Expr::Var(name) = e else {
            return None;
        };
        if let Some(&db) = self.0.get(name) {
            return Some(db);
        }
        let number = name.strip_prefix("DB")?;
        let db = number.parse().ok()?;
        (lifted_name(&format!("DB {db}")) == *name).then_some(db)
    }

    /// The names lifted SCL may write DB `db` as: `DB15`, and its symbol.
    pub(in crate::project) fn written(&self, db: u16) -> Vec<String> {
        let symbols = self.0.iter().filter(|&(_, &d)| d == db);
        std::iter::once(lifted_name(&format!("DB {db}")))
            .chain(symbols.map(|(name, _)| name.clone()))
            .collect()
    }
}

/// The access of an absolute access's constant subscripts: `[2, 1]` of a
/// DX is bit 2.1, `[4]` of a DW the word at 4. `None` for a subscript
/// that is no constant, or no address (a negative byte, a bit past 7).
pub(in crate::project) fn constant_access(width: Width, subscripts: &[Expr]) -> Option<Access> {
    let (byte, bit) = match (width, subscripts) {
        (Width::Bit, [Expr::Int(byte), Expr::Int(bit)]) => (*byte, u8::try_from(*bit).ok()?),
        (Width::Byte | Width::Word | Width::Dword, [Expr::Int(byte)]) => (*byte, 0),
        _ => return None,
    };
    let byte = usize::try_from(byte).ok()?;
    (bit <= 7).then_some(Access { width, byte, bit })
}

/// Notes on the absolute DB accesses of lifted code, by the layouts
/// `layout` gives, each DB's looked up once.
pub(in crate::project) struct MemberNotes<'a> {
    dbs: DbNames,
    layout: &'a dyn Fn(u16) -> Option<Rc<DbLayout>>,
    known: RefCell<BTreeMap<u16, Option<Rc<DbLayout>>>>,
    overruns: Overruns,
}

impl<'a> MemberNotes<'a> {
    pub(in crate::project) fn new(
        names: &Names,
        layout: &'a dyn Fn(u16) -> Option<Rc<DbLayout>>,
    ) -> Self {
        MemberNotes {
            dbs: DbNames::of(names),
            layout,
            known: RefCell::default(),
            overruns: Overruns::default(),
        }
    }

    /// What the STL comment would say of the access `e` makes: the member
    /// there, or why it is no one member. Nothing for another expression,
    /// an access by a computed address, or a DB without a known layout.
    pub(in crate::project) fn note(&self, e: &Expr) -> Option<String> {
        let Expr::Through {
            db,
            width,
            subscripts,
        } = e
        else {
            return None;
        };
        let db = self.dbs.db(db)?;
        let access = constant_access(*width, subscripts)?;
        let layout = self.layout(db)?;
        self.overruns.see(&layout, access);
        Some(layout.comment_at(access))
    }

    /// The accesses past a DB's end among those noted since the last call.
    pub(in crate::project) fn take_overruns(&self) -> Vec<Overrun> {
        self.overruns.take()
    }

    fn layout(&self, db: u16) -> Option<Rc<DbLayout>> {
        if let Some(known) = self.known.borrow().get(&db) {
            return known.clone();
        }
        let layout = (self.layout)(db);
        self.known.borrow_mut().insert(db, layout.clone());
        layout
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_constant_subscript_is_an_address() {
        let int = Expr::Int;
        let var = Expr::Var("i".into());
        // (width, subscripts, byte and bit)
        let cases = [
            (Width::Bit, vec![int(12), int(3)], Some((12, 3))),
            (Width::Word, vec![int(4)], Some((4, 0))),
            (Width::Dword, vec![int(0)], Some((0, 0))),
            (Width::Bit, vec![int(12), int(8)], None),
            (Width::Bit, vec![int(12)], None),
            (Width::Byte, vec![int(-1)], None),
            (Width::Word, vec![var], None),
        ];
        for (width, subscripts, want) in cases {
            let got = constant_access(width, &subscripts).map(|a| (a.byte, a.bit));
            assert_eq!(got, want, "{subscripts:?}");
        }
    }

    /// A lifted block's accesses: `DB15` is 2 bytes (one INT), `DB16` has
    /// no known layout.
    #[test]
    fn a_constant_access_past_the_end_is_noted_an_indexed_one_is_not() {
        use super::super::db_layout::tests::{layout, unnamed};
        let db = Rc::new(layout(&[5], &[0x11, 4, 1, 5, 4], 2, &unnamed()));
        let lookup = |n| (n == 15).then(|| db.clone());
        let notes = MemberNotes::new(&Names::default(), &lookup);
        let int = Expr::Int;
        let index = || Expr::Var("i".into());
        // (DB, width, subscripts, the address listed)
        let cases = [
            ("DB15", Width::Word, vec![int(0)], None),
            ("DB15", Width::Word, vec![int(2)], Some("DB15.DBW 2")),
            (
                "DB15",
                Width::Bit,
                vec![int(2), int(1)],
                Some("DB15.DBX 2.1"),
            ),
            ("DB15", Width::Word, vec![index()], None),
            ("DB15", Width::Bit, vec![index(), int(1)], None),
            ("DB16", Width::Word, vec![int(2)], None),
            ("blk", Width::Word, vec![int(2)], None),
        ];
        for (name, width, subscripts, want) in cases {
            let access = Expr::Through {
                db: Box::new(Expr::Var(name.into())),
                width,
                subscripts,
            };
            notes.note(&access);
            let got: Vec<String> = (notes.take_overruns().iter())
                .map(Overrun::address)
                .collect();
            assert_eq!(got, Vec::from_iter(want), "{access}");
        }
    }

    #[test]
    fn a_db_is_named_by_number_or_by_the_layers_symbol() {
        use sclbench_db::{NameRow, NameSource, NameStatus, VarRef};
        let row = NameRow {
            id: 1,
            var: VarRef {
                program: "00000001".into(),
                block: super::super::super::core::naming::SYMBOLS.into(),
                var: "DB 15".into(),
            },
            name: "line_data".into(),
            comment: String::new(),
            why: String::new(),
            source: NameSource::Agent,
            status: NameStatus::Accepted,
            at: String::new(),
            superseded_by: None,
            data_type: String::new(),
        };
        let names = Names::of_rows(&[row], "00000001", &[NameStatus::Accepted]);
        let dbs = DbNames::of(&names);
        let var = |name: &str| Expr::Var(name.into());
        // (expression, DB)
        let cases = [
            (var("DB15"), Some(15)),
            (var("\"line_data\""), Some(15)),
            (var("DB015"), None),
            (var("blk"), None),
            (Expr::Int(15), None),
        ];
        for (e, want) in cases {
            assert_eq!(dbs.db(&e), want, "{e}");
        }
    }
}
