//! The order phases of a build: the inputs in the order they compile, each
//! cycle broken by the stub of an FB of it where one can be, and at the end
//! `order.txt` and the symbol table.

use super::order::{
    Broken, Cycle, Input, Stub, break_cycles, compile_order, grouped, named_blocks, reached,
};
use super::{Built, Given, ORDER, SDF, Tables, order_text, stub_source, wrap};
use crate::project::view::ProgramView;
use std::collections::{BTreeMap, BTreeSet};

/// The order with its cycles broken by stubs, and the stubs, by FB.
pub(super) struct Stubbed {
    broken: Broken,
    stubs: BTreeMap<String, Stub>,
}

impl Built {
    /// The compile order of the inputs, with the stub of an FB of each cycle
    /// written for the cycles a stub breaks.
    pub(super) fn stubbed_order(&mut self, given: &Given<'_>, tables: &Tables) -> Stubbed {
        let (program, edits) = (given.program, given.edits);
        let inputs = &tables.inputs;
        let (order, cycles) = compile_order(inputs);
        // a copy needs nothing before it: only a source listed before a block it
        // names may not compile
        let compiled = |block: &str| inputs.iter().any(|i| i.block == block && i.file.is_some());
        let cycles: Vec<Cycle> = cycles.into_iter().filter(|c| compiled(&c.block)).collect();
        let fb_of = |db: &str| {
            let fb = program.instance_fb(db.strip_prefix("DB")?.parse().ok()?)?;
            Some(format!("FB{fb}"))
        };
        let stubs: BTreeMap<String, Stub> = (cycles.iter())
            .filter_map(|c| match c.names.starts_with("DB") {
                true => fb_of(&c.names),
                false => Some(c.names.clone()),
            })
            .filter_map(|fb| {
                let lifted = given.lifted.get(&fb)?;
                let text = match (self.edited.contains_key(&fb), edits.get(&fb)) {
                    (true, Some(edit)) => self.edited_stub(edit, lifted),
                    _ => stub_source(lifted),
                };
                let stub = Stub {
                    file: format!("{}_decl.scl", tables.stems.get(&fb)?),
                    needs: named_blocks(&text, given.symbols),
                    block: fb.clone(),
                };
                self.files.insert(stub.file.clone(), wrap::crlf(&text));
                Some((fb, stub))
            })
            .collect();
        let broken = break_cycles(&order, cycles, &stubs, fb_of);
        Stubbed { broken, stubs }
    }

    /// The order of [`Built::stubbed_order`], without the sources of put-back
    /// DBs no order compiles.
    pub(super) fn settled_order(&mut self, given: &Given<'_>, tables: &mut Tables) -> Stubbed {
        let stubbed = self.stubbed_order(given, tables);
        let stay = self.uncompilable_put_backs(given.program, &tables.inputs, &stubbed.broken.left);
        if stay.is_empty() {
            return stubbed;
        }
        for stub in stubbed.stubs.values() {
            self.files.remove(&stub.file);
        }
        self.stay_copies(&stay, tables);
        self.stubbed_order(given, tables)
    }

    /// The put-back DBs to copy from the start, for the cycles `left` that no
    /// stub breaks:
    /// - an instance DB listed before its own FB, which would compile against
    ///   the FB's old interface (import of an upload: "Variable STAT2205 is
    ///   not declared");
    /// - a DB on the way round such a cycle: as a source it puts blocks before
    ///   ones they declare (the same import: an FB before the FB of its
    ///   multi-instance, whose old layout it kept, and stamp conflicts). One
    ///   an SCL source names keeps its source, as SCL reaches its members only
    ///   with the declaration.
    ///
    /// The DB of a regenerated FB is not among them: its copy no longer
    /// matches the FB.
    pub(super) fn uncompilable_put_backs(
        &self,
        program: &ProgramView,
        inputs: &[Input],
        left: &[Cycle],
    ) -> BTreeSet<String> {
        let own_fb = |db: &str| {
            let fb = program.instance_fb(db.strip_prefix("DB")?.parse().ok()?)?;
            Some(format!("FB{fb}"))
        };
        let scl_names = |db: &str| {
            (inputs.iter())
                .filter(|i| i.file.as_ref().is_some_and(|f| f.ends_with(".scl")))
                .any(|i| i.needs.contains(db))
        };
        let on_a_cycle = |db: &str| {
            let after = reached(inputs, db);
            (left.iter())
                .any(|c| after.contains(&c.block) && reached(inputs, &c.block).contains(db))
        };
        (self.put_back.iter())
            .filter(|db| {
                let fb = own_fb(db);
                if fb.as_ref().is_some_and(|fb| self.regenerated.contains(fb)) {
                    return false;
                }
                let before_its_fb =
                    (left.iter()).any(|c| c.block == **db && fb.as_ref() == Some(&c.names));
                before_its_fb || (!scl_names(db) && on_a_cycle(db))
            })
            .cloned()
            .collect()
    }

    /// Takes the sources of `blocks` out again: their originals, put back in
    /// the end anyway, are copied from the start, and a copy needs nothing
    /// before it.
    pub(super) fn stay_copies(&mut self, blocks: &BTreeSet<String>, tables: &mut Tables) {
        for input in (tables.inputs.iter_mut()).filter(|i| blocks.contains(&i.block)) {
            let Some(file) = input.file.take() else {
                continue;
            };
            input.needs.clear();
            self.files.remove(&file);
            self.put_back.remove(&input.block);
            self.sources -= 1;
            self.copied += 1;
        }
    }

    /// The order as written: a stub no cycle took dropped, the inputs of one
    /// kind kept together; `order.txt` and `Symbols.sdf` among the files.
    pub(super) fn written_order(&mut self, given: &Given<'_>, stubbed: Stubbed) {
        let Stubbed { broken, stubs } = stubbed;
        // a stub no cycle took is not written
        for stub in stubs.values() {
            if !broken
                .order
                .iter()
                .any(|i| i.file.as_ref() == Some(&stub.file))
            {
                self.files.remove(&stub.file);
            }
        }
        let regenerated = &self.regenerated;
        let order = grouped(broken.order, |input: &Input| {
            match regenerated.contains(&input.block) {
                true => Some("awl".to_owned()),
                false => (input.file.as_deref())
                    .and_then(|file| file.rsplit_once('.'))
                    .map(|(_, ext)| ext.to_ascii_lowercase()),
            }
        });
        self.files.insert(
            ORDER.to_owned(),
            order_text(
                &order,
                &self.regenerated,
                &self.put_back,
                &self.library,
                &self.drops,
                |_| true,
            ),
        );
        self.files.insert(SDF.to_owned(), given.program.sdf());
        self.stubs = broken.broken;
        self.cycles = broken.left;
        self.order = order;
    }
}
