//! The first slice end to end on our own probes: SCL sources compiled with
//! the S0 options, lifted back to the same text. The interface comes as the
//! CLI builds it: the record and the block's declaration text.

mod families;
mod probes;

use crate::{DataMember, Program, Reason, Unsupported, lift_fb, lift_fc};
use sclbench_mc7::{
    BlockKind, DbOrigin, DeclaredName, InstanceAccess, Interface, db_contents, db_origin,
    decode_machine,
};

#[derive(Clone)]
struct Case {
    number: u16,
    code: &'static str,
    ssb: &'static str,
    declarations: &'static str,
    source: &'static str,
}

/// A DB of an oracle run: its record, which names the FB of an instance DB.
struct DbCase {
    number: u16,
    ssb: &'static str,
    /// The stored values (MC5CODE).
    image: &'static str,
    /// A global DB's declared paths, one per stored value; empty for an
    /// instance DB, and for a global DB uploaded without its declaration
    /// text, whose members keep the positional paths the cli gives them
    /// (`STAT8[0].STAT9`, docs/DESIGN.md, Recovery).
    names: &'static [&'static str],
}

/// The blocks a lifted block of the tables calls or instantiates.
#[derive(Default)]
struct Blocks<'a> {
    fcs: &'a [Case],
    fbs: &'a [Case],
    sfcs: &'a [Case],
    sfbs: &'a [Case],
    dbs: &'a [DbCase],
}

impl Program for Blocks<'_> {
    fn interface(&self, kind: BlockKind, number: u16) -> Option<Interface> {
        let cases = match kind {
            BlockKind::Fc => self.fcs,
            BlockKind::Fb => self.fbs,
            BlockKind::Sfc => self.sfcs,
            BlockKind::Sfb => self.sfbs,
            _ => return None,
        };
        cases
            .iter()
            .find(|case| case.number == number)
            .map(|case| interface(case.ssb, case.declarations))
    }

    fn instance_fb(&self, db: u16) -> Option<u16> {
        let case = self.dbs.iter().find(|case| case.number == db)?;
        match db_origin(&bytes(case.ssb))? {
            DbOrigin::Fb(number) => Some(number),
            DbOrigin::Global | DbOrigin::Udt(_) | DbOrigin::Sfb(_) => None,
        }
    }

    fn instance_sfb(&self, db: u16) -> Option<u16> {
        let case = self.dbs.iter().find(|case| case.number == db)?;
        match db_origin(&bytes(case.ssb))? {
            DbOrigin::Sfb(number) => Some(number),
            DbOrigin::Global | DbOrigin::Udt(_) | DbOrigin::Fb(_) => None,
        }
    }

    fn data_block(&self, db: u16) -> Option<std::sync::Arc<[DataMember]>> {
        let case = self.dbs.iter().find(|case| case.number == db)?;
        let ssb = bytes(case.ssb);
        if !db_origin(&ssb)?.is_global() {
            return None;
        }
        let mut contents = db_contents(&ssb, &bytes(case.image));
        let named =
            case.names.is_empty() || contents.name(DeclaredName::paths(case.names.iter().copied()));
        named.then(|| DataMember::of_db(contents.members).into())
    }
}

fn bytes(hex: &str) -> Vec<u8> {
    hex.split_whitespace()
        .map(|byte| u8::from_str_radix(byte, 16).unwrap())
        .collect()
}

fn interface(ssb: &str, declarations: &str) -> Interface {
    let mut iface = Interface::from_ssbpart(&bytes(ssb));
    iface.apply_declaration_text(declarations);
    iface
}

/// Every case lifts, with `blocks` beside it, to its source.
fn check_with<'c>(cases: impl IntoIterator<Item = &'c Case>, blocks: &Blocks) {
    verdict(
        cases
            .into_iter()
            .map(|case| (case, lift_with(case, case.code, blocks))),
    );
}

