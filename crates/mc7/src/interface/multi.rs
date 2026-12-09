//! What the record of a multi-instance static embeds.

use super::{InitialValue, InstanceBlock, Section, TypeShape};
use std::collections::BTreeMap;

/// A multi-instance static: the block, and each entry its record embeds,
/// which are the block's formals and statics in record order (lift18 FB
/// 1798, `v1 : FB 1791` embeds five: IN x, k, OUT y, r, IN_OUT acc).
#[derive(Debug, Clone, PartialEq)]
pub struct MultiInstance {
    pub block: InstanceBlock,
    pub members: Vec<EmbeddedEntry>,
    /// The members that are multi-instances themselves, by member index
    /// (lift19h FB 1819, `n1 : FB 1813` embeds `w1 : FB 1810`).
    pub nested: BTreeMap<usize, MultiInstance>,
    /// The members' initial values, by member index: the embedded entries
    /// are marked like the block's own and their values follow the list
    /// with the others (lift19h FB 1818, `w : FB 1812` whose `cnt : INT
    /// := 5` is `05 0c`, value `05 00`).
    pub initial_values: BTreeMap<usize, InitialValue>,
}

/// An entry a multi-instance's record embeds: the section it is declared
/// in, read like a declaration's (lift18 FB 1792, `u1 : FB 1790` embeds
/// `05 01` IN a, `05 02` OUT q, `05 04` VAR st), and its type; no shape
/// for a multi-instance of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct EmbeddedEntry {
    pub section: Section,
    pub shape: Option<TypeShape>,
}
