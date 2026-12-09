use std::fmt;

/// Why a block was not lifted, and where: the byte offset of the
/// instruction in the code subblock when one instruction is the cause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported {
    pub offset: Option<usize>,
    pub reason: Reason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// The record does not give the temporaries' layout.
    UnknownLocalLayout,
    /// A declaration of a type the lifter does not lift yet.
    DeclarationType { name: String },
    /// An instruction outside the admitted set.
    Instruction { text: String },
    /// Bytes the scan hid inside a call, which the lifter does not lift yet.
    HiddenCallBytes,
    /// A local cell below the compiler's scratch area that no temporary
    /// declares with the access's type.
    UndeclaredLocal,
    /// An access to a formal that is not declared with the access's type.
    FormalAccess,
    /// A jump that lands on no instruction.
    JumpTarget,
    /// A block inside a loop entered from outside the loop: a jump into
    /// its body, or loops that overlap without nesting.
    LoopEntry,
    /// A loop whose machine state does not settle: what the header holds
    /// differs on every pass.
    LoopState,
    /// Code no path reaches.
    Unreachable,
    /// An accumulator, RLO or scratch cell read before any value was
    /// known to be in it on every path.
    UnknownState,
    /// A logic operation in a state the lifter does not model: a comparison
    /// continuing a chain, `NOT` or `O x` after a bare `O`, a bracket opened
    /// on a first check over an unknown RLO, a bracket open across a jump.
    LogicChain,
    /// A value read from a variable that was written since: SCL would need
    /// a temporary the source did not have.
    StaleValue,
    /// A comparison of two constants each held by a variable: which of them
    /// is the source's literal, which its variable, the code does not say.
    HeldConstants,
    /// A DINT sum of a variable stored just before and one loaded after it,
    /// the code swapping them between two flag copies: each operand is a
    /// conversion's value and the text would merge them into one.
    SwappedSum,
    /// The block ends with BR other than TRUE: the source assigns ENO.
    Eno,
    /// ENO read where BR holds a SAVE that no call's EN accounts for.
    EnoSaved,
    /// Control flow that no IF/ELSE or loop template accounts for.
    Structure,
    /// Statements whose templates compile to other jumps than the code's:
    /// the lifted text would not give the same code. `detail` names the
    /// first block that differs, with the jumps of both sides.
    Jumps { detail: String },
    /// A call of a block whose interface the project does not have, or
    /// declares a formal of a type the lifter does not lift.
    Callee { block: u16 },
    /// A call's parameter list that does not match the callee's formals,
    /// or points elsewhere than to a temporary or the scratch area.
    CallParameter,
    /// A call of a block that has formals whose parameter list is empty
    /// (`70 0B 00 02`, the `JU` over no descriptors) with the descriptors
    /// written behind it. With Scl_MonitorArrayLimits and no debug info an
    /// argument that folds to a constant but holds an element at a variable
    /// index (`0 MOD arr[i]`, `arr[i] MOD 1`, `0 DIV arr[i]`) is checked
    /// and then dropped, and STEP 7 leaves the list's length unpatched;
    /// with Scl_OptimizeObjectCode the argument's code even follows the
    /// call (oracle lift653 FC1651, FC1659; lmod1204b FC38388..FC38393).
    /// The bytes' meaning is not what the lifted call would say.
    CallListEmpty { block: u16 },
    /// A function's result used in another order than the calls ran: by
    /// another statement than the next, twice, or across a jump.
    CallOrder,
    /// A call's output staged in the scratch area and not copied into a
    /// variable right after the call.
    CallOutput,
    /// An array element through AR1 whose pointer is not the compiler's
    /// address of a subscript list, or AR1 unknown.
    ArrayIndex,
    /// A bounds check of `Scl_MonitorArrayLimits` taken out whose index
    /// no variable subscript of the lifted text stands for: the element it
    /// checked was lost on the way (`checks::every_check_indexed`).
    LostElement,
    /// An array index checked against bounds no array of the block's frame
    /// declares: compiled against an older declaration (`checks::indexed`).
    StaleBounds { lower: i32, upper: i32 },
    /// A STRUCT copied whole into one that lays out alike but names its
    /// members otherwise: an upload's expanded UDT, which S7-SCL assigns
    /// only between STRUCTs of the same member names (`exec::copy`).
    StructNames,
    /// A one-member STRUCT copy in unoptimized code with debug info whose
    /// address sum is in neither known order (`exec::copy`).
    SingleMember,
    /// An element of a global DB reached at a step of `bits` bits that no
    /// array of that DB declares: compiled against an older declaration of
    /// the DB, whose elements had another size (`exec::through`).
    StaleStride { db: u16, bits: i64 },
    /// A call of an FB with AR2 moved to an address where the instance
    /// holds no multi-instance of that FB, or with a DB that is no instance
    /// DB of that FB.
    InstanceCall { block: u16 },
    /// An access through the DB register when the basic block does not
    /// open the DB before it, or a `CDB` outside the call of an instance
    /// DB.
    OpenDb,
    /// An access to a DB that is no instance DB of an FB the program has,
    /// or to an address its FB does not declare with the access's type.
    GlobalData { db: u16 },
    /// An FB's call without AR2 saved before it and restored after it in
    /// the same scratch double word, or a save or restore of AR2 elsewhere.
    Ar2Save,
    /// Initial values the interface record holds in a form not decoded,
    /// or on a declaration SCL gives none (an IN_OUT).
    InitialValues,
    /// A BOOL read as a word or a word as a BOOL, an operation on a value
    /// of another type than its own (`+D` on an INT), a transfer between
    /// types that SCL does not write.
    Mixed,
    /// A step the compiler writes only inside a template (`TAR1`, `A
    /// <>0`) outside one the lifter knows.
    Template,
    /// Bytes of a STRING outside an assignment of a whole one.
    Text,
    /// The current length byte of a STRING read as a number: SCL reaches it
    /// only through an AT view of a STRUCT over the STRING (`cur AT s :
    /// STRUCT mx : BYTE; cur : BYTE; END_STRUCT`), which STEP 7 keeps no
    /// trace of, and `LEN(s)` is a call of FC 21, not a byte read (oracle
    /// lsta1204's `LEN`, mega11 FC201).
    StringLength,
    /// A copy of the OK flag (`SAVE`) that no statement of the block owns:
    /// no conversion, call or folded constant the lifter knows takes it
    /// (the extra copy of a function SCL folded on a constant, `ABS(1)`,
    /// `SIN(tmpre11 / tmpre11)`, oracle fz1120s1271 FC20375, fz1117s14).
    UnownedFlagCopy,
    /// A copy of the OK flag after the store of a BYTE, WORD or DWORD
    /// logic that no conversion without code explains (oracle lift677
    /// FC14675's `OW; T #rec.mbyte; SAVE; L DW#16#3E8`).
    FlagCopyAfterBitsStore,
    /// Copies of the OK flag held after a store for the conversions of its
    /// value, whose store the statement does not place or whose shape is
    /// none of the known ones (oracle lift610 FC13863 is the known one).
    HeldFlagCopies,
    /// A copy of the OK flag that names a conversion call, with no `FC`
    /// call right before it or with more than one actual.
    ConversionCallShape,
    /// A copy of the OK flag after a store that the stored value's
    /// conversion without code and a folded constant of the next
    /// statement could each own, where the types that tell them apart
    /// are not known (oracle lift531 FC13049, FC13050).
    SharedCopy,
    /// A number unoptimized code staged in a scratch cell more often than
    /// its own expression asks, where the types around it tell no
    /// conversion: functions without code between numbers of one type,
    /// `DINT_TO_TIME(d) * k` is `L #d; T LD 8; L LD 8; L #k; *D` (oracle
    /// lift677 FC14641, lift678 FC14792-FC14822; seed 79's FB20090).
    StagedConversion,
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.offset {
            Some(offset) => write!(f, "{:?} at byte {offset}", self.reason),
            None => write!(f, "{:?}", self.reason),
        }
    }
}

