//! What two panel backups both hold besides tags, alarms and text lists:
//! screens (paired by number, then name), limits and recipes.

use super::super::model::{
    Limit, Model, Recipe, Screen, WidgetModel, WidgetTagModel, language_label,
};
use super::common::FieldPair;
use super::matching::{differing_fields, match_items, optional};
use serde::Serialize;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Debug, Clone, Serialize)]
pub struct ScreenRow {
    pub number: Option<u32>,
    pub name: String,
    pub width: u16,
    pub height: u16,
    pub widgets: usize,
}

impl ScreenRow {
    pub(crate) fn who(&self) -> String {
        match self.number {
            Some(number) => format!("{number} {name}", name = self.name),
            None => self.name.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenFieldDiff {
    pub number: Option<u32>,
    pub name: String,
    pub fields: Vec<FieldPair>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenDiff {
    pub in_both: usize,
    pub only_a: usize,
    pub only_b: usize,
    pub differs: usize,
    pub only_a_rows: Vec<ScreenRow>,
    pub only_b_rows: Vec<ScreenRow>,
    pub differ_rows: Vec<ScreenFieldDiff>,
    #[serde(skip)]
    pub pairs: Vec<(usize, usize)>,
    #[serde(skip)]
    pub widgets_paired_in_order: usize,
    /// Paired widgets as (screen A, widget detail A, screen B, widget detail B).
    #[serde(skip)]
    pub widget_pairs: Vec<(usize, usize, usize, usize)>,
}

fn is_overview_screen(screen: &Screen) -> bool {
    matches!(screen.number, None | Some(0)) && screen.name.eq_ignore_ascii_case("overview")
}

fn screen_keys(screen: &Screen) -> Vec<String> {
    let mut keys = Vec::new();
    if let Some(number) = screen.number {
        keys.push(format!("number:{number}"));
    } else if is_overview_screen(screen) {
        keys.push("number:0".to_owned());
    }
    keys.push(format!("name:{}", screen.name));
    keys
}

const PROJECT_PANEL_WIDGET_KINDS: &[&str] =
    &["VIEW_OUT", "VIEW_IN", "VIEW_COMBOBOX", "VIEW_BUTTONS"];

fn widget_kind_label(widget: &WidgetModel) -> String {
    match &widget.name {
        Some(name) => format!("{} \"{}\"", widget.kind, name),
        None => widget.kind.clone(),
    }
}

fn widget_display_label(a: &WidgetModel, b: &WidgetModel) -> String {
    if a.name.is_some() {
        widget_kind_label(a)
    } else if b.name.is_some() {
        widget_kind_label(b)
    } else {
        a.kind.clone()
    }
}

fn widget_caption_label(widget: &WidgetModel) -> String {
    let mut parts: Vec<(String, String)> = widget
        .captions
        .iter()
        .map(|text| {
            (
                text.key(),
                format!(
                    "{}: {}",
                    language_label(text.lcid, &text.language),
                    text.text.replace('\n', "\\n")
                ),
            )
        })
        .collect();
    parts.sort();
    match parts.is_empty() {
        true => "(none)".to_owned(),
        false => parts
            .into_iter()
            .map(|(_, label)| label)
            .collect::<Vec<_>>()
            .join(" | "),
    }
}

fn widget_caption_label_cross(widget: &WidgetModel) -> String {
    let mut parts: Vec<(String, String)> = widget
        .captions
        .iter()
        .filter(|text| !text.text.is_empty())
        .map(|text| {
            (
                text.key(),
                format!(
                    "{}: {}",
                    language_label(text.lcid, &text.language),
                    text.text.replace('\n', "\\n")
                ),
            )
        })
        .collect();
    parts.sort();
    match parts.is_empty() {
        true => "(none)".to_owned(),
        false => parts
            .into_iter()
            .map(|(_, label)| label)
            .collect::<Vec<_>>()
            .join(" | "),
    }
}

fn widget_caption_parts(widget: &WidgetModel, cross: bool) -> Vec<(String, String, &str)> {
    let mut parts: Vec<(String, String, &str)> = widget
        .captions
        .iter()
        .filter(|text| !cross || !text.text.is_empty())
        .map(|text| {
            (
                text.key(),
                language_label(text.lcid, &text.language),
                text.text.as_str(),
            )
        })
        .collect();
    parts.sort();
    parts
}

fn widget_captions_equal(a: &WidgetModel, b: &WidgetModel, cross: bool) -> bool {
    widget_caption_parts(a, cross) == widget_caption_parts(b, cross)
}

fn widget_layers_equal(a: &WidgetModel, b: &WidgetModel) -> bool {
    match (a.layer, b.layer) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    }
}

fn widget_tag_label(widget: &WidgetModel) -> String {
    widget
        .tag
        .as_ref()
        .map_or_else(|| "none".to_owned(), |tag| tag.label())
}

fn widget_text_list_label(widget: &WidgetModel) -> String {
    let Some(entries) = &widget.text_list else {
        return "none".to_owned();
    };
    let parts: Vec<String> = entries
        .iter()
        .map(|entry| {
            let texts: Vec<String> = entry
                .texts
                .iter()
                .map(|text| format!("{}: {}", text.language, text.text.replace('\n', "\\n")))
                .collect();
            format!("{} [{}]", entry.value, texts.join(", "))
        })
        .collect();
    format!("{} entries: {}", entries.len(), parts.join("; "))
}

fn widget_summary(widget: &WidgetModel, cross: bool) -> String {
    let rect = widget
        .rect
        .as_ref()
        .map_or_else(|| "no position".to_owned(), |rect| rect.label());
    let caption = if cross {
        widget_caption_label_cross(widget)
    } else {
        widget_caption_label(widget)
    };
    let wraps = if widget.wraps.is_empty() {
        String::new()
    } else {
        format!(
            " | wrapper {}",
            widget
                .wraps
                .iter()
                .map(|wrap| wrap.label.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        )
    };
    format!(
        "{} | {} | caption {} | tag {} | text list {}{wraps}",
        widget_kind_label(widget),
        rect,
        caption,
        widget_tag_label(widget),
        widget_text_list_label(widget)
    )
}

fn animation_wrap<'a>(
    widget: &'a WidgetModel,
    kind: &str,
    tag: &str,
) -> Option<&'a super::super::model::WidgetWrapModel> {
    widget
        .wraps
        .iter()
        .find(|wrap| wrap.known && wrap.kind == kind && wrap.tag.as_deref() == Some(tag))
}

fn widget_animation_diffs(a: &WidgetModel, b: &WidgetModel) -> Vec<FieldPair> {
    let mut unread_a = BTreeSet::new();
    let mut unread_b = BTreeSet::new();
    for wrap in &a.wraps {
        if wrap.known && wrap.tag.is_none() {
            unread_a.insert(wrap.kind.clone());
        }
    }
    for wrap in &b.wraps {
        if wrap.known && wrap.tag.is_none() {
            unread_b.insert(wrap.kind.clone());
        }
    }
    let mut excluded = unread_a;
    excluded.extend(unread_b);
    let collect = |widget: &WidgetModel| {
        let mut set: BTreeMap<(String, String), String> = BTreeMap::new();
        for wrap in &widget.wraps {
            if !wrap.known || excluded.contains(&wrap.kind) {
                continue;
            }
            let Some(tag) = &wrap.tag else {
                continue;
            };
            set.entry((wrap.kind.clone(), tag.clone()))
                .or_insert_with(|| wrap.label.clone());
        }
        set
    };
    let left = collect(a);
    let right = collect(b);
    let mut fields = Vec::new();
    if !left.keys().eq(right.keys()) {
        let text = |set: &BTreeMap<(String, String), String>| {
            if set.is_empty() {
                "none".to_owned()
            } else {
                set.values().cloned().collect::<Vec<_>>().join("; ")
            }
        };
        fields.push(FieldPair {
            name: format!("widget {} animations", widget_display_label(a, b)),
            a: text(&left),
            b: text(&right),
        });
    }
    let widget = widget_display_label(a, b);
    for (kind, tag) in left.keys() {
        if !right.contains_key(&(kind.clone(), tag.clone())) {
            continue;
        }
        let (Some(wa), Some(wb)) = (animation_wrap(a, kind, tag), animation_wrap(b, kind, tag))
        else {
            continue;
        };
        if kind == "appearance" {
            let (Some(da), Some(db)) = (&wa.appearance, &wb.appearance) else {
                continue;
            };
            let (
                sclbench_hmi::AppearanceDetail::Known(da),
                sclbench_hmi::AppearanceDetail::Known(db),
            ) = (da, db)
            else {
                continue;
            };
            fields.extend(appearance_detail_diffs(&widget, &wa.label, da, db));
            continue;
        }
        let (Some(da), Some(db)) = (&wa.detail, &wb.detail) else {
            continue;
        };
        match (da, db) {
            (
                sclbench_hmi::AnimationDetail::Visibility(sclbench_hmi::VisibilityDetail::Known(
                    da,
                )),
                sclbench_hmi::AnimationDetail::Visibility(sclbench_hmi::VisibilityDetail::Known(
                    db,
                )),
            ) => fields.extend(visibility_detail_diffs(&widget, tag, da, db)),
            (
                sclbench_hmi::AnimationDetail::Enable(sclbench_hmi::EnableDetail::Known {
                    enabled: true,
                    from: from_a,
                    to: to_a,
                }),
                sclbench_hmi::AnimationDetail::Enable(sclbench_hmi::EnableDetail::Known {
                    enabled: true,
                    from: from_b,
                    to: to_b,
                }),
            ) => {
                if (from_a, to_a) != (from_b, to_b) {
                    fields.push(FieldPair {
                        name: format!("widget {widget} enable by {tag} range"),
                        a: format!("{from_a}..{to_a}"),
                        b: format!("{from_b}..{to_b}"),
                    });
                }
            }
            (
                sclbench_hmi::AnimationDetail::Movement(sclbench_hmi::MovementDetail::Known {
                    from: from_a,
                    to: to_a,
                    dx: dx_a,
                    dy: dy_a,
                }),
                sclbench_hmi::AnimationDetail::Movement(sclbench_hmi::MovementDetail::Known {
                    from: from_b,
                    to: to_b,
                    dx: dx_b,
                    dy: dy_b,
                }),
            ) => {
                if (from_a, to_a) != (from_b, to_b) {
                    fields.push(FieldPair {
                        name: format!("widget {widget} movement by {tag} range"),
                        a: format!("{from_a}..{to_a}"),
                        b: format!("{from_b}..{to_b}"),
                    });
                }
                if (dx_a, dy_a) != (dx_b, dy_b) {
                    fields.push(FieldPair {
                        name: format!("widget {widget} movement by {tag} shift"),
                        a: format!("dx {dx_a}, dy {dy_a}"),
                        b: format!("dx {dx_b}, dy {dy_b}"),
                    });
                }
            }
            _ => {}
        }
    }
    fields
}

fn visibility_state_label(visible: bool) -> &'static str {
    if visible { "visible" } else { "hidden" }
}

fn visibility_detail_diffs(
    widget: &str,
    tag: &str,
    a: &sclbench_hmi::Visibility,
    b: &sclbench_hmi::Visibility,
) -> Vec<FieldPair> {
    let base = format!("widget {widget} visibility by {tag}");
    let mut fields = Vec::new();
    if a.visible != b.visible {
        fields.push(FieldPair {
            name: format!("{base} state"),
            a: visibility_state_label(a.visible).to_owned(),
            b: visibility_state_label(b.visible).to_owned(),
        });
    }
    if (a.from, a.to) != (b.from, b.to) {
        fields.push(FieldPair {
            name: format!("{base} range"),
            a: format!("{}..{}", a.from, a.to),
            b: format!("{}..{}", b.from, b.to),
        });
    }
    fields
}

fn row_attributes(row: &sclbench_hmi::AppearanceRow) -> String {
    format!(
        "foreground {}, background {}, flashing {}",
        row.foreground_label(),
        row.background_label(),
        row.flashing_label()
    )
}

fn appearance_detail_diffs(
    widget: &str,
    label: &str,
    a: &sclbench_hmi::Appearance,
    b: &sclbench_hmi::Appearance,
) -> Vec<FieldPair> {
    let mut fields = Vec::new();
    let base = format!("widget {widget} {label}");
    if a.kind != b.kind {
        fields.push(FieldPair {
            name: format!("{base} type"),
            a: a.kind.label().to_owned(),
            b: b.kind.label().to_owned(),
        });
        return fields;
    }
    let mut used_b = vec![false; b.rows.len()];
    let mut unmatched_a = Vec::new();
    for row_a in &a.rows {
        let matched = b.rows.iter().enumerate().find(|(index, row_b)| {
            !used_b[*index] && row_b.from == row_a.from && row_b.to == row_a.to
        });
        let Some((index, row_b)) = matched else {
            unmatched_a.push(row_a);
            continue;
        };
        used_b[index] = true;
        let mut left = Vec::new();
        let mut right = Vec::new();
        if row_a.foreground != row_b.foreground {
            left.push(format!("foreground {}", row_a.foreground_label()));
            right.push(format!("foreground {}", row_b.foreground_label()));
        }
        if row_a.background != row_b.background {
            left.push(format!("background {}", row_a.background_label()));
            right.push(format!("background {}", row_b.background_label()));
        }
        if row_a.flashing != row_b.flashing {
            left.push(format!("flashing {}", row_a.flashing_label()));
            right.push(format!("flashing {}", row_b.flashing_label()));
        }
        if !left.is_empty() {
            fields.push(FieldPair {
                name: format!("{base}, range {}", row_a.range_label()),
                a: left.join(", "),
                b: right.join(", "),
            });
        }
    }
    let unmatched_b: Vec<_> = b
        .rows
        .iter()
        .enumerate()
        .filter(|(index, _)| !used_b[*index])
        .map(|(_, row)| row)
        .collect();
    let paired = unmatched_a.len().min(unmatched_b.len());
    for index in 0..paired {
        let row_a = unmatched_a[index];
        let row_b = unmatched_b[index];
        fields.push(FieldPair {
            name: base.clone(),
            a: format!("range {}: {}", row_a.range_label(), row_attributes(row_a)),
            b: format!("range {}: {}", row_b.range_label(), row_attributes(row_b)),
        });
    }
    for row in &unmatched_a[paired..] {
        fields.push(FieldPair {
            name: format!("{base}, range {}", row.range_label()),
            a: row_attributes(row),
            b: "none".to_owned(),
        });
    }
    for row in &unmatched_b[paired..] {
        fields.push(FieldPair {
            name: format!("{base}, range {}", row.range_label()),
            a: "none".to_owned(),
            b: row_attributes(row),
        });
    }
    fields
}
fn widget_kinds_compatible(a_kind: &str, b_kind: &str, a_project: bool, cross: bool) -> bool {
    if !cross || a_kind == b_kind {
        return a_kind == b_kind;
    }
    let (project, panel) = if a_project {
        (a_kind, b_kind)
    } else {
        (b_kind, a_kind)
    };
    match project {
        "TextField" => panel == "VIEW_OUT",
        "Button" => panel == "VIEW_BUTTONS",
        "IOField" => matches!(panel, "VIEW_OUT" | "VIEW_IN"),
        "SymbolicIOField" => matches!(panel, "VIEW_COMBOBOX" | "VIEW_OUT"),
        _ => false,
    }
}

fn widget_tags_equal_cross(a: &WidgetTagModel, b: &WidgetTagModel) -> bool {
    if a.name != b.name || a.address != b.address {
        return false;
    }
    a.type_text == b.type_text || a.type_text == "TextList" || b.type_text == "TextList"
}

fn widget_content_equal(
    a: &WidgetModel,
    b: &WidgetModel,
    a_project: bool,
    b_project: bool,
    cross: bool,
) -> bool {
    let captions_equal = widget_captions_equal(a, b, cross);
    let tags_equal = if !a.tag_known || !b.tag_known {
        true
    } else {
        match (&a.tag, &b.tag) {
            (None, None) => true,
            (Some(ta), Some(tb)) if cross => widget_tags_equal_cross(ta, tb),
            (Some(ta), Some(tb)) => ta == tb,
            _ => false,
        }
    };
    let lists_equal = a.text_list == b.text_list
        || (cross && a_project && a.text_list.is_none())
        || (cross && b_project && b.text_list.is_none());
    widget_kinds_compatible(&a.kind, &b.kind, a_project, cross)
        && captions_equal
        && widget_layers_equal(a, b)
        && tags_equal
        && lists_equal
}

const WIDGET_PAIR_BUDGET: usize = 100_000;

fn widget_content_bucket(widget: &WidgetModel, cross: bool, ignore_tags: bool) -> String {
    let captions = widget_caption_parts(widget, cross);
    if ignore_tags {
        if cross {
            format!("cross|captions={captions:?}")
        } else {
            format!(
                "same|kind={}|captions={captions:?}|layer={:?}|list={:?}",
                widget.kind, widget.layer, widget.text_list
            )
        }
    } else if cross {
        let tag = widget
            .tag
            .as_ref()
            .map(|tag| (tag.name.as_str(), tag.address.as_str()));
        format!("cross|captions={captions:?}|tag={tag:?}")
    } else {
        format!(
            "same|kind={}|captions={captions:?}|layer={:?}|tag={:?}|list={:?}",
            widget.kind, widget.layer, widget.tag, widget.text_list
        )
    }
}

fn compare_widgets(
    a_widgets: &[&WidgetModel],
    b_widgets: &[&WidgetModel],
    a_project: bool,
    b_project: bool,
    cross: bool,
) -> (Vec<FieldPair>, usize, Vec<(usize, usize)>) {
    let mut used_a = vec![false; a_widgets.len()];
    let mut used_b = vec![false; b_widgets.len()];
    let mut fields = Vec::new();
    let mut pairs = Vec::new();
    // 1. Identical content at the same position: nothing to report.
    for (ai, wa) in a_widgets.iter().enumerate() {
        if let Some((bi, _)) = b_widgets.iter().enumerate().find(|(bi, wb)| {
            !used_b[*bi]
                && widget_content_equal(wa, wb, a_project, b_project, cross)
                && wa.rect == wb.rect
        }) {
            used_a[ai] = true;
            used_b[bi] = true;
            pairs.push((ai, bi));
        }
    }
    // 2. Same content elsewhere: pair by nearest position (not order) so
    // two identical widgets shifted by a pixel are not reported as swapped.
    // Content groups keep candidate storage bounded; an oversized group is
    // paired in order instead and the incomplete nearest pairing is reported.
    let ignore_tags = a_widgets
        .iter()
        .chain(b_widgets.iter())
        .any(|widget| !widget.tag_known);
    let mut buckets: BTreeMap<String, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for (ai, wa) in a_widgets.iter().enumerate() {
        if !used_a[ai] {
            buckets
                .entry(widget_content_bucket(wa, cross, ignore_tags))
                .or_default()
                .0
                .push(ai);
        }
    }
    for (bi, wb) in b_widgets.iter().enumerate() {
        if !used_b[bi] {
            buckets
                .entry(widget_content_bucket(wb, cross, ignore_tags))
                .or_default()
                .1
                .push(bi);
        }
    }
    let mut candidates: Vec<(usize, usize, usize)> = Vec::new();
    let mut budget = WIDGET_PAIR_BUDGET;
    let mut paired_in_order = 0;
    for (a_indices, b_indices) in buckets.into_values() {
        if a_indices.is_empty() || b_indices.is_empty() {
            continue;
        }
        let product = a_indices.len().saturating_mul(b_indices.len());
        if product > budget {
            let mut next_b = 0;
            for &ai in &a_indices {
                while next_b < b_indices.len() && used_b[b_indices[next_b]] {
                    next_b += 1;
                }
                if used_a[ai] || next_b >= b_indices.len() {
                    continue;
                }
                let wa = a_widgets[ai];
                let Some(offset) = b_indices[next_b..].iter().position(|&bi| {
                    !used_b[bi]
                        && widget_content_equal(wa, b_widgets[bi], a_project, b_project, cross)
                }) else {
                    continue;
                };
                let bi = b_indices[next_b + offset];
                used_a[ai] = true;
                used_b[bi] = true;
                pairs.push((ai, bi));
                paired_in_order += 1;
                let wb = b_widgets[bi];
                let left = wa
                    .rect
                    .as_ref()
                    .map_or_else(|| "none".to_owned(), |rect| rect.label());
                let right = wb
                    .rect
                    .as_ref()
                    .map_or_else(|| "none".to_owned(), |rect| rect.label());
                fields.push(FieldPair {
                    name: format!("widget {} position", widget_display_label(wa, wb)),
                    a: left,
                    b: right,
                });
            }
            continue;
        }
        budget -= product;
        for &ai in &a_indices {
            for &bi in &b_indices {
                if used_a[ai] || used_b[bi] {
                    continue;
                }
                let wa = a_widgets[ai];
                let wb = b_widgets[bi];
                if !widget_content_equal(wa, wb, a_project, b_project, cross) {
                    continue;
                }
                let dist = match (&wa.rect, &wb.rect) {
                    (Some(ra), Some(rb)) => {
                        ra.x1.abs_diff(rb.x1) as usize
                            + ra.y1.abs_diff(rb.y1) as usize
                            + ra.x2.abs_diff(rb.x2) as usize
                            + ra.y2.abs_diff(rb.y2) as usize
                    }
                    _ => usize::MAX,
                };
                candidates.push((dist, ai, bi));
            }
        }
    }
    candidates.sort_unstable();
    for (_, ai, bi) in candidates {
        if used_a[ai] || used_b[bi] {
            continue;
        }
        used_a[ai] = true;
        used_b[bi] = true;
        pairs.push((ai, bi));
        let wa = a_widgets[ai];
        let wb = b_widgets[bi];
        let left = wa
            .rect
            .as_ref()
            .map_or_else(|| "none".to_owned(), |rect| rect.label());
        let right = wb
            .rect
            .as_ref()
            .map_or_else(|| "none".to_owned(), |rect| rect.label());
        fields.push(FieldPair {
            name: format!("widget {} position", widget_display_label(wa, wb)),
            a: left,
            b: right,
        });
    }
    // 3. Same kind at the same position: compare what the model holds.
    for (ai, wa) in a_widgets.iter().enumerate() {
        if used_a[ai] {
            continue;
        }
        if let Some((bi, wb)) = b_widgets.iter().enumerate().find(|(bi, wb)| {
            !used_b[*bi]
                && widget_kinds_compatible(&wa.kind, &wb.kind, a_project, cross)
                && wa.rect == wb.rect
        }) {
            used_a[ai] = true;
            used_b[bi] = true;
            pairs.push((ai, bi));
            let label = widget_display_label(wa, wb);
            let caption_a = if cross {
                widget_caption_label_cross(wa)
            } else {
                widget_caption_label(wa)
            };
            let caption_b = if cross {
                widget_caption_label_cross(wb)
            } else {
                widget_caption_label(wb)
            };
            if !widget_captions_equal(wa, wb, cross) {
                fields.push(FieldPair {
                    name: format!("widget {label} caption"),
                    a: caption_a,
                    b: caption_b,
                });
            }
            if let (Some(layer_a), Some(layer_b)) = (wa.layer, wb.layer)
                && layer_a != layer_b
            {
                fields.push(FieldPair {
                    name: format!("widget {label} layer"),
                    a: layer_a.to_string(),
                    b: layer_b.to_string(),
                });
            }
            if wa.tag_known && wb.tag_known {
                let tag_a = widget_tag_label(wa);
                let tag_b = widget_tag_label(wb);
                let tags_equal = if cross {
                    match (&wa.tag, &wb.tag) {
                        (None, None) => true,
                        (Some(ta), Some(tb)) => widget_tags_equal_cross(ta, tb),
                        _ => false,
                    }
                } else {
                    tag_a == tag_b
                };
                if !tags_equal {
                    fields.push(FieldPair {
                        name: format!("widget {label} tag"),
                        a: tag_a,
                        b: tag_b,
                    });
                }
            }
            let text_list_known = !(cross
                && ((a_project && wa.text_list.is_none())
                    || (b_project && wb.text_list.is_none())));
            let list_a = widget_text_list_label(wa);
            let list_b = widget_text_list_label(wb);
            if text_list_known && list_a != list_b {
                fields.push(FieldPair {
                    name: format!("widget {label} text list"),
                    a: list_a,
                    b: list_b,
                });
            }
        }
    }
    // Animations are compared only for the widget pairs already made.
    for &(ai, bi) in &pairs {
        fields.extend(widget_animation_diffs(a_widgets[ai], b_widgets[bi]));
    }
    // 4. Leftovers: widgets present on one side only.
    for (ai, wa) in a_widgets.iter().enumerate() {
        if !used_a[ai] {
            fields.push(FieldPair {
                name: format!("widget {}", widget_kind_label(wa)),
                a: widget_summary(wa, cross),
                b: "none".to_owned(),
            });
        }
    }
    for (bi, wb) in b_widgets.iter().enumerate() {
        if !used_b[bi] {
            fields.push(FieldPair {
                name: format!("widget {}", widget_kind_label(wb)),
                a: "none".to_owned(),
                b: widget_summary(wb, cross),
            });
        }
    }
    (fields, paired_in_order, pairs)
}

fn comparable_widgets(screen: &Screen, is_panel: bool, cross: bool) -> Vec<&WidgetModel> {
    screen
        .widget_details
        .iter()
        .filter(|widget| {
            !(cross && is_panel && !PROJECT_PANEL_WIDGET_KINDS.contains(&widget.kind.as_str()))
        })
        .collect()
}

fn comparable_indices(screen: &Screen, is_panel: bool, cross: bool) -> Vec<usize> {
    screen
        .widget_details
        .iter()
        .enumerate()
        .filter(|(_, widget)| {
            !(cross && is_panel && !PROJECT_PANEL_WIDGET_KINDS.contains(&widget.kind.as_str()))
        })
        .map(|(index, _)| index)
        .collect()
}

fn effective_screen_row(screen: &Screen, is_panel: bool, cross: bool) -> ScreenRow {
    ScreenRow {
        number: screen.number,
        name: screen.name.clone(),
        width: screen.width,
        height: screen.height,
        widgets: if cross {
            comparable_widgets(screen, is_panel, cross).len()
        } else {
            screen.widgets
        },
    }
}

pub(super) fn unread_layer_widgets(a: &Model, b: &Model, pairs: &[(usize, usize)]) -> usize {
    let a_panel = a.format.is_panel();
    let b_panel = b.format.is_panel();
    if a_panel == b_panel {
        return 0;
    }
    pairs
        .iter()
        .map(|&(ai, bi)| {
            let project_screen = if a_panel {
                &b.screens[bi]
            } else {
                &a.screens[ai]
            };
            comparable_widgets(project_screen, false, true)
                .into_iter()
                .filter(|widget| widget.layer.is_some())
                .count()
        })
        .sum()
}

pub(super) fn ignored_overview_heights(a: &Model, b: &Model, pairs: &[(usize, usize)]) -> usize {
    let cross = a.format.is_panel() != b.format.is_panel();
    if !cross {
        return 0;
    }
    pairs
        .iter()
        .filter(|&&(ai, bi)| {
            let (some_a, some_b) = (&a.screens[ai], &b.screens[bi]);
            is_overview_screen(some_a)
                && is_overview_screen(some_b)
                && some_a.width == some_b.width
                && some_a.height != some_b.height
        })
        .count()
}

pub(super) fn compare_screens(a: &Model, b: &Model) -> ScreenDiff {
    let a_panel = a.format.is_panel();
    let b_panel = b.format.is_panel();
    let cross = a_panel != b_panel;
    let a_project = !a_panel;
    let b_project = !b_panel;
    let widgets_paired_in_order = Cell::new(0);
    let widget_pairs = RefCell::new(Vec::new());
    let matched = match_items(
        &a.screens,
        &b.screens,
        screen_keys,
        screen_keys,
        |sa, sb| {
            let a_indices = comparable_indices(sa, a_panel, cross);
            let b_indices = comparable_indices(sb, b_panel, cross);
            let a_widgets: Vec<&WidgetModel> =
                a_indices.iter().map(|&i| &sa.widget_details[i]).collect();
            let b_widgets: Vec<&WidgetModel> =
                b_indices.iter().map(|&i| &sb.widget_details[i]).collect();
            let number = |number: Option<u32>| {
                number.map_or_else(|| "none".to_owned(), |number| number.to_string())
            };
            // The `.hmi` template/overview screen (`OverView`) stores only the header
            // bar height (e.g. 320x16), whereas the compiled `.fwx` panel reports the
            // full screen height (e.g. 320x240) under `Overview`. Treat casing and
            // height as equivalent for that pair when width matches; widgets are still
            // compared below.
            let overview_cross = cross && is_overview_screen(sa) && is_overview_screen(sb);
            let (num_a, num_b) = if overview_cross {
                ("0".to_owned(), "0".to_owned())
            } else {
                (number(sa.number), number(sb.number))
            };
            let name_a = if overview_cross {
                sa.name.to_ascii_lowercase()
            } else {
                sa.name.clone()
            };
            let name_b = if overview_cross {
                sb.name.to_ascii_lowercase()
            } else {
                sb.name.clone()
            };
            let mut pairs = vec![("number", num_a, num_b), ("name", name_a, name_b)];
            if sa.size_known && sb.size_known {
                let (size_a, size_b) = if overview_cross && sa.width == sb.width {
                    (format!("{}x*", sa.width), format!("{}x*", sb.width))
                } else {
                    (
                        format!("{}x{}", sa.width, sa.height),
                        format!("{}x{}", sb.width, sb.height),
                    )
                };
                pairs.push(("size", size_a, size_b));
            }
            pairs.push((
                "widgets",
                if cross { a_widgets.len() } else { sa.widgets }.to_string(),
                if cross { b_widgets.len() } else { sb.widgets }.to_string(),
            ));
            let mut fields = differing_fields(pairs);
            let (widget_fields, in_order, local_pairs) =
                compare_widgets(&a_widgets, &b_widgets, a_project, b_project, cross);
            widgets_paired_in_order.set(widgets_paired_in_order.get() + in_order);
            if !local_pairs.is_empty() {
                let ai = a.screens.iter().position(|s| std::ptr::eq(s, sa));
                let bi = b.screens.iter().position(|s| std::ptr::eq(s, sb));
                if let (Some(ai), Some(bi)) = (ai, bi) {
                    let mut all = widget_pairs.borrow_mut();
                    for (wa, wb) in local_pairs {
                        all.push((ai, a_indices[wa], bi, b_indices[wb]));
                    }
                }
            }
            fields.extend(widget_fields);
            (!fields.is_empty()).then(|| ScreenFieldDiff {
                number: sa.number.or(sb.number),
                name: sa.name.clone(),
                fields,
            })
        },
        |sa| effective_screen_row(sa, a_panel, cross),
        |sb| effective_screen_row(sb, b_panel, cross),
    );
    ScreenDiff {
        in_both: matched.in_both,
        only_a: matched.only_a.len(),
        only_b: matched.only_b.len(),
        differs: matched.differs.len(),
        only_a_rows: matched.only_a,
        only_b_rows: matched.only_b,
        differ_rows: matched.differs,
        pairs: matched.pairs,
        widgets_paired_in_order: widgets_paired_in_order.get(),
        widget_pairs: widget_pairs.into_inner(),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LimitRow {
    pub name: Option<String>,
    pub tag: Option<String>,
    pub address: Option<String>,
    pub value_type: u32,
    pub min: u32,
    pub max: u32,
    pub range: String,
    pub auth_level: Option<u32>,
}

impl LimitRow {
    pub(crate) fn who(&self) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| self.tag.clone().unwrap_or_else(|| "?".to_owned()))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LimitFieldDiff {
    pub name: Option<String>,
    pub fields: Vec<FieldPair>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LimitDiff {
    pub in_both: usize,
    pub only_a: usize,
    pub only_b: usize,
    pub only_in_project: usize,
    pub differs: usize,
    pub only_a_rows: Vec<LimitRow>,
    pub only_b_rows: Vec<LimitRow>,
    pub only_in_project_rows: Vec<LimitRow>,
    pub differ_rows: Vec<LimitFieldDiff>,
}

fn limits_equal(la: &Limit, lb: &Limit) -> bool {
    la.tag == lb.tag
        && la.address == lb.address
        && la.value_type == lb.value_type
        && la.min == lb.min
        && la.max == lb.max
        && la.range == lb.range
        && la.auth_level == lb.auth_level
}

fn limit_residual_key(limit: &Limit) -> Option<String> {
    match (&limit.tag, &limit.address) {
        (Some(tag), _) => Some(format!("tag:{tag}")),
        (None, Some(address)) => Some(format!("address:{address}")),
        (None, None) => None,
    }
}

fn limit_row(limit: &Limit) -> LimitRow {
    LimitRow {
        name: limit.name.clone(),
        tag: limit.tag.clone(),
        address: limit.address.clone(),
        value_type: limit.value_type,
        min: limit.min,
        max: limit.max,
        range: limit.range.clone(),
        auth_level: limit.auth_level,
    }
}

fn limit_diff_row(la: &Limit, lb: &Limit) -> LimitFieldDiff {
    let auth =
        |value: Option<u32>| value.map_or_else(|| "none".to_owned(), |value| value.to_string());
    let fields = differing_fields([
        ("tag", optional(&la.tag), optional(&lb.tag)),
        ("address", optional(&la.address), optional(&lb.address)),
        (
            "value_type",
            la.value_type.to_string(),
            lb.value_type.to_string(),
        ),
        ("range", la.range.clone(), lb.range.clone()),
        ("auth_level", auth(la.auth_level), auth(lb.auth_level)),
    ]);
    LimitFieldDiff {
        name: la
            .name
            .clone()
            .or_else(|| lb.name.clone())
            .or_else(|| la.tag.clone())
            .or_else(|| lb.tag.clone()),
        fields,
    }
}

fn limit_value_text_equal(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    matches!(
        (a.parse::<f64>(), b.parse::<f64>()),
        (Ok(x), Ok(y)) if x == y
    )
}

fn cross_limits(model: &Model) -> Vec<&Limit> {
    if !model.format.is_panel() {
        return model.limits.iter().collect();
    }
    let mut seen = HashSet::new();
    model
        .limits
        .iter()
        .filter(|limit| {
            let identity = (
                limit.tag.clone(),
                limit.address.clone(),
                limit.min_text.clone(),
                limit.max_text.clone(),
            );
            seen.insert(identity)
        })
        .collect()
}

fn limit_diff_row_cross(la: &Limit, lb: &Limit) -> LimitFieldDiff {
    let fields = differing_fields([
        ("tag", optional(&la.tag), optional(&lb.tag)),
        ("address", optional(&la.address), optional(&lb.address)),
        ("range", la.range.clone(), lb.range.clone()),
    ]);
    LimitFieldDiff {
        name: la
            .name
            .clone()
            .or_else(|| lb.name.clone())
            .or_else(|| la.tag.clone())
            .or_else(|| lb.tag.clone()),
        fields,
    }
}

fn compare_limits_cross(a: &Model, b: &Model) -> LimitDiff {
    let lists: Vec<Vec<&Limit>> = vec![cross_limits(a), cross_limits(b)];
    let a_limits = &lists[0];
    let b_limits = &lists[1];
    let mut used_a = vec![false; a_limits.len()];
    let mut used_b = vec![false; b_limits.len()];
    let mut in_both = 0usize;
    let mut differ_rows = Vec::new();
    for (ai, la) in a_limits.iter().enumerate() {
        let found = b_limits.iter().enumerate().find(|(bi, lb)| {
            !used_b[*bi]
                && la.tag.is_some()
                && la.tag == lb.tag
                && limit_value_text_equal(&la.min_text, &lb.min_text)
                && limit_value_text_equal(&la.max_text, &lb.max_text)
        });
        if let Some((bi, lb)) = found {
            used_a[ai] = true;
            used_b[bi] = true;
            in_both += 1;
            let row = limit_diff_row_cross(la, lb);
            if !row.fields.is_empty() {
                differ_rows.push(row);
            }
        }
    }
    // Remaining pairs with the same tag, then the same address, are the same
    // limit with a changed value or unresolved bound.
    for key_kind in 0..2 {
        let key = |limit: &Limit| -> Option<String> {
            if key_kind == 0 {
                limit.tag.as_ref().map(|tag| format!("tag:{tag}"))
            } else {
                match (&limit.tag, &limit.address) {
                    (Some(_), _) => None,
                    (None, Some(address)) => Some(format!("address:{address}")),
                    (None, None) => None,
                }
            }
        };
        let mut groups: BTreeMap<String, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
        for (ai, la) in a_limits.iter().enumerate() {
            if used_a[ai] {
                continue;
            }
            if let Some(key) = key(la) {
                groups.entry(key).or_default().0.push(ai);
            }
        }
        for (bi, lb) in b_limits.iter().enumerate() {
            if used_b[bi] {
                continue;
            }
            if let Some(key) = key(lb) {
                groups.entry(key).or_default().1.push(bi);
            }
        }
        for (_, (left, right)) in groups {
            for (la_index, lb_index) in left.iter().zip(right.iter()) {
                used_a[*la_index] = true;
                used_b[*lb_index] = true;
                in_both += 1;
                differ_rows.push(limit_diff_row_cross(
                    a_limits[*la_index],
                    b_limits[*lb_index],
                ));
            }
        }
    }
    let mut only_a_rows: Vec<LimitRow> = a_limits
        .iter()
        .enumerate()
        .filter(|(index, _)| !used_a[*index])
        .map(|(_, limit)| limit_row(limit))
        .collect();
    let mut only_b_rows: Vec<LimitRow> = b_limits
        .iter()
        .enumerate()
        .filter(|(index, _)| !used_b[*index])
        .map(|(_, limit)| limit_row(limit))
        .collect();
    // Limits of tags found on no screen that was read, on either side, are
    // listed apart and named under `not compared`: neither equal nor different.
    // In six project/panel pairs all 46 limits missing from the panel are of
    // such tags, but it is no compiler rule: three panels hold limits of two
    // such tags. Kinds the reader skips may also use the tag.
    let mut only_in_project_rows = Vec::new();
    if a.format.is_panel() != b.format.is_panel() {
        let mut screen_tags: HashSet<&str> = HashSet::new();
        for model in [a, b] {
            for screen in &model.screens {
                for widget in &screen.widget_details {
                    if let Some(tag) = &widget.tag {
                        screen_tags.insert(tag.name.as_str());
                    }
                }
            }
        }
        let target = if !a.format.is_panel() {
            &mut only_a_rows
        } else {
            &mut only_b_rows
        };
        let mut kept = Vec::with_capacity(target.len());
        for row in target.drain(..) {
            let unused = row
                .tag
                .as_deref()
                .is_some_and(|tag| !screen_tags.contains(tag));
            if unused {
                only_in_project_rows.push(row);
            } else {
                kept.push(row);
            }
        }
        *target = kept;
    }
    LimitDiff {
        in_both,
        only_a: only_a_rows.len(),
        only_b: only_b_rows.len(),
        only_in_project: only_in_project_rows.len(),
        differs: differ_rows.len(),
        only_a_rows,
        only_b_rows,
        only_in_project_rows,
        differ_rows,
    }
}

pub(super) fn compare_limits(a: &Model, b: &Model) -> LimitDiff {
    if !(a.format.is_panel() && b.format.is_panel()) {
        return compare_limits_cross(a, b);
    }
    let mut used_a = vec![false; a.limits.len()];
    let mut used_b = vec![false; b.limits.len()];
    let mut in_both = 0usize;
    let mut differ_rows = Vec::new();
    for (ai, la) in a.limits.iter().enumerate() {
        if let Some((bi, _)) = b
            .limits
            .iter()
            .enumerate()
            .find(|(bi, lb)| !used_b[*bi] && limits_equal(la, lb))
        {
            used_a[ai] = true;
            used_b[bi] = true;
            in_both += 1;
        }
    }
    let mut groups: BTreeMap<String, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for (ai, la) in a.limits.iter().enumerate() {
        if used_a[ai] {
            continue;
        }
        if let Some(key) = limit_residual_key(la) {
            groups.entry(key).or_default().0.push(ai);
        }
    }
    for (bi, lb) in b.limits.iter().enumerate() {
        if used_b[bi] {
            continue;
        }
        if let Some(key) = limit_residual_key(lb) {
            groups.entry(key).or_default().1.push(bi);
        }
    }
    for (_, (left, right)) in groups {
        for (la_index, lb_index) in left.iter().zip(right.iter()) {
            used_a[*la_index] = true;
            used_b[*lb_index] = true;
            in_both += 1;
            differ_rows.push(limit_diff_row(&a.limits[*la_index], &b.limits[*lb_index]));
        }
    }
    let only_a_rows: Vec<LimitRow> = a
        .limits
        .iter()
        .enumerate()
        .filter(|(index, _)| !used_a[*index])
        .map(|(_, limit)| limit_row(limit))
        .collect();
    let only_b_rows: Vec<LimitRow> = b
        .limits
        .iter()
        .enumerate()
        .filter(|(index, _)| !used_b[*index])
        .map(|(_, limit)| limit_row(limit))
        .collect();
    LimitDiff {
        in_both,
        only_a: only_a_rows.len(),
        only_b: only_b_rows.len(),
        differs: differ_rows.len(),
        only_a_rows,
        only_b_rows,
        only_in_project: 0,
        only_in_project_rows: Vec::new(),
        differ_rows,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RecipeRow {
    pub element: String,
    pub tag: Option<String>,
    pub address: Option<String>,
    #[serde(rename = "type")]
    pub type_text: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecipeFieldDiff {
    pub element: String,
    pub fields: Vec<FieldPair>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecipeDiff {
    pub in_both: usize,
    pub only_a: usize,
    pub only_b: usize,
    pub differs: usize,
    pub only_a_rows: Vec<RecipeRow>,
    pub only_b_rows: Vec<RecipeRow>,
    pub differ_rows: Vec<RecipeFieldDiff>,
}

fn recipe_row(recipe: &Recipe) -> RecipeRow {
    RecipeRow {
        element: recipe.element.clone(),
        tag: recipe.tag.clone(),
        address: recipe.address.clone(),
        type_text: recipe.type_text.clone(),
    }
}

pub(super) fn compare_recipes(a: &Model, b: &Model) -> RecipeDiff {
    let matched = match_items(
        &a.recipes,
        &b.recipes,
        |recipe| vec![recipe.element.clone()],
        |recipe| vec![recipe.element.clone()],
        |ra, rb| {
            let fields = differing_fields([
                ("tag", optional(&ra.tag), optional(&rb.tag)),
                ("address", optional(&ra.address), optional(&rb.address)),
                ("type", optional(&ra.type_text), optional(&rb.type_text)),
            ]);
            (!fields.is_empty()).then(|| RecipeFieldDiff {
                element: ra.element.clone(),
                fields,
            })
        },
        recipe_row,
        recipe_row,
    );
    RecipeDiff {
        in_both: matched.in_both,
        only_a: matched.only_a.len(),
        only_b: matched.only_b.len(),
        differs: matched.differs.len(),
        only_a_rows: matched.only_a,
        only_b_rows: matched.only_b,
        differ_rows: matched.differs,
    }
}