/// Panics with every case whose lifted text is not its source, not only
/// the first: a rule change usually moves several rows of a family at
/// once, and the whole set shows which of them share the cause.
fn verdict<'c>(results: impl IntoIterator<Item = (&'c Case, Result<String, Unsupported>)>) {
    let mut failures = Vec::new();
    let mut total = 0;
    for (case, lifted) in results {
        total += 1;
        match lifted {
            Ok(text) if text == case.source => {}
            Ok(text) => failures.push(mismatch(case, &text)),
            Err(error) => failures.push(format!("block {}: {error}", case.number)),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {total} cases differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// The first line where `text` leaves the case's source, with both texts.
fn mismatch(case: &Case, text: &str) -> String {
    let line = text
        .lines()
        .zip(case.source.lines())
        .position(|(got, want)| got != want)
        .unwrap_or_else(|| text.lines().count().min(case.source.lines().count()));
    format!(
        "block {} differs at line {}: got {:?}, want {:?}\n--- got\n{text}--- want\n{}",
        case.number,
        line + 1,
        text.lines().nth(line),
        case.source.lines().nth(line),
        case.source
    )
}

fn lift(number: u16, code: &str, ssb: &str, declarations: &str) -> Result<String, Unsupported> {
    lift_calling(number, code, ssb, declarations, &[])
}

/// FC `number`, whose calls go to the FCs of `others`.
fn lift_calling(
    number: u16,
    code: &str,
    ssb: &str,
    declarations: &str,
    others: &[Case],
) -> Result<String, Unsupported> {
    let iface = interface(ssb, declarations);
    let machine = decode_machine(&bytes(code), &iface, None);
    let blocks = Blocks {
        fcs: others,
        ..Blocks::default()
    };
    lift_fc(number, &machine, &iface, &blocks).map(|function| function.to_string())
}

/// The FB of `case` with `code`, whose calls go to the FCs of `fcs` and
/// whose multi-instances are of the FBs of `fbs`.
fn lift_fb_calling(
    case: &Case,
    code: &str,
    fcs: &[Case],
    fbs: &[Case],
) -> Result<String, Unsupported> {
    let blocks = Blocks {
        fcs,
        fbs,
        ..Blocks::default()
    };
    lift_with(case, code, &blocks)
}

/// The FC or FB of `case` with `code`, its callees and DBs in `blocks`.
fn lift_with(case: &Case, code: &str, blocks: &Blocks) -> Result<String, Unsupported> {
    lift_labeled_with(case, code, &[], blocks)
}

/// The block of `case` with the label names its network table stores, by
/// target offset: the tests decode without the network table.
fn lift_labeled(case: &Case, labels: &[(usize, &str)]) -> Result<String, Unsupported> {
    lift_labeled_with(case, case.code, labels, &Blocks::default())
}

fn lift_labeled_with(
    case: &Case,
    code: &str,
    labels: &[(usize, &str)],
    blocks: &Blocks,
) -> Result<String, Unsupported> {
    // The options' pragma, when there is one, comes before the header.
    let header = case.source.lines().find(|line| !line.starts_with('{'));
    let is_fb = header.is_some_and(|line| line.starts_with("FUNCTION_BLOCK"));
    let mut iface = interface(case.ssb, case.declarations);
    if is_fb {
        // The project loader supplies the FB default when its record omits
        // the instance access mode; test fixtures use only the SSB bytes.
        iface.instance_access = Some(InstanceAccess::Ar2Relative);
    }
    let mut machine = decode_machine(&bytes(code), &iface, None);
    if !labels.is_empty() {
        machine.labels = labels
            .iter()
            .map(|(offset, name)| (*offset, name.to_string()))
            .collect();
    }
    let entry = if is_fb { lift_fb } else { lift_fc };
    entry(case.number, &machine, &iface, blocks).map(|block| block.to_string())
}

/// The block of `case` lifted with `change` made to its code without the
/// options' checks: a rule's word taken back, to see what the lifter makes
/// of the code without it.
fn lift_changed(
    case: &Case,
    change: impl FnOnce(&mut crate::checks::Stripped<'_>),
) -> Result<String, Unsupported> {
    let header = case.source.lines().find(|line| !line.starts_with('{'));
    let is_fb = header.is_some_and(|line| line.starts_with("FUNCTION_BLOCK"));
    let mut iface = interface(case.ssb, case.declarations);
    let block = if is_fb {
        iface.instance_access = Some(InstanceAccess::Ar2Relative);
        crate::frame::BlockType::Fb
    } else {
        crate::frame::BlockType::Fc
    };
    let machine = decode_machine(&bytes(case.code), &iface, None);
    let mut stripped = crate::checks::strip(&machine, &iface);
    change(&mut stripped);
    let blocks = Blocks::default();
    crate::lift_stripped(
        block,
        case.number,
        &machine,
        &iface,
        &blocks,
        stripped,
        false,
    )
    .map(|block| block.to_string())
}

fn check_fbs(cases: &[Case], callees: &[Case]) {
    check(callees);
    verdict(
        cases
            .iter()
            .map(|case| (case, lift_fb_calling(case, case.code, callees, &[]))),
    );
}

fn check(cases: &[Case]) {
    verdict(cases.iter().map(|case| {
        let lifted = lift_calling(case.number, case.code, case.ssb, case.declarations, cases);
        (case, lifted)
    }));
}

/// BOOL code outside the modelled state word. The interface is FC 1773's
/// (IN a..d: BOOL, OUT r: BOOL); the words are its own: `A #a` (FB 80 00
/// 02), `A #b` (FB 80 00 04), bare `O` (FB 00), `O(` (BB 00), `)` (BF 00),
/// `= #r` (FB 92 00 0A), and FC 1752's `NOT` (68 2D).
#[test]
fn refuses_logic_it_does_not_model() {
    const PROLOGUE: &str = "68 1d 68 2c 41 61 00 00";
    const EPILOGUE: &str = "fb 92 00 0a 00 61 00 00 68 2c 65 00";
    let template = probes::BOOL
        .iter()
        .find(|case| case.number == 1773)
        .expect("FC 1773 is in the table");
    let cases = [
        // `A #a; O; NOT`: NOT with the OR bit set.
        ("fb 80 00 02 fb 00 68 2d", 14),
        // `A #a; = #r; O(; A #b; )`: the bracket ORs into an RLO that is
        // neither a chain nor FALSE.
        ("fb 80 00 02 fb 92 00 0a bb 00 fb 80 00 04 bf 00", 22),
    ];
    for (body, offset) in cases {
        let code = format!("{PROLOGUE} {body} {EPILOGUE}");
        let error = lift(1773, &code, template.ssb, template.declarations).expect_err(body);
        assert_eq!(error.reason, Reason::LogicChain, "{body}");
        assert_eq!(error.offset, Some(offset), "{body}");
    }
}

/// Code the lifter must refuse, with the reason and the offending byte.
/// The interface is FC 1720's (IN a: INT, RET_VAL INT); the words are the
/// slice's own: `SET; SAVE; = L 0.1` (68 1D 68 2C 41 61 00 00), `L #a`
/// (FB C2 00 02), `T #a` (FB C6 00 02), `T #RET_VAL` (FB C6 00 04), `L 0`
/// (30 03 00 00), `>I` (21 20), `TAK` (70 02), `JU` (70 0B), `SAVE`.
#[test]
fn refuses_what_it_does_not_understand() {
    const PROLOGUE: &str = "68 1d 68 2c 41 61 00 00";
    let cases = [
        // `L #a; L 0; T #a; TAK; T #RET_VAL`: the old `a` is gone.
        (
            "fb c2 00 02 30 03 00 00 fb c6 00 02 70 02 fb c6 00 04 68 2c",
            Reason::StaleValue,
            22,
        ),
        // `L #a; L 0; >I; SAVE`: BR is the comparison, as an ENO assignment.
        ("fb c2 00 02 30 03 00 00 21 20 68 2c", Reason::Eno, 18),
        // `JU x; head: L #a; x: T #a; JU head`: a jump from outside into
        // the middle of a loop.
        (
            "70 0b 00 04 fb c2 00 02 fb c6 00 02 70 0b ff fc",
            Reason::LoopEntry,
            16,
        ),
        // `L #a; JU +1 word`: lands inside its own encoding.
        ("fb c2 00 02 70 0b 00 01", Reason::JumpTarget, 12),
    ];
    for (body, reason, offset) in cases {
        let code = format!("{PROLOGUE} {body}");
        let declarations =
            "VAR_INPUT\n a : INT ;\nEND_VAR\nVAR_OUTPUT\n RET_VAL : INT ;\nEND_VAR\n";
        let error = lift(
            1720,
            &code,
            "01 00 00 04 00 00 00 05 01 05 06 00",
            declarations,
        )
        .expect_err(body);
        assert_eq!(error.reason, reason, "{body}");
        assert_eq!(error.offset, Some(offset), "{body}");
    }
}

/// Numeric code whose types do not fit. The interface is FC 1810's (IN x,
/// y: REAL, i: INT, a: DINT; OUT f: REAL, r: DINT, q: INT, z: BOOL); the
/// words are lift5's own: `L #x` (FB C3 00 02), `L #i` (FB C2 00 06), `L
/// #a` (FB C3 00 08), `+R` (60 0F), `DTR` (68 06), `T #r` (FB C7 00 0C),
/// `L 2.5` (38 01 40 20 00 00) with the bits of a NaN instead.
#[test]
fn refuses_numbers_of_the_wrong_type() {
    const PROLOGUE: &str = "68 1d 68 2c 41 61 00 00";
    const EPILOGUE: &str = "68 2c 65 00";
    let template = probes::NUM
        .iter()
        .find(|case| case.number == 1810)
        .expect("FC 1810 is in the table");
    let cases = [
        // `L #a; L #a; +R`: REAL addition of DINTs.
        ("fb c3 00 08 fb c3 00 08 60 0f", Reason::Mixed, 16),
        // `L #i; DTR`: DINT_TO_REAL of an INT.
        ("fb c2 00 06 68 06", Reason::Mixed, 12),
        // `L NaN`: no SCL literal.
        (
            "38 01 7f c0 00 00",
            Reason::Instruction {
                text: "L NAN".into(),
            },
            8,
        ),
    ];
    for (body, reason, offset) in cases {
        let code = format!("{PROLOGUE} {body} {EPILOGUE}");
        let error = lift(1810, &code, template.ssb, template.declarations).expect_err(body);
        assert_eq!(error.reason, reason, "{body}");
        assert_eq!(error.offset, Some(offset), "{body}");
    }
    // `L #x; T #r`: a REAL into a DINT goes through the DWORD of its
    // width, as lift94 FC 3009's DINT into a REAL does the other way.
    let code = format!("{PROLOGUE} fb c3 00 02 fb c7 00 0c {EPILOGUE}");
    let source = lift(1810, &code, template.ssb, template.declarations).expect("lifted");
    assert!(
        source.contains("r := DWORD_TO_DINT(REAL_TO_DWORD(x));"),
        "{source}"
    );
}

/// Calls the lifter must refuse. The caller's interface and code are
/// lift10's: FC 1932 (`r := FC1930(x := n, y := m)`: `L #n; T LW 12; L #m;
/// T LW 14; UC FC 1930 {P#L 12.0, P#L 14.0, P#L 16.0}; L LW 16; T #r`) and
/// FC 1934 (FC 1931's outputs copied out by `A L 10.4; = #z; L LW 14; T
/// #r`), with words left out or moved.
#[test]
fn refuses_calls_it_does_not_understand() {
    const STAGE: &str = "68 1d 68 2c 41 62 00 0a fb c2 00 02 7e 66 00 0c fb c2 00 04 7e 66 00 0e \
                         fb 70 07 8a 70 0b 00 08 87 00 00 60 87 00 00 70 87 00 00 80";
    const EPILOGUE: &str = "00 62 00 0a 68 2c 65 00";
    let case = |number: u16| {
        probes::CALL
            .iter()
            .find(|case| case.number == number)
            .expect("the caller is in the table")
    };
    let fc1932 = case(1932);
    let cases = [
        // The result is never used: refused at the block's last step, the
        // `SAVE` before the final `BE`.
        (String::new(), Reason::CallOrder, 48),
        // `L #n; T #r` runs between the call and the use of its result.
        (
            "fb c2 00 02 fb c6 00 0c 7e 62 00 10 fb c6 00 0c".to_owned(),
            Reason::CallOrder,
            48,
        ),
    ];
    for (body, reason, offset) in cases {
        let code = format!("{STAGE} {body} {EPILOGUE}");
        let error = lift_calling(1932, &code, fc1932.ssb, fc1932.declarations, probes::CALL)
            .expect_err(&body);
        assert_eq!(error.reason, reason, "{body}");
        assert_eq!(error.offset, Some(offset), "{body}");
    }

    // Without FC 1930's interface the call is not lifted.
    let error = lift(1932, fc1932.code, fc1932.ssb, fc1932.declarations).expect_err("no callee");
    assert_eq!(error.reason, Reason::Callee { block: 1930 });
    assert_eq!(error.offset, Some(24));

    // FC 1934 without `L LW 14; T #r`: output `o` is never copied out
    // when `T #q` makes the next statement.
    let fc1934 = case(1934);
    let code = fc1934.code.replace("7e 62 00 0e fb c6 00 0c ", "");
    let error = lift_calling(1934, &code, fc1934.ssb, fc1934.declarations, probes::CALL)
        .expect_err("output not copied");
    assert_eq!(error.reason, Reason::CallOutput);
    assert_eq!(error.offset, Some(74));
}

/// A call of an FC with formals whose argument folds to a constant but holds
/// an element at a variable index (`FC(a := 0 MOD arr[i])`), compiled with
/// Scl_MonitorArrayLimits and no debug info: the list header is `70 0B 00
/// 02`, the empty list, and the five descriptors follow it (oracle lmod1204b;
/// lift653 FC1651 and FC1659 were refused as CallParameter, which hid the
/// header as the cause).
#[test]
fn refuses_a_call_list_the_compiler_left_empty() {
    let blocks = Blocks {
        fcs: probes::CALL_EMPTY_LIST_CALLEES,
        ..Blocks::default()
    };
    for case in probes::CALL_EMPTY_LIST {
        // The DINT callee is FC 38001: its caller's source says so.
        let callee = if case.source.contains("FC38001(") {
            38001
        } else {
            38000
        };
        let error = lift_with(case, case.code, &blocks).expect_err("empty list header");
        assert_eq!(
            error.reason,
            Reason::CallListEmpty { block: callee },
            "FC{}",
            case.number
        );
    }
}

/// Arrays the lifter accepts and refuses: FC 1985 copies a whole array with `b :=
/// a` (double-word copies through the scratch area), and FC 1972 with
/// another stride than its element's.
#[test]
fn refuses_arrays_it_does_not_understand() {
    let case = |number: u16| {
        probes::ARRAY_REFUSED
            .iter()
            .chain(probes::ARRAY)
            .find(|case| case.number == number)
            .expect("the probe is in the table")
    };
    let fc1985 = case(1985);
    assert!(lift(1985, fc1985.code, fc1985.ssb, fc1985.declarations).is_ok());

    // `L L#16` (38 03 00 00 00 10) before `*D` made 32: the pointer is
    // no element of `ARRAY OF INT`, only a chunk of an element of a view
    // over it, which no whole copy takes.
    let fc1972 = case(1972);
    let code = fc1972
        .code
        .replace("38 03 00 00 00 10", "38 03 00 00 00 20");
    assert_ne!(code, fc1972.code);
    let error = lift(1972, &code, fc1972.ssb, fc1972.declarations).expect_err("stride");
    assert_eq!(error.reason, Reason::Mixed);
}

/// FBs the lifter must refuse: FB 1704's record claiming one byte of
/// initial values more than it holds; FB 1712 with AR2 saved and restored
/// through different double words.
#[test]
fn refuses_fbs_it_does_not_understand() {
    let fb1704 = probes::FB
        .iter()
        .find(|case| case.number == 1704)
        .expect("the probe is in the table");
    let ssb = fb1704.ssb.replacen("0c 00 07 00", "0c 00 08 00", 1);
    assert_ne!(ssb, fb1704.ssb);
    let iface = interface(&ssb, fb1704.declarations);
    let machine = decode_machine(&bytes(fb1704.code), &iface, None);
    let error = lift_fb(1704, &machine, &iface, &Blocks::default()).expect_err("initial values");
    assert_eq!(error.reason, Reason::InitialValues);

    let fb1712 = probes::FB
        .iter()
        .find(|case| case.number == 1712)
        .expect("the probe is in the table");
    // `TAR2 LD 4` is fe 6f 00 04, `LAR2 LD 4` fe 6b 00 04: AR2 saved or
    // restored through LD 12 instead is no call the compiler writes.
    for (from, to) in [
        ("fe 6f 00 04", "fe 6f 00 0c"),
        ("fe 6b 00 04", "fe 6b 00 0c"),
    ] {
        let code = fb1712.code.replacen(from, to, 1);
        assert_ne!(code, fb1712.code);
        let error = lift_fb_calling(fb1712, &code, probes::FB_CALLEES, &[]).expect_err("AR2");
        assert_eq!(error.reason, Reason::Ar2Save, "{from} -> {to}");
    }
}

/// Multi-instance calls that are not what the compiler writes: FB 1792 of
/// lift18 calls `u1 : FB 1790` at DI 4 with `+AR2 P#4.0` (fe 0a 00 20),
/// `UC FB 1790` (fb 72 06 fe) and `+AR2 P#8188.0` (fe 0a ff e0); its record
/// embeds FB 1790's IN a, OUT q and VAR st as `05 01 05 02 05 04`.
#[test]
fn refuses_instance_calls_it_does_not_understand() {
    let fb1792 = probes::MULTI
        .iter()
        .find(|case| case.number == 1792)
        .expect("the probe is in the table");
    let lifted = |code: &str, fbs: &[Case]| {
        assert_ne!(code, fb1792.code);
        lift_fb_calling(fb1792, code, &[], fbs).expect_err("refused")
    };
    // AR2 not moved back where it was.
    let code = fb1792.code.replacen("fe 0a ff e0", "fe 0a ff e8", 1);
    assert_eq!(lifted(&code, probes::MULTI_CALLEES).reason, Reason::Ar2Save);
    // Moved to DI 5, where no instance of FB 1790 starts.
    let code = fb1792
        .code
        .replacen("fe 0a 00 20", "fe 0a 00 28", 1)
        .replacen("fe 0a ff e0", "fe 0a ff d8", 1);
    assert_eq!(
        lifted(&code, probes::MULTI_CALLEES).reason,
        Reason::InstanceCall { block: 1790 }
    );
    // The project without FB 1790.
    let error = lift_fb_calling(fb1792, fb1792.code, &[], &[]).expect_err("no callee");
    assert_eq!(error.reason, Reason::Callee { block: 1790 });
    // `u1` embedding OUT a and IN q, where FB 1790 declares IN a and OUT q.
    let ssb = fb1792
        .ssb
        .replacen("05 01 05 02 05 04", "05 02 05 01 05 04", 1);
    assert_ne!(ssb, fb1792.ssb);
    let swapped = Case {
        ssb: ssb.leak(),
        ..*fb1792
    };
    let error = lift_fb_calling(&swapped, fb1792.code, &[], probes::MULTI_CALLEES)
        .expect_err("sections differ");
    assert_eq!(
        error.reason,
        Reason::DeclarationType {
            name: "u1".to_string()
        }
    );
}

/// Accesses to global data DBs that are not what the compiler writes, from
/// lift23 FC 2070 (`L DB2070.DBW 0`: `OPN DB 2070` fb 78 08 16, `L DBW 0`
/// 7e 42 00 00), FC 2078 (`OPN DI 2071` fb 79 08 17) and FC 2082, which
/// opens DB 2070 again after the IF.
#[test]
fn refuses_data_dbs_it_does_not_understand() {
    let probe = |number| {
        probes::DATA
            .iter()
            .find(|case| case.number == number)
            .expect("the probe is in the table")
    };
    let all = Blocks {
        dbs: probes::DATA_DBS,
        ..Blocks::default()
    };
    let refused = |case: &Case, code: &str, blocks: &Blocks| {
        lift_with(case, code, blocks).expect_err("refused").reason
    };
    // A DB the program does not have, or a word no member of the DB holds
    // (DBW 20), is an absolute access: `L DB3070.DBW 6` is `DB3070.DW[6]`
    // (lift98 FC 3070).
    let fc2070 = probe(2070);
    let none = Blocks::default();
    let lifted = lift_with(fc2070, fc2070.code, &none).expect("lifted");
    assert!(
        lifted.contains("r := WORD_TO_INT(DB2070.DW[0]);"),
        "{lifted}"
    );
    let code = fc2070.code.replacen("7e 42 00 00", "7e 42 00 14", 1);
    let lifted = lift_with(fc2070, &code, &all).expect("lifted");
    assert!(
        lifted.contains("r := WORD_TO_INT(DB2070.DW[20]);"),
        "{lifted}"
    );
    // The DI register is not open at `T DIW 0`.
    let fc2078 = probe(2078);
    let code = fc2078.code.replacen("fb 79 08 17 ", "", 1);
    assert_eq!(refused(fc2078, &code, &all), Reason::OpenDb);
    // After the join the DB register is not known.
    let fc2082 = probe(2082);
    let code = fc2082
        .code
        .replacen("fb 78 08 16 7e 42 00 0e", "7e 42 00 0e", 1);
    assert_eq!(refused(fc2082, &code, &all), Reason::OpenDb);
}

/// Calls of instance DBs and accesses to them that are not what the
/// compiler writes, from lift20 FB 1833 (`LAR2 P#DBX 0.0` fe 0b 84 00 00
/// 00, `OPN DB 1830` fb 78 07 26, `CDB` fb 7c) and FB 1837, which opens DB
/// 1830 again after the IF.
#[test]
fn refuses_instance_dbs_it_does_not_understand() {
    let probe = |number| {
        probes::GLOBAL
            .iter()
            .find(|case| case.number == number)
            .expect("the probe is in the table")
    };
    let all = Blocks {
        fbs: probes::GLOBAL_CALLEES,
        dbs: probes::GLOBAL_DBS,
        ..Blocks::default()
    };
    let refused = |case: &Case, code: &str, blocks: &Blocks| {
        lift_with(case, code, blocks).expect_err("refused").reason
    };
    let fb1833 = probe(1833);
    // The DB is not open at the CDB, nor at the read of the output.
    let code = fb1833.code.replacen("fb 78 07 26 ", "", 1);
    assert_eq!(refused(fb1833, &code, &all), Reason::OpenDb);
    // DB 1831 is an instance DB of FB 1830, but the call is of FB 1831.
    let code = fb1833.code.replacen("fb 72 07 26", "fb 72 07 27", 1);
    assert_eq!(
        refused(fb1833, &code, &all),
        Reason::InstanceCall { block: 1831 }
    );
    // A CDB outside a call.
    let code = fb1833
        .code
        .replacen("fb 78 07 26 fb 7c", "fb 78 07 26 fb 7c fb 7c", 1);
    assert_eq!(refused(fb1833, &code, &all), Reason::OpenDb);
    // A DB the program does not have is no instance of the FB called.
    let fb1832 = probe(1832);
    let none = Blocks {
        fbs: probes::GLOBAL_CALLEES,
        ..Blocks::default()
    };
    assert_eq!(
        refused(fb1832, fb1832.code, &none),
        Reason::InstanceCall { block: 1830 }
    );
    // After the join the DB register is not known: without the second
    // `OPN DB 1830` the read of the output is refused.
    let fb1837 = probe(1837);
    let code = fb1837
        .code
        .replacen("fe 6b 00 02 fb 78 07 26", "fe 6b 00 02", 1);
    assert_eq!(refused(fb1837, &code, &all), Reason::OpenDb);
}

/// Masks that are not what the compiler writes, from lift29 FC 2187
/// (BYTE_TO_WORD `AD DW#16#FF` 68 36 00 00 00 ff) and FC 2183 (NOT of a
/// BYTE, `INVI` 01 00 then `AW W#16#FF` 68 34 00 ff).
#[test]
fn refuses_masks_it_does_not_understand() {
    let probe = |number| {
        probes::BITS
            .iter()
            .find(|case| case.number == number)
            .expect("the probe is in the table")
    };
    let blocks = Blocks::default();
    let refused =
        |case: &Case, code: &str| lift_with(case, code, &blocks).expect_err("refused").reason;
    // A mask of twelve bits keeps no bit string.
    let fc2187 = probe(2187);
    let code = fc2187
        .code
        .replacen("68 36 00 00 00 ff", "68 36 00 00 0f ff", 1);
    assert_eq!(refused(fc2187, &code), Reason::Mixed);
    // A BYTE's NOT without the mask is no BYTE.
    let fc2183 = probe(2183);
    let code = fc2183.code.replacen("01 00 68 34 00 ff", "01 00", 1);
    assert_eq!(refused(fc2183, &code), Reason::Mixed);
}

/// Templates that are not what the compiler writes, from lift29 FC 2188
/// (SHL of a WORD: `L DW#16#10` 38 07 00 00 00 10 its limit, `AD
/// DW#16#FFFF` 68 36 00 00 ff ff its mask) and FC 2193 (WORD_TO_BOOL: `SRW
/// 1` 69 01). Lift30 FC 2209's WORD_TO_INT(BOOL_TO_WORD(a)) lifts since
/// the conversions without code compose through a bit string.
#[test]
fn refuses_templates_it_does_not_understand() {
    let probe = |number| {
        probes::BITS
            .iter()
            .find(|case| case.number == number)
            .expect("the probe is in the table")
    };
    let blocks = Blocks::default();
    let refused =
        |case: &Case, code: &str| lift_with(case, code, &blocks).expect_err("refused").reason;
    let fc2188 = probe(2188);
    // A limit of 17 bits is no BYTE's or WORD's.
    let code = fc2188
        .code
        .replacen("38 07 00 00 00 10", "38 07 00 00 00 11", 1);
    assert_eq!(refused(fc2188, &code), Reason::Mixed);
    // SHL without its mask.
    let code = fc2188.code.replacen("68 36 00 00 ff ff ", "", 1);
    assert_eq!(refused(fc2188, &code), Reason::Mixed);
    // Bit 1 is no conversion.
    let fc2193 = probe(2193);
    let code = fc2193.code.replacen("69 01", "69 02", 1);
    assert_eq!(refused(fc2193, &code), Reason::Template);
}

/// AR1 keeps pointing at a STRUCT formal's actual while the code reads a
/// data or instance DB through DI (lift41 FC 2410, FC 2411), and the
/// compiler loads it again after `OPN DB 2410` (FC 2412; liftgate36 4
/// equal).
#[test]
fn struct_formal_survives_the_di_register() {
    let blocks = Blocks {
        fbs: probes::FORMAL_DB_REGISTER_FB,
        dbs: probes::FORMAL_DB_REGISTER_DBS,
        ..Blocks::default()
    };
    check_with(
        probes::FORMAL_DB_REGISTER_FB
            .iter()
            .chain(probes::FORMAL_DB_REGISTER),
        &blocks,
    );
}

/// A program whose symbol names the memory word `MW 104` `total` and
/// types it INT, its other blocks those of `blocks`.
struct TypedWord<'a> {
    blocks: Blocks<'a>,
}

impl Program for TypedWord<'_> {
    fn interface(&self, kind: BlockKind, number: u16) -> Option<Interface> {
        self.blocks.interface(kind, number)
    }
    fn instance_fb(&self, db: u16) -> Option<u16> {
        self.blocks.instance_fb(db)
    }
    fn instance_sfb(&self, db: u16) -> Option<u16> {
        self.blocks.instance_sfb(db)
    }
    fn data_block(&self, db: u16) -> Option<std::sync::Arc<[DataMember]>> {
        self.blocks.data_block(db)
    }
    fn address_symbol(&self, address: sclbench_mc7::GlobalAddress) -> Option<String> {
        (address == mw104()).then(|| "total".into())
    }
    fn address_type(&self, address: sclbench_mc7::GlobalAddress) -> Option<sclbench_mc7::DataType> {
        (address == mw104()).then_some(sclbench_mc7::DataType::Int)
    }
}

fn mw104() -> sclbench_mc7::GlobalAddress {
    sclbench_mc7::GlobalAddress::Cell {
        area: sclbench_mc7::Area::M,
        width: sclbench_mc7::Width::Word,
        offset: 104,
    }
}

/// A memory word its symbol types INT is that INT in the lifted SCL: the
/// sum stored into the absolute WORD through `INT_TO_WORD` (lift244 FC
/// 3966) is the symbol's value without a conversion, as SCL compiles
/// both alike (lift618: `INT_TO_WORD` stores the same bytes as none).
#[test]
fn a_memory_word_takes_the_type_of_its_symbol() {
    let case = probes::MEMORY_ACTUAL
        .iter()
        .find(|case| case.number == 3966)
        .expect("the probe is in the table");
    let program = TypedWord {
        blocks: Blocks {
            fcs: probes::MEMORY_ACTUAL,
            ..Blocks::default()
        },
    };
    let iface = interface(case.ssb, case.declarations);
    let machine = decode_machine(&bytes(case.code), &iface, None);
    let lifted = lift_fc(case.number, &machine, &iface, &program)
        .expect("lifts")
        .to_string();
    let want = case.source.replace(
        "MW104 := INT_TO_WORD(own + own2);",
        "\"total\" := own + own2;",
    );
    assert_eq!(lifted, want);
}