impl std::error::Error for Unsupported {}

impl Unsupported {
    pub(crate) fn at(offset: usize, reason: Reason) -> Self {
        Unsupported {
            offset: Some(offset),
            reason,
        }
    }

    pub(crate) fn block(reason: Reason) -> Self {
        Unsupported {
            offset: None,
            reason,
        }
    }
}

impl Unsupported {
    /// The refusal in words for an engineer rather than for a test: what
    /// the lifter met, and where in the code. [`fmt::Display`] stays the
    /// variant's name, which reports and scripts match on.
    pub fn explain(&self) -> String {
        let what = self.reason.explain();
        match self.offset {
            Some(offset) => format!("{what} (at byte {offset} of the code)"),
            None => what,
        }
    }
}

impl Reason {
    fn explain(&self) -> String {
        match self {
            Reason::UnknownLocalLayout => {
                "the block record does not give the layout of its temporaries".into()
            }
            Reason::DeclarationType { name } => {
                format!("a declaration of type {name}, not supported yet")
            }
            Reason::Instruction { text } => {
                format!("the instruction {text}, which SCL does not compile to")
            }
            Reason::HiddenCallBytes => "bytes hidden inside a call".into(),
            Reason::UndeclaredLocal => {
                "local data no temporary declares, as hand-written STL has".into()
            }
            Reason::FormalAccess => "a parameter accessed as another type than declared".into(),
            Reason::JumpTarget => "a jump that lands on no instruction".into(),
            Reason::LoopEntry => "a jump into the body of a loop".into(),
            Reason::LoopState => "a loop whose state does not settle".into(),
            Reason::Unreachable => "code no path reaches".into(),
            Reason::UnknownState => "a register read before any value is known in it".into(),
            Reason::LogicChain => "a bit logic chain SCL does not compile to".into(),
            Reason::StaleValue => "a value read after its variable was overwritten".into(),
            Reason::HeldConstants => "a comparison of two constants variables hold".into(),
            Reason::SwappedSum => "a sum of two conversions' values swapped in the code".into(),
            Reason::Eno => "the block sets ENO".into(),
            Reason::EnoSaved => "ENO read after a SAVE that no EN accounts for".into(),
            Reason::Structure => "control flow that is no IF, CASE or loop".into(),
            Reason::Jumps { detail } => {
                format!("statements that would compile to other jumps ({detail})")
            }
            Reason::Callee { block } => {
                format!("a call of block {block}, whose interface is missing or not supported")
            }
            Reason::CallParameter => "call parameters that do not match the called block".into(),
            Reason::CallListEmpty { block } => format!(
                "a call of block {block} with formals whose parameter list says empty \
                 although its descriptors follow"
            ),
            Reason::CallOrder => "a function result used out of the order of the calls".into(),
            Reason::CallOutput => "a call output not copied right after the call".into(),
            Reason::ArrayIndex => "an array index computed as SCL does not".into(),
            Reason::LostElement => {
                "an array index the code checks that reaches no element of the lifted text".into()
            }
            Reason::StaleBounds { lower, upper } => format!(
                "an array index checked against {lower}..{upper}, which no array the block \
                 names declares: compiled against an older declaration of a DB"
            ),
            Reason::SingleMember => {
                "a STRUCT of one member copied whole or by its member, told apart by nothing the code keeps".into()
            }
            Reason::StructNames => {
                "a STRUCT copied whole into another that names its members otherwise: an upload lacks \
                 its UDT declarations, name its blocks with --names-from FOLDER|PROJECT[:FOLDER]"
                    .into()
            }
            Reason::StaleStride { db, bits } => format!(
                "an element of DB{db} at a step of {bits} bits, which no array of that DB \
                 declares: compiled against an older declaration of the DB"
            ),
            Reason::InstanceCall { block } => {
                format!("a call of FB {block} with an instance that is not its own")
            }
            Reason::OpenDb => "a DB access without the DB opened before it".into(),
            Reason::GlobalData { db } => format!("an access to DB {db} that it does not declare"),
            Reason::Ar2Save => "an FB call without AR2 saved and restored around it".into(),
            Reason::InitialValues => "initial values in a form not decoded".into(),
            Reason::Mixed => "a value used as another type than its own".into(),
            Reason::Template => "a compiler step outside the patterns the lifter knows".into(),
            Reason::Text => "STRING bytes used outside an assignment of a whole STRING".into(),
            Reason::StringLength => {
                "the length byte of a STRING read as a number, which only an AT view names".into()
            }
            Reason::UnownedFlagCopy => {
                "a copy of the OK flag (SAVE) that no statement owns: a function folded on a constant"
                    .into()
            }
            Reason::FlagCopyAfterBitsStore => {
                "a copy of the OK flag after a BYTE/WORD/DWORD logic stored, which no conversion explains"
                    .into()
            }
            Reason::HeldFlagCopies => {
                "copies of the OK flag held after a store for conversions of its value, in no known shape"
                    .into()
            }
            Reason::ConversionCallShape => {
                "a conversion call whose result's flag copy does not follow one FC call with one actual"
                    .into()
            }
            Reason::SharedCopy => {
                "a copy of the OK flag after a store of a value of unknown type".into()
            }
            Reason::StagedConversion => {
                "a number staged for a conversion without code that its types do not name".into()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explain_keeps_display_and_says_where() {
        let cases = [
            (
                Unsupported {
                    offset: Some(750),
                    reason: Reason::Callee { block: 13 },
                },
                "Callee { block: 13 } at byte 750",
                "a call of block 13, whose interface is missing or not supported (at byte 750 of the code)",
            ),
            (
                Unsupported {
                    offset: None,
                    reason: Reason::Structure,
                },
                "Structure",
                "control flow that is no IF, CASE or loop",
            ),
            (
                Unsupported {
                    offset: None,
                    reason: Reason::Jumps {
                        detail: "block 6 at 238: emitted 1 goto 13, lifted 1 goto 8".into(),
                    },
                },
                r#"Jumps { detail: "block 6 at 238: emitted 1 goto 13, lifted 1 goto 8" }"#,
                "statements that would compile to other jumps (block 6 at 238: emitted 1 goto 13, lifted 1 goto 8)",
            ),
        ];
        for (unsupported, display, explained) in cases {
            assert_eq!(unsupported.to_string(), display);
            assert_eq!(unsupported.explain(), explained);
        }
    }
}
