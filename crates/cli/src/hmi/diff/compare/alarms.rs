//! Alarms paired by number in order: trigger bit, acknowledge bit and text
//! per language, with space-only text differences counted apart.

use super::super::model::{Alarm, AlarmBitAddress, Model, language_label};
use super::common::{TextRow, text_rows, texts_by_language};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize)]
pub struct AlarmRow {
    pub number: i64,
    pub trigger: Option<String>,
    pub acknowledge: Option<String>,
    pub texts: Vec<TextRow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlarmFieldDiff {
    pub number: i64,
    pub a: Option<String>,
    pub b: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlarmTextDiff {
    pub number: i64,
    #[serde(rename = "lcid")]
    pub lcid: Option<u16>,
    pub language: String,
    pub a: Option<String>,
    pub b: Option<String>,
}

impl AlarmTextDiff {
    pub(crate) fn label(&self) -> String {
        language_label(self.lcid, &self.language)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AlarmDiff {
    pub in_both: usize,
    pub only_a: usize,
    pub only_b: usize,
    pub trigger_differs: usize,
    pub acknowledge_differs: usize,
    pub text_differs: usize,
    pub spaces_only: usize,
    pub not_understood_a: usize,
    pub not_understood_b: usize,
    pub only_a_rows: Vec<AlarmRow>,
    pub only_b_rows: Vec<AlarmRow>,
    pub trigger_rows: Vec<AlarmFieldDiff>,
    pub acknowledge_rows: Vec<AlarmFieldDiff>,
    pub text_rows: Vec<AlarmTextDiff>,
    pub spaces_only_rows: Vec<AlarmTextDiff>,
}

fn alarm_row(alarm: &Alarm) -> AlarmRow {
    AlarmRow {
        number: alarm.number,
        trigger: alarm.trigger.as_ref().map(AlarmBitAddress::label),
        acknowledge: alarm.acknowledge.as_ref().map(AlarmBitAddress::label),
        texts: text_rows(&alarm.texts),
    }
}

fn bits_differ(a: &Option<AlarmBitAddress>, b: &Option<AlarmBitAddress>) -> bool {
    match (a, b) {
        (Some(left), Some(right)) => left.differs(right),
        (None, None) => false,
        _ => true,
    }
}

fn normalize_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn alarm_groups(alarms: &[Alarm]) -> BTreeMap<i64, Vec<&Alarm>> {
    let mut groups: BTreeMap<i64, Vec<&Alarm>> = BTreeMap::new();
    for alarm in alarms.iter().filter(|alarm| alarm.understood) {
        groups.entry(alarm.number).or_default().push(alarm);
    }
    groups
}

fn compare_alarm_pair(
    number: i64,
    aa: &Alarm,
    bb: &Alarm,
    trigger_rows: &mut Vec<AlarmFieldDiff>,
    acknowledge_rows: &mut Vec<AlarmFieldDiff>,
    text_diffs: &mut Vec<AlarmTextDiff>,
    spaces_only_rows: &mut Vec<AlarmTextDiff>,
) {
    if bits_differ(&aa.trigger, &bb.trigger) {
        trigger_rows.push(AlarmFieldDiff {
            number,
            a: aa.trigger.as_ref().map(AlarmBitAddress::label),
            b: bb.trigger.as_ref().map(AlarmBitAddress::label),
        });
    }
    if bits_differ(&aa.acknowledge, &bb.acknowledge) {
        acknowledge_rows.push(AlarmFieldDiff {
            number,
            a: aa.acknowledge.as_ref().map(AlarmBitAddress::label),
            b: bb.acknowledge.as_ref().map(AlarmBitAddress::label),
        });
    }
    let at = texts_by_language(&aa.texts);
    let bt = texts_by_language(&bb.texts);
    let keys: BTreeSet<String> = at.keys().chain(bt.keys()).cloned().collect();
    for key in keys {
        let left = at.get(&key).copied();
        let right = bt.get(&key).copied();
        match (left, right) {
            (Some(l), Some(r)) if l.text == r.text => {}
            (Some(l), Some(r)) => {
                let row = AlarmTextDiff {
                    number,
                    lcid: l.lcid.or(r.lcid),
                    language: l.language.clone(),
                    a: Some(l.text.clone()),
                    b: Some(r.text.clone()),
                };
                if normalize_spaces(&l.text) == normalize_spaces(&r.text) {
                    spaces_only_rows.push(row);
                } else {
                    text_diffs.push(row);
                }
            }
            (l, r) => {
                let sample = l.or(r).unwrap();
                text_diffs.push(AlarmTextDiff {
                    number,
                    lcid: sample.lcid,
                    language: sample.language.clone(),
                    a: l.map(|text| text.text.clone()),
                    b: r.map(|text| text.text.clone()),
                });
            }
        }
    }
}

pub(super) fn compare_alarms(a: &Model, b: &Model) -> AlarmDiff {
    let a_groups = alarm_groups(&a.alarms);
    let b_groups = alarm_groups(&b.alarms);
    let numbers: BTreeSet<i64> = a_groups.keys().chain(b_groups.keys()).copied().collect();
    let mut only_a_rows = Vec::new();
    let mut only_b_rows = Vec::new();
    let mut trigger_rows = Vec::new();
    let mut acknowledge_rows = Vec::new();
    let mut text_diffs = Vec::new();
    let mut spaces_only_rows = Vec::new();
    let mut in_both = 0usize;
    for number in numbers {
        let left = a_groups.get(&number).map_or(&[][..], Vec::as_slice);
        let right = b_groups.get(&number).map_or(&[][..], Vec::as_slice);
        let common = left.len().min(right.len());
        for (&aa, &bb) in left.iter().zip(right.iter()).take(common) {
            in_both += 1;
            compare_alarm_pair(
                number,
                aa,
                bb,
                &mut trigger_rows,
                &mut acknowledge_rows,
                &mut text_diffs,
                &mut spaces_only_rows,
            );
        }
        for alarm in &left[common..] {
            only_a_rows.push(alarm_row(alarm));
        }
        for alarm in &right[common..] {
            only_b_rows.push(alarm_row(alarm));
        }
    }
    AlarmDiff {
        in_both,
        only_a: only_a_rows.len(),
        only_b: only_b_rows.len(),
        trigger_differs: trigger_rows.len(),
        acknowledge_differs: acknowledge_rows.len(),
        text_differs: text_diffs.len(),
        spaces_only: spaces_only_rows.len(),
        not_understood_a: super::not_understood_count(a, "alarm"),
        not_understood_b: super::not_understood_count(b, "alarm"),
        only_a_rows,
        only_b_rows,
        trigger_rows,
        acknowledge_rows,
        text_rows: text_diffs,
        spaces_only_rows,
    }
}
