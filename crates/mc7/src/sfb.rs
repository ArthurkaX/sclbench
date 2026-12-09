//! Interfaces of system function blocks. An SFB's instance record in an
//! SSBPART carries the block number and the member types, but no member
//! names, while STEP 7 prints the names of the SFB's interface. The names come
//! from the system function reference and, member by member, from instance
//! DBs that STEP 7 printed back.

/// The members of SFB `number` in declaration order: IN, OUT, IN_OUT, then
/// the STAT members STEP 7 prints. `None` for an SFB not listed here; its
/// members keep positional names.
pub fn sfb_member_names(number: u16) -> Option<&'static [&'static str]> {
    Some(match number {
        // CTU, CTD, CTUD: the Standard Library's interfaces (sysif.txt); the
        // record of a multi-instance in the mega upload's FB72 holds six,
        // six and ten members of these sections, which STEP 7's source
        // names as the library does (a source naming them `IN0`, `OUT3`
        // compiled to no block).
        0 => &["CU", "R", "PV", "Q", "CV", "CUO"],
        1 => &["CD", "LOAD", "PV", "Q", "CV", "CDO"],
        2 => &[
            "CU", "CD", "R", "LOAD", "PV", "QU", "QD", "CV", "CUO", "CDO",
        ],
        // TP, TON, TOF: one interface (instance DBs 3-5 of oracle run
        // r17_sfb345).
        3..=5 => &["IN", "PT", "Q", "ET", "STATE", "STIME", "ATIME"],
        // BSEND, BRCV.
        12 => &[
            "REQ", "R", "ID", "R_ID", "DONE", "ERROR", "STATUS", "SD_1", "LEN", "INDEX",
        ],
        13 => &[
            "EN_R", "ID", "R_ID", "NDR", "ERROR", "STATUS", "RD_1", "LEN", "INDEX",
        ],
        // GET, PUT: four ANY areas on each side, unassigned ones print nothing.
        14 => &[
            "REQ", "ID", "NDR", "ERROR", "STATUS", "ADDR_1", "ADDR_2", "ADDR_3", "ADDR_4", "RD_1",
            "RD_2", "RD_3", "RD_4", "INDEX",
        ],
        15 => &[
            "REQ", "ID", "DONE", "ERROR", "STATUS", "ADDR_1", "ADDR_2", "ADDR_3", "ADDR_4", "SD_1",
            "SD_2", "SD_3", "SD_4", "INDEX",
        ],
        // RDREC.
        52 => &[
            "REQ", "ID", "INDEX", "MLEN", "VALID", "BUSY", "ERROR", "STATUS", "LEN", "RECORD",
        ],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The IEC timers share one interface; an unlisted SFB has none.
    #[test]
    fn the_iec_timers_share_their_member_names() {
        let timer = ["IN", "PT", "Q", "ET", "STATE", "STIME", "ATIME"].as_slice();
        for (number, expected) in [
            (3, Some(timer)),
            (4, Some(timer)),
            (5, Some(timer)),
            (6, None),
            (0, Some(["CU", "R", "PV", "Q", "CV", "CUO"].as_slice())),
        ] {
            assert_eq!(sfb_member_names(number), expected);
        }
    }
}
