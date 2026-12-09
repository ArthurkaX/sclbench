//! Refusals that name what the compiled code was built against rather than
//! what the lifter lacks: a DB declared otherwise than when the block was
//! compiled, or an upload that lost the names tying two STRUCTs to one type.

use super::super::*;

/// An element of a global DB reached at a step of bits no array of that DB
/// declares is a block compiled against an older declaration of the DB (a
/// real upload's FB indexed a configuration array of 88-byte elements the DB
/// now declares as 136 bytes). Probe FC2453 (oracle lift178) with its
/// element stride of 64 bits made 254.
#[test]
fn a_stride_no_array_declares_is_a_stale_declaration() {
    let blocks = Blocks {
        dbs: probes::STRUCT_ARRAY_DBS,
        ..Blocks::default()
    };
    let case = probes::STRUCT_ARRAY
        .iter()
        .find(|case| case.number == 2453)
        .expect("the row of a constant and a variable element");
    let stale = case
        .code
        .replacen("38 03 00 00 00 40 60 0a", "38 03 00 00 00 fe 60 0a", 1);
    assert_ne!(stale, case.code);
    let error = lift_with(case, &stale, &blocks).unwrap_err();
    assert_eq!(
        error.reason,
        Reason::StaleStride {
            db: 2450,
            bits: 254
        }
    );
    lift_with(case, case.code, &blocks).expect("the declared stride lifts");
}

/// A STRUCT copied whole into one that lays out alike but whose members are
/// called otherwise is an upload's expanded UDT: S7-SCL assigns STRUCTs
/// only of the same member names, so the copy is refused with that reason
/// and not as a mixed use (probe FC3698, oracle lift174, with the members of
/// the target renamed as an upload names them).
#[test]
fn a_struct_copied_into_another_by_other_names_is_refused_by_name() {
    let case = probes::WHOLE_COPY
        .iter()
        .find(|case| case.number == 3698)
        .expect("the row of an element copied into a STRUCT");
    let own = probes::WHOLE_COPY_DBS
        .iter()
        .find(|db| db.number == 3697)
        .expect("its DB");
    let names: Vec<&'static str> = own
        .names
        .iter()
        .map(|name| match name.strip_prefix("cur.") {
            Some(member) => &*Box::leak(format!("cur.u_{member}").into_boxed_str()),
            None => *name,
        })
        .collect();
    let renamed = [DbCase {
        number: own.number,
        ssb: own.ssb,
        image: own.image,
        names: Box::leak(names.into_boxed_slice()),
    }];
    let blocks = Blocks {
        dbs: &renamed,
        ..Blocks::default()
    };
    let error = lift_with(case, case.code, &blocks).unwrap_err();
    assert_eq!(error.reason, Reason::StructNames);
    let same = Blocks {
        dbs: probes::WHOLE_COPY_DBS,
        ..Blocks::default()
    };
    lift_with(case, case.code, &same).expect("the same names lift");
}

/// A STRUCT of one member copied from an element at a variable index, in
/// unoptimized code with Scl_CreateDebugInfo: the whole copy adds the zero
/// offset with the variable part first (`L LD 2; L L#0; +D`), the member's
/// copy with the constant first. Oracle lreal1204m FC38717 (whole) and
/// FC38718 (member), FC38725 and FC38726 without SetOKFlag; the member's
/// text of a whole copy recompiled with other temps in round lrl1204a
/// (lreal1204 FC38551, FC38569). Without the order the lifter wrote the
/// member's copy for all.
#[test]
fn the_order_of_the_address_sum_tells_a_one_member_struct_copy() {
    let blocks = Blocks {
        dbs: probes::SINGLE_MEMBER_COPY_DBS,
        ..Blocks::default()
    };
    let rows = [
        (38717, "cur4 := DB38700.arr4[i]"),
        (38718, "cur4.x := DB38700.arr4[i].x"),
        (38725, "cur4 := DB38700.arr4[i]"),
        (38726, "cur4.x := DB38700.arr4[i].x"),
    ];
    for (number, text) in rows {
        let case = probes::SINGLE_MEMBER_COPY
            .iter()
            .find(|case| case.number == number)
            .expect("the row of the probe");
        let lifted = lift_with(case, case.code, &blocks).expect("lifts");
        assert!(
            lifted.contains(&format!("DB38700.{text};")),
            "{number}: {lifted}"
        );
    }
}

/// An FB's ARRAY IN_OUT passed on as an ANY is the instance's pointer slot
/// copied whole into the ANY, `L DW#16#10050008; T LD 2; L DIW [AR2,P#2.0];
/// T LW 6; L DID [AR2,P#4.0]; T LD 8`: the formal itself is the argument
/// (oracle lblk1204b FB32115-FB32255, all eight option sets). Without the
/// rule they refused as UndeclaredLocal at the slot's first load; a read of
/// the slot that is not that pair of loads still does.
#[test]
fn an_fb_in_out_array_slot_copied_into_an_any_is_the_formal() {
    let blocks = Blocks {
        sfcs: probes::ANY_BLOCKS,
        dbs: probes::IN_OUT_SLOT_DBS,
        ..Blocks::default()
    };
    for case in probes::IN_OUT_SLOT {
        let lifted = lift_with(case, case.code, &blocks).expect("lifts");
        assert!(
            lifted.contains("SFC20(SRCBLK := io, DSTBLK := st)"),
            "FB{}: {lifted}",
            case.number
        );
        // The pointer's word read from another byte than the slot's.
        let other = case.code.replacen("be 5b 00 20", "be 5b 00 30", 1);
        assert_ne!(other, case.code);
        let error = lift_with(case, &other, &blocks).unwrap_err();
        assert_eq!(error.reason, Reason::UndeclaredLocal, "FB{}", case.number);
    }
}

/// A STRUCT element copied whole at a variable index is SFC 20 on two ANYs
/// built at run time; the STRUCT's one ARRAY member spans it, so the element
/// and its member name the same bytes and the element is the place (oracle
/// lq28a, both option sets, temporaries and statics).
#[test]
fn a_struct_element_copied_at_a_variable_index_is_one_assignment() {
    let blocks = Blocks {
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_COPY_VARIABLE, &blocks);
    check_with(probes::STRUCT_COPY_VARIABLE_FBS, &blocks);
}

/// The same copy as the only statement of a FOR settles: the call stores the
/// ARRAY member that spans the element, which no step names, so the loop
/// summary takes it once a pass shows its version change (oracle lq28b).
#[test]
fn a_struct_element_copy_alone_in_a_for_loop_settles() {
    let blocks = Blocks {
        sfcs: probes::ANY_BLOCKS,
        ..Blocks::default()
    };
    check_with(probes::STRUCT_COPY_LOOP, &blocks);
    check_with(probes::STRUCT_COPY_LOOP_FBS, &blocks);
}
