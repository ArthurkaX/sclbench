//! STEP 7's positional numbering of declarations (`STAT3`, `IN0`): every
//! entry of a record takes the next number, the members of a STRUCT after the
//! STRUCT itself. The members of a multi-instance are numbered from 0 inside
//! it while the outer sequence runs on through them (an upload prints
//! `STAT16.IN0` for the instance after a 15-member one).

/// The running number of one record and the number the current multi-instance
/// started at.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Ordinal {
    /// The absolute number of the next entry.
    next: usize,
    base: usize,
}

/// What [`Ordinal::enter_instance`] replaced, to restore on the way out.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OuterBase(usize);

impl Ordinal {
    pub(crate) fn starting_at(next: usize) -> Self {
        Self { next, base: 0 }
    }

    pub(crate) fn next(&self) -> usize {
        self.next
    }

    /// Replaces the number of the next entry, returning the one before.
    pub(crate) fn replace(&mut self, next: usize) -> usize {
        let previous = self.next;
        if previous != next {
            self.next = next;
        }
        previous
    }

    pub(crate) fn advance(&mut self, by: usize) -> usize {
        let current = self.next;
        self.next += by;
        current
    }

    /// The number the next entry shows: relative to the innermost instance.
    pub(crate) fn shown(&self) -> usize {
        self.next - self.base
    }

    /// Gives the next entry its shown number and moves on by one.
    pub(crate) fn take(&mut self) -> usize {
        let shown = self.shown();
        self.next += 1;
        shown
    }

    /// The members of an instance start counting from 0 here.
    pub(crate) fn enter_instance(&mut self) -> OuterBase {
        OuterBase(std::mem::replace(&mut self.base, self.next))
    }

    pub(crate) fn leave_instance(&mut self, outer: OuterBase) {
        self.base = outer.0;
    }
}

/// The interface stamps of the FBs of a project, by number: what decides
/// whether the members of an instance nested in another instance restart
/// their count at 0 (STEP 7 takes them from the inner FB's own interface) or
/// go on with the containing interface's count (the stored STRUCT is kept).
/// The stored STRUCT is kept when the inner FB is missing, is the container,
/// or its stamp is later than the container's (oracle upg6: inner FB absent,
/// upg8: inner rebuilt after its container: `STAT39.STAT29.IN30`; the upload
/// and upg9-13, inner not later: `IN0`; two DBs of a real upload).
#[derive(Debug, Clone, Default)]
pub struct InstanceStamps {
    fbs: std::collections::BTreeMap<u16, (u16, u32)>,
}

impl InstanceStamps {
    /// `key` is [`crate::InterfaceStamp::order_key`].
    pub fn insert(&mut self, fb: u16, key: (u16, u32)) {
        self.fbs.insert(fb, key);
    }

    /// Whether the members of FB `inner`, nested in an instance of FB
    /// `container`, are numbered from 0.
    pub(crate) fn restarts(&self, container: u16, inner: u16) -> bool {
        if container == inner {
            return false;
        }
        match (self.fbs.get(&inner), self.fbs.get(&container)) {
            (Some(inner), Some(container)) => inner <= container,
            (None, _) => false,
            // The container's stamp unknown: nothing to compare, as before.
            (Some(_), None) => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_instance_counts_from_zero_and_the_outer_sequence_runs_on() {
        let mut ordinal = Ordinal::starting_at(15);
        assert_eq!(ordinal.take(), 15);
        let outer = ordinal.enter_instance();
        assert_eq!([ordinal.take(), ordinal.take()], [0, 1]);
        ordinal.leave_instance(outer);
        assert_eq!(ordinal.take(), 18);
    }

    /// Synthetic stamps: milliseconds (4 bytes) then days (2 bytes), big-endian.
    #[test]
    fn a_nested_instance_restarts_unless_missing_or_newer_than_its_container() {
        let stamp = |days: u16, ms: u32| (days, ms);
        let mut stamps = InstanceStamps::default();
        stamps.insert(10, stamp(100, 5));
        stamps.insert(11, stamp(100, 5)); // equal: restarts
        stamps.insert(12, stamp(99, 900)); // older day: restarts
        stamps.insert(13, stamp(101, 0)); // newer day: goes on
        stamps.insert(14, stamp(100, 6)); // same day, later: goes on
        let rows = [
            (10, 11, true),
            (10, 12, true),
            (10, 13, false),
            (10, 14, false),
            (10, 99, false), // missing inner
            (10, 10, false), // the container itself
            (99, 11, true),  // container's stamp unknown
        ];
        for (container, inner, restarts) in rows {
            assert_eq!(
                stamps.restarts(container, inner),
                restarts,
                "{container} {inner}"
            );
        }
    }
}
