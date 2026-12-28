use super::*;

pub(crate) use fake::{FC1, FC2, Fake, FakeSource, Tmp, disk, edit, o, outcomes, program, setup};

#[test]
fn states() {
    use State::*;
    let (a, b, c) = (Some("a"), Some("b"), Some("c"));
    assert_eq!(classify(a, a, a), Same);
    assert_eq!(classify(None, None, None), Same);
    assert_eq!(classify(a, a, b), Agreed);
    assert_eq!(classify(a, a, None), Agreed);
    assert_eq!(classify(a, b, a), Step7);
    assert_eq!(classify(a, None, a), Step7);
    assert_eq!(classify(None, a, None), Step7);
    assert_eq!(classify(b, a, a), Disk);
    assert_eq!(classify(None, a, a), Disk);
    assert_eq!(classify(a, None, None), Disk);
    assert_eq!(classify(b, c, a), Conflict);
    assert_eq!(classify(b, None, a), Conflict);
    assert_eq!(classify(a, b, None), Conflict);
}

mod conflicts;
mod fake;
mod keep;
mod library;
mod partial;
mod runs;
mod sclb;
mod sources;
pub(crate) mod stamps;
pub(crate) mod studio;
mod symbols;
mod take_sync;
mod texts;
mod writes;
