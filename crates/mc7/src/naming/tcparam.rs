//! Timer and counter input access in FBs (oracle tcparam1 FB1641).
use crate::{
    InstanceAccess,
    instr::*,
    interface::{DataType, Interface, Section},
};

pub(crate) fn fold(code: Vec<Instr>, iface: &Interface) -> Vec<Instr> {
    let mut out = Vec::with_capacity(code.len());
    let mut i = 0;
    while i < code.len() {
        if let Some(replacement) = code.get(i..i + 8).and_then(|s| recognize(s, iface)) {
            out.push(replacement);
            i += 8;
        } else {
            out.push(code[i].clone());
            i += 1;
        }
    }
    out
}

fn recognize(s: &[Instr], iface: &Interface) -> Option<Instr> {
    if iface.instance_access != Some(InstanceAccess::Ar2Relative)
        || !iface.temp_layout_known
        || s[1..].iter().any(|i| i.label.is_some())
    {
        return None;
    }
    let base = temp_base(iface)?;
    if !check_tc_sequence(s, base) {
        return None;
    }
    let InstrKind::Op {
        mnemonic: mn!("L"),
        operand:
            Some(Operand::RegisterIndirect {
                area: Some(Area::Di),
                width: Width::Word,
                register: AddressRegister::Ar2,
                byte,
                bit: 0,
            }),
    } = &s[3].kind
    else {
        return None;
    };
    let InstrKind::Op {
        mnemonic,
        operand:
            Some(Operand::MemoryIndirect {
                target: IndirectTarget::TimerCounter(kind),
                via,
            }),
    } = &s[7].kind
    else {
        return None;
    };
    let base8 = base.checked_add(8)?;
    if **via
        != (Operand::Local {
            width: Width::Word,
            offset: base8,
        })
    {
        return None;
    }
    let ty = match kind {
        TimerCounter::Timer => DataType::Timer,
        TimerCounter::Counter => DataType::Counter,
    };
    let range = iface
        .fb_formal_ranges
        .iter()
        .find(|r| r.start == *byte && r.ty == ty)?;
    if !iface
        .declarations
        .iter()
        .any(|d| d.name == range.name && d.section == Section::In && d.ty == ty)
    {
        return None;
    }
    let mut result = Instr::op(
        s[0].offset,
        s.iter().flat_map(|i| i.bytes.iter().copied()).collect(),
        *mnemonic,
        Some(Operand::Symbol(range.name.clone())),
    );
    result.label = s[0].label.clone();
    Some(result)
}

fn temp_base(iface: &Interface) -> Option<u16> {
    iface
        .local_ranges
        .iter()
        .map(|r| {
            if r.bit.is_some() {
                r.start.checked_add(1)
            } else {
                Some(r.end)
            }
        })
        .try_fold(0, |end, next| Some(end.max(next?)))
}

