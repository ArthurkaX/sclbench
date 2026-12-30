//! Visibility, enable and movement animation details, read from project
//! properties and panel wrapper records.

use crate::container::{read_i64, read_u16, read_u32, read_u64, refs_and_body};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visibility {
    pub visible: bool,
    pub from: i64,
    pub to: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibilityCondition {
    pub count: u16,
    pub mode: u16,
    pub mask: u32,
    pub states: [u16; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VisibilityDetail {
    Known(Visibility),
    Condition(VisibilityCondition),
    Unread(String),
}

impl VisibilityDetail {
    pub fn not_compared_reason(&self) -> Option<String> {
        match self {
            Self::Known(_) => None,
            Self::Condition(condition) => Some(format!(
                "SYMB condition state (mode {}, mask 0x{:08x}) not proven",
                condition.mode, condition.mask
            )),
            Self::Unread(reason) => Some(reason.clone()),
        }
    }

    pub fn show_lines(&self, label: &str) -> Vec<String> {
        match self {
            Self::Known(visibility) => {
                vec![format!(
                    "{label}: range {}..{}",
                    visibility.from, visibility.to
                )]
            }
            Self::Condition(condition) => vec![format!(
                "{label}: SYMB condition count {}, mode {}, mask 0x{:08x}, states {} -> {}, {} -> {}",
                condition.count,
                condition.mode,
                condition.mask,
                condition.states[0],
                condition.states[0],
                condition.states[1],
                condition.states[1]
            )],
            Self::Unread(reason) => vec![format!("{label}: not read ({reason})")],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnableDetail {
    Known { enabled: bool, from: i64, to: i64 },
    Unread(String),
}

impl EnableDetail {
    pub fn enabled(&self) -> Option<bool> {
        match self {
            Self::Known { enabled, .. } => Some(*enabled),
            Self::Unread(_) => None,
        }
    }

    pub fn not_compared_reason(&self) -> Option<String> {
        match self {
            Self::Known { enabled: true, .. } => None,
            Self::Known { enabled: false, .. } => {
                Some("disabled state of enable not proven".into())
            }
            Self::Unread(reason) => Some(reason.clone()),
        }
    }

    pub fn show_lines(&self, label: &str) -> Vec<String> {
        match self {
            Self::Known { enabled, from, to } => {
                let note = if *enabled {
                    ""
                } else {
                    " (disabled state not compared)"
                };
                vec![format!("{label}: range {from}..{to}{note}")]
            }
            Self::Unread(reason) => vec![format!("{label}: not read ({reason})")],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MovementDetail {
    Known {
        from: i64,
        to: i64,
        dx: i64,
        dy: i64,
    },
    Unproven(String),
    Unread(String),
}

impl MovementDetail {
    pub fn not_compared_reason(&self) -> Option<String> {
        match self {
            Self::Known { .. } => None,
            Self::Unproven(reason) | Self::Unread(reason) => Some(reason.clone()),
        }
    }

    pub fn show_lines(&self, label: &str) -> Vec<String> {
        match self {
            Self::Known { from, to, dx, dy } => {
                vec![format!("{label}: range {from}..{to}, dx {dx}, dy {dy}")]
            }
            Self::Unproven(reason) => vec![format!("{label}: not compared ({reason})")],
            Self::Unread(reason) => vec![format!("{label}: not read ({reason})")],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnimationDetail {
    Visibility(VisibilityDetail),
    Enable(EnableDetail),
    Movement(MovementDetail),
}

impl AnimationDetail {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Visibility(_) => "visibility",
            Self::Enable(_) => "enable",
            Self::Movement(_) => "movement",
        }
    }

    pub fn show_lines(&self, label: &str) -> Vec<String> {
        match self {
            Self::Visibility(detail) => detail.show_lines(label),
            Self::Enable(detail) => detail.show_lines(label),
            Self::Movement(detail) => detail.show_lines(label),
        }
    }

    pub fn not_compared_reason(&self) -> Option<String> {
        match self {
            Self::Visibility(detail) => detail.not_compared_reason(),
            Self::Enable(detail) => detail.not_compared_reason(),
            Self::Movement(detail) => detail.not_compared_reason(),
        }
    }
}

fn limit_value(vt: u64, value: i64) -> Result<i64, String> {
    match vt {
        11 => match value {
            0 => Ok(0),
            65535 => Ok(1),
            other => Err(format!("LIMIT boolean value {other}")),
        },
        16 | 2 | 3 | 20 => Ok(value),
        17 => {
            if (0..=255).contains(&value) {
                Ok(value)
            } else {
                Err(format!("LIMIT unsigned byte value {value}"))
            }
        }
        18 => {
            if (0..=65535).contains(&value) {
                Ok(value)
            } else {
                Err(format!("LIMIT unsigned word value {value}"))
            }
        }
        other => Err(format!("LIMIT range type {other}")),
    }
}

/// Reads a LIMIT condition: state bit and two signed range bounds.
pub(crate) fn parse_panel_limit_state(record: &[u8]) -> Option<bool> {
    let (_, body) = refs_and_body(record)?;
    record.get(body + 1).map(|byte| byte & 0x08 != 0)
}

pub(crate) fn parse_panel_limit(record: &[u8]) -> Result<(bool, i64, i64), String> {
    let (_, body) = refs_and_body(record).ok_or_else(|| "LIMIT header past the end".to_owned())?;
    if record.len().saturating_sub(body) < 40 {
        return Err("LIMIT body shorter than 40 bytes".into());
    }
    let state = parse_panel_limit_state(record).unwrap_or(false);
    let first_type =
        read_u64(record, body + 8).ok_or_else(|| "LIMIT type past the end".to_owned())?;
    let first_value =
        read_i64(record, body + 16).ok_or_else(|| "LIMIT value past the end".to_owned())?;
    let second_type =
        read_u64(record, body + 24).ok_or_else(|| "LIMIT type past the end".to_owned())?;
    let second_value =
        read_i64(record, body + 32).ok_or_else(|| "LIMIT value past the end".to_owned())?;
    if first_type != second_type {
        return Err(format!(
            "LIMIT range types {first_type} and {second_type} differ"
        ));
    }
    let from = limit_value(first_type, first_value)?;
    let to = limit_value(second_type, second_value)?;
    Ok((state, from, to))
}

/// Reads the view condition SYMB body (one bit test, not a range).
pub(crate) fn parse_panel_symb_condition(record: &[u8]) -> VisibilityDetail {
    let result: Result<VisibilityCondition, String> = (|| {
        let (_, body) =
            refs_and_body(record).ok_or_else(|| "condition SYMB header past the end".to_owned())?;
        let count =
            read_u16(record, body).ok_or_else(|| "condition SYMB count past the end".to_owned())?;
        let mode = read_u16(record, body + 2)
            .ok_or_else(|| "condition SYMB mode past the end".to_owned())?;
        if count != 1 {
            return Err(format!("condition SYMB count {count}"));
        }
        if mode != 4 {
            return Err(format!("condition SYMB mode {mode}"));
        }
        let mask = read_u32(record, body + 4)
            .ok_or_else(|| "condition SYMB mask past the end".to_owned())?;
        if record.get(body + 8..body + 12) != Some(&[0x00, 0x05, 0x02, 0x00]) {
            return Err("condition SYMB marker not read".into());
        }
        let state0 = read_u16(record, body + 12)
            .ok_or_else(|| "condition SYMB state past the end".to_owned())?;
        let state1 = read_u16(record, body + 14)
            .ok_or_else(|| "condition SYMB state past the end".to_owned())?;
        if record[body + 16..].iter().any(|&byte| byte != 0) {
            return Err("condition SYMB has unread trailing bytes".into());
        }
        Ok(VisibilityCondition {
            count,
            mode,
            mask,
            states: [state0, state1],
        })
    })();
    match result {
        Ok(condition) => VisibilityDetail::Condition(condition),
        Err(reason) => VisibilityDetail::Unread(reason),
    }
}

fn range_number(value: f64, which: &str) -> Result<i64, String> {
    if !value.is_finite() || value.fract() != 0.0 {
        return Err(format!("movement range {which} {value} is not an integer"));
    }
    if value < i64::MIN as f64 || value > i64::MAX as f64 {
        return Err(format!("movement range {which} {value} is out of range"));
    }
    Ok(value as i64)
}

/// Reads VIEW_MOVE_ADAPT: movement kind, f64 range and absolute positions.
pub(crate) fn parse_panel_movement(record: &[u8]) -> MovementDetail {
    let result: Result<MovementDetail, String> = (|| {
        let (_, body) = refs_and_body(record)
            .ok_or_else(|| "movement adapter header past the end".to_owned())?;
        if record.len().saturating_sub(body) < 32 {
            return Err("movement adapter shorter than 32 bytes".into());
        }
        let kind = read_u32(record, body).ok_or_else(|| "movement kind past the end".to_owned())?;
        if kind != 2 {
            return Ok(MovementDetail::Unproven(format!(
                "movement kind {kind} not proven"
            )));
        }
        let read_f64 = |at: usize| -> Result<f64, String> {
            let bytes: [u8; 8] = record
                .get(at..at + 8)
                .and_then(|slice| slice.try_into().ok())
                .ok_or_else(|| "movement range past the end".to_owned())?;
            Ok(f64::from_le_bytes(bytes))
        };
        let from = range_number(read_f64(body + 8)?, "from")?;
        let to = range_number(read_f64(body + 16)?, "to")?;
        let x0 = i64::from(
            read_u16(record, body + 24)
                .ok_or_else(|| "movement position past the end".to_owned())?,
        );
        let y0 = i64::from(
            read_u16(record, body + 26)
                .ok_or_else(|| "movement position past the end".to_owned())?,
        );
        let x1 = i64::from(
            read_u16(record, body + 28)
                .ok_or_else(|| "movement position past the end".to_owned())?,
        );
        let y1 = i64::from(
            read_u16(record, body + 30)
                .ok_or_else(|| "movement position past the end".to_owned())?,
        );
        Ok(MovementDetail::Known {
            from,
            to,
            dx: x1 - x0,
            dy: y1 - y0,
        })
    })();
    match result {
        Ok(detail) => detail,
        Err(reason) => MovementDetail::Unread(reason),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refs_record(refs: &[(u16, u16, u32)], body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&(refs.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        for &(section, index, field3) in refs {
            out.extend_from_slice(&section.to_le_bytes());
            out.extend_from_slice(&index.to_le_bytes());
            out.extend_from_slice(&field3.to_le_bytes());
        }
        out.extend_from_slice(body);
        out
    }

    fn limit_record(state: bool, vt: u64, from: i64, to: i64) -> Vec<u8> {
        let mut body = vec![0u8; 40];
        body[1] = if state { 0x7c } else { 0x74 };
        body[8..16].copy_from_slice(&vt.to_le_bytes());
        body[16..24].copy_from_slice(&from.to_le_bytes());
        body[24..32].copy_from_slice(&vt.to_le_bytes());
        body[32..40].copy_from_slice(&to.to_le_bytes());
        refs_record(&[(1, 0, 0)], &body)
    }

    #[test]
    fn panel_limit_reads_state_signed_ranges_and_bool_values() {
        assert_eq!(
            parse_panel_limit(&limit_record(true, 11, 65535, 65535)),
            Ok((true, 1, 1))
        );
        assert_eq!(
            parse_panel_limit(&limit_record(false, 17, 1, 200)),
            Ok((false, 1, 200))
        );
        assert_eq!(
            parse_panel_limit(&limit_record(true, 3, -10, 0)),
            Ok((true, -10, 0))
        );
        assert_eq!(
            parse_panel_limit(&limit_record(true, 11, 1, 1)),
            Err("LIMIT boolean value 1".into())
        );
    }

    #[test]
    fn panel_symb_condition_is_shown_and_its_state_is_not_proven() {
        let mut body = Vec::new();
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&4u16.to_le_bytes());
        body.extend_from_slice(&1u32.to_le_bytes());
        body.extend_from_slice(&[0x00, 0x05, 0x02, 0x00]);
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&1u16.to_le_bytes());
        let detail = parse_panel_symb_condition(&refs_record(&[(1, 114, 0)], &body));
        assert_eq!(
            detail,
            VisibilityDetail::Condition(VisibilityCondition {
                count: 1,
                mode: 4,
                mask: 1,
                states: [0, 1],
            })
        );
        assert!(
            detail
                .not_compared_reason()
                .unwrap()
                .contains("SYMB condition")
        );
        assert!(
            detail.show_lines("visibility by Tag")[0]
                .contains("mask 0x00000001, states 0 -> 0, 1 -> 1")
        );
    }

    #[test]
    fn panel_movement_reads_vertical_range_and_shift_and_names_other_kinds() {
        let mut body = Vec::new();
        body.extend_from_slice(&2u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0.0f64.to_le_bytes());
        body.extend_from_slice(&1.0f64.to_le_bytes());
        for value in [216u16, 120, 216, 215] {
            body.extend_from_slice(&value.to_le_bytes());
        }
        assert_eq!(
            parse_panel_movement(&refs_record(&[(1, 2, 0)], &body)),
            MovementDetail::Known {
                from: 0,
                to: 1,
                dx: 0,
                dy: 95,
            }
        );
        body[..4].copy_from_slice(&7u32.to_le_bytes());
        let detail = parse_panel_movement(&refs_record(&[(1, 2, 0)], &body));
        assert_eq!(
            detail,
            MovementDetail::Unproven("movement kind 7 not proven".into())
        );
        assert!(detail.show_lines("moves by Tag")[0].contains("movement kind 7 not proven"));
    }

    #[test]
    fn damaged_panel_detail_records_are_unread_without_panicking() {
        assert!(parse_panel_limit(&[]).is_err());
        assert!(parse_panel_limit(&refs_record(&[], &[0; 39])).is_err());
        assert!(matches!(
            parse_panel_symb_condition(&[]),
            VisibilityDetail::Unread(_)
        ));
        assert!(matches!(
            parse_panel_symb_condition(&refs_record(&[], &[0; 16])),
            VisibilityDetail::Unread(_)
        ));
        assert!(matches!(
            parse_panel_movement(&[]),
            MovementDetail::Unread(_)
        ));
        assert!(matches!(
            parse_panel_movement(&refs_record(&[], &[0; 31])),
            MovementDetail::Unread(_)
        ));
    }

    #[test]
    fn panel_movement_rejects_fractional_range_as_unread() {
        let mut body = Vec::new();
        body.extend_from_slice(&2u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0.5f64.to_le_bytes());
        body.extend_from_slice(&1.0f64.to_le_bytes());
        body.extend_from_slice(&[0; 8]);
        let detail = parse_panel_movement(&refs_record(&[(1, 2, 0)], &body));
        assert!(
            matches!(&detail, MovementDetail::Unread(reason) if reason.contains("not an integer")),
            "{detail:?}"
        );
    }

    #[test]
    fn dark_visibility_symb_condition_is_shown_and_state_unproven() {
        let refs_record = |count: u16, refs: &[(u16, u16, u32)], body: &[u8]| {
            let mut out = Vec::new();
            out.extend_from_slice(&1u32.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            for &(section, index, field3) in refs {
                out.extend_from_slice(&section.to_le_bytes());
                out.extend_from_slice(&index.to_le_bytes());
                out.extend_from_slice(&field3.to_le_bytes());
            }
            out.extend_from_slice(body);
            out
        };
        let mut condition = Vec::new();
        condition.extend_from_slice(&1u16.to_le_bytes());
        condition.extend_from_slice(&4u16.to_le_bytes());
        condition.extend_from_slice(&1u32.to_le_bytes());
        condition.extend_from_slice(&[0x00, 0x05, 0x02, 0x00]);
        condition.extend_from_slice(&0u16.to_le_bytes());
        condition.extend_from_slice(&1u16.to_le_bytes());
        let symb = refs_record(1, &[(1, 0, 0)], &condition);
        let mut view_body = Vec::new();
        view_body.extend_from_slice(&0u16.to_le_bytes());
        view_body.extend_from_slice(&23u16.to_le_bytes());
        view_body.extend_from_slice(&2u32.to_le_bytes());
        let file = crate::testfile::Builder::new()
            .section(
                "STRINGSTORE",
                4,
                vec![crate::testfile::string_store(&[0x0409], &[vec!["A01"]])],
            )
            .section(
                "VAR",
                1,
                vec![crate::testfile::var("Pump_On", &[(0x35, 0)], 0)],
            )
            .section("SYMB", 9, vec![symb])
            .section(
                "VIEW_BUTTONS",
                23,
                vec![crate::testfile::widget(
                    Some(1),
                    None,
                    Some((10, 10, 90, 30)),
                    false,
                )],
            )
            .section(
                "VIEW_DARK",
                115,
                vec![refs_record(1, &[(9, 0, 0x52)], &view_body)],
            )
            .section(
                "SCREEN",
                7,
                vec![crate::testfile::screen("Main", 320, 240, &[(0, 115)], true)],
            )
            .build();
        let data = crate::Pdata::parse(&file).unwrap();
        assert!(data.skipped.is_empty(), "{:?}", data.skipped);
        let wrap = &data.screens[0].widgets[0].wraps[0];
        assert_eq!(wrap.tag.as_deref(), Some("Pump_On"));
        assert_eq!(wrap.label(), "visibility by Pump_On");
        assert_eq!(
            wrap.detail,
            Some(AnimationDetail::Visibility(VisibilityDetail::Condition(
                VisibilityCondition {
                    count: 1,
                    mode: 4,
                    mask: 1,
                    states: [0, 1],
                }
            )))
        );
        let lines = wrap.show_lines();
        assert!(lines[0].contains("SYMB condition"), "{lines:?}");
        assert!(lines[0].contains("states 0 -> 0, 1 -> 1"), "{lines:?}");
    }
}