fn check_tc_sequence(s: &[Instr], base: u16) -> bool {
    let (Some(base4), Some(base8)) = (base.checked_add(4), base.checked_add(8)) else {
        return false;
    };
    let local = |i: usize, mnemonic, width, offset| {
        s[i].kind
            == InstrKind::Op {
                mnemonic,
                operand: Some(Operand::Local { width, offset }),
            }
    };
    local(0, mn!("T"), Width::Dword, base)
        && s[1].kind
            == (InstrKind::Op {
                mnemonic: mn!("TAK"),
                operand: None,
            })
        && local(2, mn!("T"), Width::Dword, base4)
        && local(4, mn!("T"), Width::Word, base8)
        && local(5, mn!("L"), Width::Dword, base4)
        && local(6, mn!("L"), Width::Dword, base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fb_parameter_operations_fold_the_proven_bytes() {
        // Oracle tcparam1 FB1641, with no TEMP declarations.
        let mut iface = Interface::from_ssbpart(&[
            1, 0, 0, 12, 0, 0, 0, 1, 1, 0x1d, 1, 0x1c, 1, 0x0c, 1, 4, 1, 4, 2, 0,
        ]);
        iface.instance_access = Some(InstanceAccess::Ar2Relative);
        let rows = [
            (0, "A", "A"),
            (1, "AN", "AN"),
            (2, "O", "O"),
            (3, "ON", "ON"),
            (4, "X", "X"),
            (5, "XN", "XN"),
            (6, "L", "L"),
            (8, "FR", "FR"),
            (9, "LC", "LC"),
            (10, "SF", "CD"),
            (11, "SE", "S"),
            (12, "SD", ""),
            (13, "SS", "CU"),
            (14, "SP", ""),
            (15, "R", "R"),
        ];
        for (op, timer, counter) in rows {
            for (base, address, name, mnemonic) in
                [(0x60, 0x10, "IN1", timer), (0xe0, 0x20, "IN2", counter)]
            {
                if mnemonic.is_empty() {
                    continue;
                }
                let bytes = [
                    0x7e,
                    0x67,
                    0,
                    0,
                    0x70,
                    2,
                    0x7e,
                    0x67,
                    0,
                    4,
                    0xbe,
                    0x5a,
                    0,
                    address,
                    0x7e,
                    0x66,
                    0,
                    8,
                    0x7e,
                    0x63,
                    0,
                    4,
                    0x7e,
                    0x63,
                    0,
                    0,
                    0xbf,
                    base + op,
                    0,
                    8,
                ];
                let decoded = crate::decode::decode(&bytes, &iface);
                assert_eq!(decoded.len(), 1, "{bytes:02x?}");
                assert_eq!(decoded[0].text(), format!("{mnemonic} #{name}"));
                assert_eq!(decoded[0].bytes, bytes);
            }
        }
    }

    #[test]
    fn fb_parameter_operations_follow_declared_temps() {
        // Oracle tcparam2 FB1642–FB1645, executable subblock SSBPART.
        let rows: &[(&[u8], u8)] = &[
            (
                &[
                    1, 0, 0, 14, 0, 0, 0, 1, 1, 0x1d, 1, 0x1c, 1, 0x0c, 1, 4, 2, 5, 4, 5, 5, 0,
                ],
                2,
            ),
            (
                &[
                    1, 0, 0, 16, 0, 0, 0, 1, 1, 0x1d, 1, 0x1c, 1, 0x0c, 1, 4, 2, 5, 4, 7, 5, 1, 5,
                    0,
                ],
                5,
            ),
            (
                &[
                    1, 0, 0, 21, 0, 0, 0, 1, 1, 0x1d, 1, 0x1c, 1, 0x0c, 1, 4, 2, 5, 4, 0x10, 5, 1,
                    0, 0, 6, 0, 2, 5,
                ],
                8,
            ),
            (
                &[
                    1, 0, 0, 25, 0, 0, 0, 1, 1, 0x1d, 1, 0x1c, 1, 0x0c, 1, 4, 2, 5, 4, 8, 5, 0x10,
                    5, 1, 0, 0, 1, 0, 6, 5, 5, 5,
                ],
                14,
            ),
        ];
        for &(ssb, base) in rows {
            let mut iface = Interface::from_ssbpart(ssb);
            iface.instance_access = Some(InstanceAccess::Ar2Relative);
            let bytes = [
                0x7e,
                0x67,
                0,
                base,
                0x70,
                2,
                0x7e,
                0x67,
                0,
                base + 4,
                0xbe,
                0x5a,
                0,
                0x10,
                0x7e,
                0x66,
                0,
                base + 8,
                0x7e,
                0x63,
                0,
                base + 4,
                0x7e,
                0x63,
                0,
                base,
                0xbf,
                0x60,
                0,
                base + 8,
            ];
            let decoded = crate::decode::decode(&bytes, &iface);
            assert_eq!(decoded.len(), 1, "base {base}");
            assert_eq!(decoded[0].text(), "A #IN1");
            assert_eq!(decoded[0].bytes, bytes);
        }
    }

    #[test]
    fn unknown_temp_layout_does_not_fold() {
        let mut iface = Interface::from_ssbpart(&[
            1, 0, 0, 14, 0, 0, 0, 1, 1, 0x1d, 1, 0x1c, 1, 0x0c, 1, 4, 2, 5, 4, 0x7f, 5, 0,
        ]);
        iface.instance_access = Some(InstanceAccess::Ar2Relative);
        let bytes = [
            0x7e, 0x67, 0, 1, 0x70, 2, 0x7e, 0x67, 0, 5, 0xbe, 0x5a, 0, 0x10, 0x7e, 0x66, 0, 9,
            0x7e, 0x63, 0, 5, 0x7e, 0x63, 0, 1, 0xbf, 0x60, 0, 9,
        ];
        assert_ne!(crate::decode::decode(&bytes, &iface).len(), 1);
    }
}
