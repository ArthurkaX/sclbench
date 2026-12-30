//! `sclbench hmi dump FILE --out DIR`: writes a readable engineering folder
//! for one WinCC flexible `PDATA.FWX` (or OP277 `.psb` / `.sclb` panel):
//! `INDEX.md`, `tags.md`, `screens.md`, `events.md`, `alarms.md`,
//! `text_lists.md`, `image_lists.md` (when image lists exist), `recipes.md`
//! (when recipes exist), `xref.md`, and extracted `pictures/*.bmp`. Security
//! sections are never read or written.

use crate::exit::Failure;
use crate::hmi::show;
use sclbench_hmi::{
    Action, AreaPointerKind, ImageList, KeyBinding, Pdata, Screen, WidgetTag, nearby_label,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

pub fn run(file: &Path, panel: Option<&str>, out_dir: &Path) -> Result<(), Failure> {
    if crate::hmi::is_store(file) {
        for name in crate::hmi::kept_project_names(file)? {
            if panel != Some(name.as_str()) {
                eprintln!("note\t{}", crate::hmi::kept_project_note(&name, "dump"));
            }
        }
    }
    let pdata = show::load_pdata(file, panel)?;
    write_dump(&pdata, file, out_dir)
}

/// Said above every table of key actions: the link from a key to what it does
/// comes from the file's structure alone.
const INFERRED_NOTE: &str = "Keys and actions are inferred from the panel file's structure, not confirmed against a source project.";

/// `Action::summary` with the names of the screens it opens.
fn action_text(action: &Action, screen_name: &impl Fn(u32) -> Option<String>) -> String {
    match action {
        Action::ActivateScreen { screen_number } => match screen_name(*screen_number) {
            Some(name) => format!("ActivateScreen({screen_number}: {name})"),
            None => action.summary(),
        },
        Action::List(items) => items
            .iter()
            .map(|item| action_text(item, screen_name))
            .collect::<Vec<_>>()
            .join("; "),
        Action::Protected { level, inner } => {
            format!(
                "Protected(level={level}, {})",
                action_text(inner, screen_name)
            )
        }
        other => other.summary(),
    }
}

/// The image list a widget shows: by its SYMB index, or by its bound tag.
fn widget_image_list<'a>(pdata: &'a Pdata, tag: &WidgetTag) -> Option<&'a ImageList> {
    if let Some(index) = tag.symb_index
        && let Some(list) = pdata.image_lists.iter().find(|list| list.index == index)
    {
        return Some(list);
    }
    let tag_index = pdata
        .tags
        .iter()
        .position(|candidate| candidate.name == tag.name && candidate.address == tag.address)?;
    pdata
        .image_lists
        .iter()
        .find(|list| list.tag == Some(tag_index))
}

/// Compact picture names of an image list, using `#index` for missing ones.
fn image_list_text(pdata: &Pdata, list: &ImageList) -> String {
    let mut seen = Vec::new();
    for entry in &list.entries {
        if !seen.contains(&entry.picture_index) {
            seen.push(entry.picture_index);
        }
    }
    let names: Vec<String> = seen
        .into_iter()
        .map(|picture_index| {
            pdata
                .pictures
                .iter()
                .find(|picture| picture.index == usize::from(picture_index))
                .map_or_else(
                    || format!("#{picture_index}"),
                    |picture| {
                        format!(
                            "pic_{:03}_{}x{}.bmp",
                            picture.index, picture.width, picture.height
                        )
                    },
                )
        })
        .collect();
    format!("[{}]", names.join(", "))
}

/// A dump goes into a new or empty folder: over another one, files of two
/// panels (or an export's own INDEX.md) would be mixed or lost.
fn create_out_dir(dir: &Path) -> Result<(), Failure> {
    fs::create_dir_all(dir)
        .map_err(|e| Failure::input(format!("create {}: {e}", dir.display())))?;
    let mut entries =
        fs::read_dir(dir).map_err(|e| Failure::input(format!("read {}: {e}", dir.display())))?;
    if entries.next().is_some() {
        return Err(Failure::input(format!(
            "{}: not empty; dump into an empty or new directory",
            dir.display()
        )));
    }
    Ok(())
}

pub fn write_dump(pdata: &Pdata, source: &Path, out_dir: &Path) -> Result<(), Failure> {
    create_out_dir(out_dir)?;
    let pic_dir = out_dir.join("pictures");
    let mut pic_count = 0usize;
    if !pdata.pictures.is_empty() {
        fs::create_dir_all(&pic_dir)
            .map_err(|e| Failure::input(format!("create {}: {e}", pic_dir.display())))?;
        for pic in &pdata.pictures {
            if let Some(bmp) = pic.to_bmp() {
                let path = pic_dir.join(format!(
                    "pic_{:03}_{}x{}.bmp",
                    pic.index, pic.width, pic.height
                ));
                fs::write(&path, bmp)
                    .map_err(|e| Failure::input(format!("write {}: {e}", path.display())))?;
                pic_count += 1;
            }
        }
    }

    let screen_by_index: BTreeMap<usize, &Screen> =
        pdata.screens.iter().map(|s| (s.index, s)).collect();
    let resolve_screen = |num: u32| -> Option<String> {
        let &idx = pdata.screen_numbers.get(&num)?;
        screen_by_index.get(&idx).map(|s| s.name.clone())
    };
    let fmt_action = |act: &Action| action_text(act, &resolve_screen);

    // Count decoded / security_skipped / unknown actions across all bindings.
    let (mut act_decoded, mut act_sec, mut act_unknown) = (0usize, 0usize, 0usize);
    let mut count_act = |act: &Action| {
        let mut stack = vec![act];
        while let Some(a) = stack.pop() {
            match a {
                Action::List(items) => stack.extend(items.iter()),
                Action::Protected { inner, .. } => stack.push(inner),
                Action::SecuritySkipped { .. } => act_sec += 1,
                Action::Other { .. } => act_unknown += 1,
                _ => act_decoded += 1,
            }
        }
    };
    for kb in &pdata.events.global {
        for a in &kb.actions {
            count_act(a);
        }
    }
    for se in &pdata.events.by_screen {
        for kb in &se.bindings {
            for a in &kb.actions {
                count_act(a);
            }
        }
    }

    // Write neutral wireframe SVGs (no invented colours/fonts) for each screen.
    let svg_dir = out_dir.join("screens_svg");
    fs::create_dir_all(&svg_dir)
        .map_err(|e| Failure::input(format!("create {}: {e}", svg_dir.display())))?;
    for s in &pdata.screens {
        let safe_name: String = s
            .name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let svg_path = svg_dir.join(format!("scr_{:02}_{safe_name}.svg", s.index));
        write_file(&svg_path, &render_screen_svg(s))?;
    }

    // INDEX.md
    let mut index = String::new();
    let _ = writeln!(index, "# HMI Dump: {}", pdata.device);
    let _ = writeln!(index);
    let _ = writeln!(index, "- Source: `{}`", source.display());
    let _ = writeln!(
        index,
        "- Languages: {}",
        pdata
            .languages
            .iter()
            .map(|l| format!(
                "0x{l:04x} ({})",
                sclbench_hmi::lcid_name(*l).unwrap_or("unknown")
            ))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(index, "- Strings: {}", pdata.string_count);
    let _ = writeln!(index, "- Tags: {}", pdata.tags.len());
    let _ = writeln!(
        index,
        "- Screens: {} ({} SVGs)",
        pdata.screens.len(),
        pdata.screens.len()
    );
    let _ = writeln!(
        index,
        "- Global key bindings: {}",
        pdata.events.global.len()
    );
    let _ = writeln!(
        index,
        "- Per-screen key tables: {}",
        pdata.events.by_screen.len()
    );
    let _ = writeln!(
        index,
        "- Key actions: decoded={act_decoded}, security_skipped={act_sec}, unknown={act_unknown}"
    );
    let _ = writeln!(index, "- Alarms: {}", pdata.alarms.len());
    let _ = writeln!(index, "- Text lists: {}", pdata.text_lists.len());
    let _ = writeln!(index, "- Image lists: {}", pdata.image_lists.len());
    let _ = writeln!(index, "- Limits: {}", pdata.limits.len());
    let _ = writeln!(index, "- Dynamic links: {}", pdata.dynamic_links.len());
    let _ = writeln!(index, "- Recipes: {}", pdata.recipes.len());
    let _ = writeln!(index, "- Connections: {}", pdata.connections.len());
    let leds: Vec<_> = pdata
        .area_pointers
        .iter()
        .filter(|pointer| pointer.kind == AreaPointerKind::Led)
        .collect();
    let _ = writeln!(index, "- LED assignments: {}", leds.len());
    let _ = writeln!(index, "- Pictures extracted: {pic_count} BMP");
    let _ = writeln!(
        index,
        "- Skipped records: {}",
        pdata.skipped.len() + pdata.skipped_extras.len()
    );
    for record in pdata.skipped.iter().chain(&pdata.skipped_extras) {
        let _ = writeln!(
            index,
            "  - {}[{}]: {}",
            record.section, record.index, record.reason
        );
    }
    let _ = writeln!(
        index,
        "- Security sections: `SECURITY_UNIT` and `FUNC_SETPASSWOR` are **skipped, never read**; from `SECURITY_MONITO` only the access level and target action are extracted"
    );
    let _ = writeln!(index);
    let _ = writeln!(index, "## Confidence legend");
    let _ = writeln!(
        index,
        "- **direct**: tag names, addresses and types, screen names and coordinates, alarm texts and triggers: read from fields of this panel file."
    );
    let _ = writeln!(
        index,
        "- **inferred, not confirmed**: which key runs which action (key names, press/release, `ActivateScreen`, `SetBit`/`ResetBit`, `SetValue`, the other functions), screen numbers, limits, nearby labels: derived from the structure of several OP277 panels. Check them on the panel or in its source project before relying on them."
    );
    let _ = writeln!(
        index,
        "- **unknown**: `CFG` internals, unmapped `FUNC_SETSYSVAR` opcodes ({act_unknown} actions), `ADAPTDYNATTRIBU` triple constants, `VIEW_*` colours/fonts/visibility flags, WinCC flexible source scripts."
    );
    let _ = writeln!(index);
    let _ = writeln!(index, "## Files");
    let _ = writeln!(
        index,
        "- [tags.md](tags.md) — PLC/HMI tags, types, scaling, limits"
    );
    let _ = writeln!(
        index,
        "- [screens.md](screens.md) — screens, widgets, coordinates, bindings, softkeys"
    );
    let _ = writeln!(
        index,
        "- `screens_svg/` — {} neutral wireframe SVGs (coordinates/captions/tags; no invented colours or fonts)",
        pdata.screens.len()
    );
    let _ = writeln!(
        index,
        "- [events.md](events.md) — global and per-screen OP277 key actions"
    );
    let _ = writeln!(
        index,
        "- [alarms.md](alarms.md) — alarms with trigger/ack addresses and texts"
    );
    let _ = writeln!(
        index,
        "- [text_lists.md](text_lists.md) — text lists, entries and their texts in every language"
    );
    if !pdata.image_lists.is_empty() {
        let _ = writeln!(
            index,
            "- [image_lists.md](image_lists.md) — image lists and their PICTURE references"
        );
    }
    if !pdata.recipes.is_empty() {
        let _ = writeln!(
            index,
            "- [recipes.md](recipes.md) — recipes (elements) and their tags"
        );
    }
    let _ = writeln!(
        index,
        "- [xref.md](xref.md) — cross-references: PLC address -> screen -> object/key -> action/alarm"
    );
    if pic_count > 0 {
        let _ = writeln!(index, "- `pictures/` — {pic_count} extracted BMP images");
    }
    if !pdata.connections.is_empty() {
        let _ = writeln!(index);
        let _ = writeln!(index, "## Connections ({})\n", pdata.connections.len());
        let _ = writeln!(
            index,
            "| Name | Device | Network | PLC address | Rack | Slot |"
        );
        let _ = writeln!(index, "|---|---:|---:|---:|---:|---:|");
        for c in &pdata.connections {
            let _ = writeln!(
                index,
                "| `{}` | {} | {} | {} | {} | {} |",
                md_cell(&c.name),
                c.device_index,
                c.network_type,
                c.plc_address,
                c.rack,
                c.slot
            );
        }
    }
    if !leds.is_empty() {
        let _ = writeln!(index);
        let _ = writeln!(index, "## LED assignments ({})\n", leds.len());
        let _ = writeln!(index, "| # | Name | Tag | Address |");
        let _ = writeln!(index, "|---:|---|---|---|");
        for pointer in &leds {
            let tag = pointer.tag.and_then(|i| pdata.tags.get(i));
            let name = tag.map_or_else(|| "-".into(), |t| format!("`{}`", md_cell(&t.name)));
            let address = tag.map_or_else(|| "-".into(), |t| format!("`{}`", t.address));
            let _ = writeln!(
                index,
                "| {} | {} | {name} | {address} |",
                pointer.index,
                md_cell(&pointer.name)
            );
        }
    }
    if !pdata.system_areas.is_empty() {
        let _ = writeln!(index);
        let _ = writeln!(
            index,
            "## System area pointers (inferred) ({})\n",
            pdata.system_areas.len()
        );
        let _ = writeln!(index, "| Source | Record | Name | Address |");
        let _ = writeln!(index, "|---|---:|---|---|");
        for pointer in &pdata.system_areas {
            let name = pointer
                .name
                .as_deref()
                .map(|name| format!("`{}`", md_cell(name)))
                .unwrap_or_else(|| "-".into());
            let _ = writeln!(
                index,
                "| {} | {} | {name} | `{}` |",
                pointer.source, pointer.record_index, pointer.address
            );
        }
    }
    write_file(&out_dir.join("INDEX.md"), &index)?;

    // tags.md
    let mut tags_md = String::new();
    let _ = writeln!(tags_md, "# Tags ({})\n", pdata.tags.len());
    let _ = writeln!(
        tags_md,
        "| # | Name | Address | Type | Cycle (ms) | Auth | Limits (inferred) |"
    );
    let _ = writeln!(tags_md, "|---:|---|---|---|---:|---|---|");
    let mut limits_by_tag: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for lim in &pdata.limits {
        if let Some(ti) = lim.tag {
            let entry = limits_by_tag.entry(ti).or_default();
            let mut range = lim.range_text();
            if let Some(level) = lim.auth_level {
                range.push_str(&format!(" (level={level})"));
            }
            if !entry.contains(&range) {
                entry.push(range);
            }
        }
    }
    for (i, t) in pdata.tags.iter().enumerate() {
        let lim_s = limits_by_tag
            .get(&i)
            .map(|ranges| ranges.join(", "))
            .unwrap_or_default();
        let auth_s = t
            .auth_level
            .map(|level| format!("level={level}"))
            .unwrap_or_default();
        let _ = writeln!(
            tags_md,
            "| {i} | `{}` | `{}` | {} | {} | {auth_s} | {lim_s} |",
            t.name,
            t.address,
            t.type_text(),
            t.cycle_ms
        );
    }
    if !pdata.dynamic_links.is_empty() {
        let _ = writeln!(
            tags_md,
            "\n## Dynamic links ({})\n",
            pdata.dynamic_links.len()
        );
        let _ = writeln!(
            tags_md,
            "| # | SYMB | Tag | Address | Params (unknown semantics) |"
        );
        let _ = writeln!(tags_md, "|---:|---:|---|---|---|");
        for link in &pdata.dynamic_links {
            let tag = link.tag.and_then(|index| pdata.tags.get(index));
            let name = tag.map_or_else(|| "-".into(), |t| format!("`{}`", md_cell(&t.name)));
            let address = tag.map_or_else(|| "-".into(), |t| format!("`{}`", t.address));
            let [a, b, c] = link.params;
            let _ = writeln!(
                tags_md,
                "| {} | {} | {name} | {address} | [{a}, {b}, {c}] |",
                link.index, link.symb_index
            );
        }
    }
    write_file(&out_dir.join("tags.md"), &tags_md)?;

    // events.md
    let mut ev_md = String::new();
    let _ = writeln!(ev_md, "# Key Events (OP277 Softkeys)\n\n{INFERRED_NOTE}\n");
    let _ = writeln!(
        ev_md,
        "## Global template (`SOFTKEY[0]`, {})\n",
        pdata.events.global.len()
    );
    write_bindings(&mut ev_md, &pdata.events.global, &fmt_action);
    for se in &pdata.events.by_screen {
        let sname = screen_by_index
            .get(&se.screen_index)
            .map_or("?", |s| s.name.as_str());
        let _ = writeln!(
            ev_md,
            "\n## Screen [{:02}] `{sname}` (uses global: {})\n",
            se.screen_index, se.uses_global
        );
        if se.bindings.is_empty() {
            let _ = writeln!(ev_md, "_No screen-local bindings._");
        } else {
            write_bindings(&mut ev_md, &se.bindings, &fmt_action);
        }
    }
    write_file(&out_dir.join("events.md"), &ev_md)?;

    // screens.md
    let ev_by_screen: BTreeMap<usize, _> = pdata
        .events
        .by_screen
        .iter()
        .map(|se| (se.screen_index, se))
        .collect();
    let mut scr_md = String::new();
    let _ = writeln!(scr_md, "# Screens ({})\n", pdata.screens.len());
    for s in &pdata.screens {
        let _ = writeln!(
            scr_md,
            "## [{:02}] `{}` ({}x{})\n",
            s.index, s.name, s.width, s.height
        );
        for w in &s.widgets {
            let rect = w
                .rect
                .map(|r| format!("({},{})-({},{})", r.x1, r.y1, r.x2, r.y2))
                .unwrap_or_else(|| "-".into());
            let cap = w.caption.replace('\n', " ");
            let extras = other_captions(w);
            let wrappers = wrapper_text(w);
            let wrapper_note = if wrappers.is_empty() {
                String::new()
            } else {
                format!("wrapper={wrappers:?}")
            };
            match &w.tag {
                Some(t) => {
                    let lbl = nearby_label(&s.widgets, w).unwrap_or_default();
                    let label = if lbl.is_empty() {
                        String::new()
                    } else {
                        format!("label={lbl:?}")
                    };
                    let images = widget_image_list(pdata, t)
                        .map(|list| format!("images={}", image_list_text(pdata, list)))
                        .unwrap_or_default();
                    let note = [label, extras, images, wrapper_note]
                        .into_iter()
                        .filter(|part| !part.is_empty())
                        .collect::<Vec<_>>()
                        .join(" ");
                    let _ = writeln!(
                        scr_md,
                        "- `{}` {rect} -> `{}` (`{}` {}) {note}",
                        w.kind, t.name, t.address, t.data_type,
                    );
                }
                None if !cap.is_empty() || !wrappers.is_empty() => {
                    let extra = if wrapper_note.is_empty() {
                        String::new()
                    } else {
                        format!(" {wrapper_note}")
                    };
                    if cap.is_empty() {
                        let _ = writeln!(scr_md, "- `{}` {rect}{extra}", w.kind);
                    } else {
                        let _ = writeln!(scr_md, "- `{}` {rect} {cap:?}{extras}{extra}", w.kind);
                    }
                }
                None => {}
            }
        }
        if let Some(se) = ev_by_screen.get(&s.index)
            && !se.bindings.is_empty()
        {
            let _ = writeln!(scr_md, "\n### Softkeys (inferred)\n");
            write_bindings(&mut scr_md, &se.bindings, &fmt_action);
        }
        let _ = writeln!(scr_md);
    }
    write_file(&out_dir.join("screens.md"), &scr_md)?;

    write_file(&out_dir.join("alarms.md"), &render_alarms(pdata))?;
    write_file(&out_dir.join("text_lists.md"), &render_text_lists(pdata))?;
    if !pdata.image_lists.is_empty() {
        write_file(&out_dir.join("image_lists.md"), &render_image_lists(pdata))?;
    }
    if !pdata.recipes.is_empty() {
        write_file(&out_dir.join("recipes.md"), &render_recipes(pdata))?;
    }

    // xref.md: address -> list of references
    let mut xref: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for s in &pdata.screens {
        for w in &s.widgets {
            if let Some(t) = &w.tag {
                let lbl = nearby_label(&s.widgets, w).unwrap_or_default();
                let mut desc = format!("screen `{}` / `{}` (tag `{}`)", s.name, w.kind, t.name);
                if !lbl.is_empty() {
                    desc.push_str(&format!(" label={lbl:?}"));
                }
                if let Some(list) = widget_image_list(pdata, t) {
                    desc.push_str(&format!(" image_list={}", image_list_text(pdata, list)));
                }
                xref.entry(t.address.to_string()).or_default().push(desc);
            }
        }
    }
    for link in &pdata.dynamic_links {
        let Some(tag) = link.tag.and_then(|index| pdata.tags.get(index)) else {
            continue;
        };
        let sclbench_hmi::TagAddress::Plc(address) = &tag.address else {
            continue;
        };
        let [a, b, c] = link.params;
        xref.entry(address.to_string()).or_default().push(format!(
            "dynamic link {} (SYMB {}, tag `{}`, params [{a}, {b}, {c}], unknown semantics)",
            link.index, link.symb_index, tag.name
        ));
    }
    let add_action_xref =
        |xref: &mut BTreeMap<String, Vec<String>>, where_s: &str, act: &Action| {
            let mut stack = vec![act];
            while let Some(a) = stack.pop() {
                match a {
                    Action::SetBit {
                        tag_name,
                        address: Some(addr),
                        ..
                    } => xref.entry(addr.to_string()).or_default().push(format!(
                        "{where_s} -> SetBit (tag `{}`) (inferred)",
                        tag_name.as_deref().unwrap_or("?")
                    )),
                    Action::ResetBit {
                        tag_name,
                        address: Some(addr),
                        ..
                    } => xref.entry(addr.to_string()).or_default().push(format!(
                        "{where_s} -> ResetBit (tag `{}`) (inferred)",
                        tag_name.as_deref().unwrap_or("?")
                    )),
                    Action::SetTagValue {
                        tag_name,
                        address: Some(addr),
                        value,
                        ..
                    } => xref.entry(addr.to_string()).or_default().push(format!(
                        "{where_s} -> SetValue({value}) (tag `{}`) (inferred)",
                        tag_name.as_deref().unwrap_or("?")
                    )),
                    Action::List(items) => stack.extend(items.iter()),
                    Action::Protected { inner, .. } => stack.push(inner),
                    _ => {}
                }
            }
        };
    for kb in &pdata.events.global {
        let where_s = format!("global key `{}` ({})", kb.key_name, kb.edge);
        for act in &kb.actions {
            add_action_xref(&mut xref, &where_s, act);
        }
    }
    for se in &pdata.events.by_screen {
        let sname = screen_by_index
            .get(&se.screen_index)
            .map_or("?", |s| s.name.as_str());
        for kb in &se.bindings {
            let where_s = format!("screen `{sname}` key `{}` ({})", kb.key_name, kb.edge);
            for act in &kb.actions {
                add_action_xref(&mut xref, &where_s, act);
            }
        }
    }
    for a in &pdata.alarms {
        if let Some(trig) = &a.trigger {
            let txt = a
                .texts
                .first()
                .map(|t| t.text.replace('\n', " "))
                .unwrap_or_default();
            xref.entry(trig.to_string())
                .or_default()
                .push(format!("alarm #{} trigger: {txt}", a.number));
        }
    }
    let mut xr_md = String::new();
    let _ = writeln!(xr_md, "# Address Cross-References ({})\n", xref.len());
    for (addr, refs) in &xref {
        let _ = writeln!(xr_md, "## `{addr}`");
        for r in refs {
            let _ = writeln!(xr_md, "- {r}");
        }
        let _ = writeln!(xr_md);
    }
    write_file(&out_dir.join("xref.md"), &xr_md)?;

    outln!(
        "wrote HMI dump to {} ({} tags, {} screens, {} key bindings, {} alarms, {pic_count} BMPs)",
        out_dir.display(),
        pdata.tags.len(),
        pdata.screens.len(),
        pdata.events.global.len()
            + pdata
                .events
                .by_screen
                .iter()
                .map(|s| s.bindings.len())
                .sum::<usize>(),
        pdata.alarms.len()
    )
}

/// Short language label: the LCID name, or its hex code when unnamed.
fn language_short(lcid: u16) -> String {
    sclbench_hmi::lcid_name(lcid).map_or_else(|| format!("0x{lcid:04x}"), str::to_owned)
}

/// Languages present in texts, in the panel's language order first, then any
/// unnamed ones in numeric order.
fn text_languages(pdata: &Pdata, lcids: impl IntoIterator<Item = u16>) -> Vec<u16> {
    let present: std::collections::BTreeSet<u16> = lcids.into_iter().collect();
    let mut langs: Vec<u16> = pdata
        .languages
        .iter()
        .copied()
        .filter(|lcid| present.contains(lcid))
        .collect();
    let extras: Vec<u16> = present
        .iter()
        .copied()
        .filter(|lcid| !langs.contains(lcid))
        .collect();
    langs.extend(extras);
    langs
}

fn md_cell(text: &str) -> String {
    text.replace('\n', " ").replace('|', "\\|")
}

/// Captions in languages other than the main one, when they differ from it.
fn other_captions(widget: &sclbench_hmi::Widget) -> String {
    let extras: Vec<String> = widget
        .captions
        .iter()
        .filter(|caption| !caption.text.is_empty() && caption.text != widget.caption)
        .map(|caption| {
            format!(
                "{}: {:?}",
                language_short(caption.lcid),
                caption.text.replace('\n', " ")
            )
        })
        .collect();
    if extras.is_empty() {
        String::new()
    } else {
        format!(" [{}]", extras.join("; "))
    }
}

fn language_header(langs: &[u16], single: &str) -> Vec<String> {
    langs
        .iter()
        .map(|&lcid| {
            if langs.len() == 1 {
                format!("{single} ({})", language_short(lcid))
            } else {
                language_short(lcid)
            }
        })
        .collect()
}

fn render_alarms(pdata: &Pdata) -> String {
    let langs = text_languages(
        pdata,
        pdata
            .alarms
            .iter()
            .flat_map(|alarm| alarm.texts.iter().map(|text| text.lcid)),
    );
    let mut out = String::new();
    let _ = writeln!(out, "# Alarms ({})\n", pdata.alarms.len());
    let mut header = String::from("| # | Trigger | Ack |");
    let mut sep = String::from("|---:|---|---|");
    for column in language_header(&langs, "Text") {
        let _ = write!(header, " {column} |");
        let _ = write!(sep, "---|");
    }
    let _ = writeln!(out, "{header}");
    let _ = writeln!(out, "{sep}");
    for a in &pdata.alarms {
        let trig = a.trigger.as_ref().map_or("-".into(), ToString::to_string);
        let ack = a
            .acknowledge
            .as_ref()
            .map_or("-".into(), ToString::to_string);
        let _ = write!(out, "| {} | `{trig}` | `{ack}` |", a.number);
        for &lcid in &langs {
            let cell = a
                .texts
                .iter()
                .filter(|text| text.lcid == lcid)
                .map(|text| md_cell(&text.text))
                .collect::<Vec<_>>()
                .join(" / ");
            let _ = write!(out, " {cell} |");
        }
        let _ = writeln!(out);
    }
    out
}

fn render_text_lists(pdata: &Pdata) -> String {
    let langs = text_languages(
        pdata,
        pdata.text_lists.iter().flat_map(|list| {
            list.entries
                .iter()
                .flat_map(|entry| entry.texts.iter().map(|text| text.lcid))
        }),
    );
    let mut out = String::new();
    let _ = writeln!(out, "# Text Lists ({})\n", pdata.text_lists.len());
    let mut header = String::from("| List | Tag | Address | Value |");
    let mut sep = String::from("|---:|---|---|---|");
    for column in language_header(&langs, "Text") {
        let _ = write!(header, " {column} |");
        let _ = write!(sep, "---|");
    }
    let _ = writeln!(out, "{header}");
    let _ = writeln!(out, "{sep}");
    for list in &pdata.text_lists {
        let tag = list.tag.and_then(|i| pdata.tags.get(i));
        let name = tag.map_or_else(|| "-".into(), |t| format!("`{}`", md_cell(&t.name)));
        let address = tag.map_or_else(|| "-".into(), |t| format!("`{}`", t.address));
        if list.entries.is_empty() {
            let _ = write!(out, "| {} | {name} | {address} | - |", list.index);
            for _ in &langs {
                let _ = write!(out, " |");
            }
            let _ = writeln!(out);
            continue;
        }
        for entry in &list.entries {
            let _ = write!(
                out,
                "| {} | {name} | {address} | {} |",
                list.index, entry.value
            );
            for &lcid in &langs {
                let cell = entry
                    .texts
                    .iter()
                    .filter(|text| text.lcid == lcid)
                    .map(|text| md_cell(&text.text))
                    .collect::<Vec<_>>()
                    .join(" / ");
                let _ = write!(out, " {cell} |");
            }
            let _ = writeln!(out);
        }
    }
    out
}

fn render_image_lists(pdata: &Pdata) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Image Lists ({})\n", pdata.image_lists.len());
    let _ = writeln!(out, "| List | Tag | Address | Value | Picture | File |");
    let _ = writeln!(out, "|---:|---|---|---|---:|---|");
    for list in &pdata.image_lists {
        let tag = list.tag.and_then(|i| pdata.tags.get(i));
        let name = tag.map_or_else(|| "-".into(), |t| format!("`{}`", md_cell(&t.name)));
        let address = tag.map_or_else(|| "-".into(), |t| format!("`{}`", t.address));
        for entry in &list.entries {
            let file = pdata
                .pictures
                .iter()
                .find(|picture| picture.index == usize::from(entry.picture_index))
                .map_or_else(
                    || "-".into(),
                    |picture| {
                        format!(
                            "`pic_{:03}_{}x{}.bmp`",
                            picture.index, picture.width, picture.height
                        )
                    },
                );
            let _ = writeln!(
                out,
                "| {} | {name} | {address} | {} | {} | {file} |",
                list.index, entry.value, entry.picture_index
            );
        }
    }
    out
}

fn render_recipes(pdata: &Pdata) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Recipes ({})\n", pdata.recipes.len());
    let _ = writeln!(out, "| # | Element | Tag | Address | Type |");
    let _ = writeln!(out, "|---:|---|---|---|---|");
    for recipe in &pdata.recipes {
        let tag = recipe.tag.and_then(|i| pdata.tags.get(i));
        let name = tag.map_or_else(|| "-".into(), |t| format!("`{}`", md_cell(&t.name)));
        let address = tag.map_or_else(|| "-".into(), |t| format!("`{}`", t.address));
        let type_text = tag.map_or_else(|| "-".into(), |t| md_cell(&t.type_text()));
        let _ = writeln!(
            out,
            "| {} | {} | {name} | {address} | {type_text} |",
            recipe.index,
            md_cell(&recipe.element)
        );
    }
    out
}

fn write_bindings(
    out: &mut String,
    bindings: &[KeyBinding],
    fmt_action: &impl Fn(&Action) -> String,
) {
    let _ = writeln!(out, "| Key | Edge | Actions (inferred) |");
    let _ = writeln!(out, "|---|---|---|");
    for kb in bindings {
        let acts = kb
            .actions
            .iter()
            .map(fmt_action)
            .collect::<Vec<_>>()
            .join("; ");
        let _ = writeln!(out, "| `{}` | {} | {} |", kb.key_name, kb.edge, acts);
    }
}

fn wrapper_text(widget: &sclbench_hmi::Widget) -> String {
    widget
        .wraps
        .iter()
        .map(|wrap| wrap.label())
        .collect::<Vec<_>>()
        .join("; ")
}

fn render_screen_svg(screen: &Screen) -> String {
    let sw = u32::from(screen.width.max(320));
    let sh = u32::from(screen.height.max(240));

    // Group widgets occupying the exact same rectangle so visibility variants
    // are not drawn on top of one another.
    let mut by_rect: BTreeMap<(u16, u16, u16, u16), Vec<&sclbench_hmi::Widget>> = BTreeMap::new();
    for widget in &screen.widgets {
        if let Some(r) = widget.rect {
            by_rect
                .entry((r.x1, r.y1, r.x2, r.y2))
                .or_default()
                .push(widget);
        }
    }

    // Collect table rows for all widgets (including hidden/stacked variants).
    let mut rows: Vec<String> = Vec::new();
    for ((x1, y1, x2, y2), group) in &by_rect {
        let variant_note = if group.len() > 1 {
            format!(" [{} variants at same rect]", group.len())
        } else {
            String::new()
        };
        for (vi, w) in group.iter().enumerate() {
            let wraps = wrapper_text(w);
            let wrap_suffix = if wraps.is_empty() {
                String::new()
            } else {
                format!(" [{wraps}]")
            };
            let desc = match &w.tag {
                Some(t) => format!("{} [{}] ({}){wrap_suffix}", t.name, t.address, t.data_type),
                None => {
                    let cap = w.caption.replace('\n', " ");
                    if cap.is_empty() && wraps.is_empty() {
                        continue;
                    }
                    if cap.is_empty() {
                        wraps.to_string()
                    } else {
                        format!("\"{cap}\"{wrap_suffix}")
                    }
                }
            };
            let prefix = if group.len() > 1 {
                format!("({x1},{y1})-({x2},{y2}) #{}{}: ", vi + 1, variant_note)
            } else {
                format!("({x1},{y1})-({x2},{y2}): ")
            };
            rows.push(format!("{prefix}{desc}"));
        }
    }

    let line_h = 13u32;
    let table_h = if rows.is_empty() {
        0
    } else {
        22 + (rows.len() as u32) * line_h
    };
    let total_h = sh + table_h;
    let canvas_w = sw.max(520);

    let mut svg = String::new();
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{canvas_w}\" height=\"{total_h}\" viewBox=\"0 0 {canvas_w} {total_h}\">"
    );
    let _ = writeln!(svg, "  <title>{}</title>", xml_escape(&screen.name));
    let _ = writeln!(svg, "  <defs>");
    for (gi, ((x1, y1, x2, y2), _)) in by_rect.iter().enumerate() {
        let rw = x2.saturating_sub(*x1).max(1);
        let rh = y2.saturating_sub(*y1).max(1);
        let _ = writeln!(
            svg,
            "    <clipPath id=\"c{gi}\"><rect x=\"{x1}\" y=\"{y1}\" width=\"{rw}\" height=\"{rh}\"/></clipPath>"
        );
    }
    let _ = writeln!(svg, "  </defs>");
    let _ = writeln!(
        svg,
        "  <rect x=\"0\" y=\"0\" width=\"{sw}\" height=\"{sh}\" fill=\"none\" stroke=\"black\"/>"
    );

    for (gi, ((x1, y1, x2, y2), group)) in by_rect.iter().enumerate() {
        let rw = x2.saturating_sub(*x1).max(1);
        let rh = y2.saturating_sub(*y1).max(1);
        let primary = group[0];
        let has_tag = group.iter().any(|w| w.tag.is_some());
        let stroke = if has_tag { "black" } else { "#888" };
        let title = group
            .iter()
            .filter_map(|w| {
                let wraps = wrapper_text(w);
                let wrap_suffix = if wraps.is_empty() {
                    String::new()
                } else {
                    format!(" [{wraps}]")
                };
                match &w.tag {
                    Some(t) => Some(format!("{} [{}]{wrap_suffix}", t.name, t.address)),
                    None => {
                        let c = w.caption.replace('\n', " ");
                        (!c.is_empty() || !wraps.is_empty()).then_some(format!("{c}{wrap_suffix}"))
                    }
                }
            })
            .collect::<Vec<_>>()
            .join(" | ");
        let short_label = match &primary.tag {
            Some(t) if group.len() > 1 => format!("{} (+{})", t.name, group.len() - 1),
            Some(t) => t.name.clone(),
            None if group.len() > 1 => format!(
                "{} (+{})",
                primary.caption.replace('\n', " "),
                group.len() - 1
            ),
            None => primary.caption.replace('\n', " "),
        };
        let _ = writeln!(svg, "  <g>");
        if !title.is_empty() {
            let _ = writeln!(svg, "    <title>{}</title>", xml_escape(&title));
        }
        let _ = writeln!(
            svg,
            "    <rect x=\"{x1}\" y=\"{y1}\" width=\"{rw}\" height=\"{rh}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"1\"/>"
        );
        if !short_label.is_empty() {
            let tx = x1.saturating_add(2);
            let ty = y1.saturating_add(11.min(rh));
            let _ = writeln!(
                svg,
                "    <text x=\"{tx}\" y=\"{ty}\" font-size=\"9\" clip-path=\"url(#c{gi})\">{}</text>",
                xml_escape(&short_label)
            );
        }
        let _ = writeln!(svg, "  </g>");
    }

    if !rows.is_empty() {
        let mut y = sh + 16;
        let _ = writeln!(
            svg,
            "  <text x=\"4\" y=\"{y}\" font-size=\"10\" font-weight=\"bold\">Objects &amp; variants ({})</text>",
            rows.len()
        );
        for row in &rows {
            y += line_h;
            let _ = writeln!(
                svg,
                "  <text x=\"4\" y=\"{y}\" font-size=\"9\">{}</text>",
                xml_escape(row)
            );
        }
    }
    let _ = writeln!(svg, "</svg>");
    svg
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn write_file(path: &Path, contents: &str) -> Result<(), Failure> {
    fs::write(path, contents).map_err(|e| Failure::input(format!("write {}: {e}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_screens_in_nested_lists_and_keeps_security_unread() {
        let action = Action::List(vec![
            Action::List(vec![Action::ActivateScreen { screen_number: 7 }]),
            Action::ActivateScreen { screen_number: 8 },
            Action::Protected {
                level: 2,
                inner: Box::new(Action::ActivateScreen { screen_number: 7 }),
            },
            Action::SecuritySkipped {
                section: "FUNC_SETPASSWOR".into(),
                index: 0,
            },
        ]);
        let names = |number| (number == 7).then(|| "Start".to_owned());
        assert_eq!(
            action_text(&action, &names),
            "ActivateScreen(7: Start); ActivateScreen(8); Protected(level=2, ActivateScreen(7: Start)); SecuritySkipped(FUNC_SETPASSWOR)"
        );
    }

    #[test]
    fn refuses_a_folder_with_files_and_leaves_them() {
        let dir = std::env::temp_dir().join(format!("sclbench-hmi-dump-{}", std::process::id()));
        assert!(create_out_dir(&dir).is_ok());
        assert!(create_out_dir(&dir).is_ok());
        let index = dir.join("INDEX.md");
        fs::write(&index, "kept").unwrap();
        assert!(create_out_dir(&dir).is_err());
        assert_eq!(fs::read_to_string(&index).unwrap(), "kept");
        fs::remove_file(&index).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn key_tables_say_inferred() {
        let mut out = String::new();
        write_bindings(&mut out, &[], &|action| action.summary());
        assert!(out.contains("Actions (inferred)"));
    }

    fn empty_pdata() -> Pdata {
        Pdata {
            device: "Panel".into(),
            languages: vec![0x0407, 0x0419],
            string_count: 0,
            devices: Vec::new(),
            connections: Vec::new(),
            tags: Vec::new(),
            symbs: Vec::new(),
            text_lists: Vec::new(),
            image_lists: Vec::new(),
            area_pointers: Vec::new(),
            alarms: Vec::new(),
            screens: Vec::new(),
            screen_numbers: BTreeMap::new(),
            limits: Vec::new(),
            dynamic_links: Vec::new(),
            events: sclbench_hmi::Events {
                global: Vec::new(),
                by_screen: Vec::new(),
            },
            pictures: Vec::new(),
            recipes: Vec::new(),
            system_areas: Vec::new(),
            skipped: Vec::new(),
            skipped_extras: Vec::new(),
        }
    }

    fn plc_tag(name: &str) -> sclbench_hmi::Tag {
        use sclbench_hmi::{Address, Area, DataType, TagAddress, TagType};
        sclbench_hmi::Tag {
            index: 0,
            name: name.into(),
            address: TagAddress::Plc(Address {
                area: Area::DataBlock(1),
                byte: 0,
                bit: 0,
                width_bits: 8,
                elements: 1,
                sub_type: 0,
            }),
            data_type: TagType::Plc(DataType::Byte),
            scaling: None,
            cycle_ms: 0,
            connection: None,
            datalink: None,
            area_pointers: Vec::new(),
            auth_level: None,
        }
    }

    #[test]
    fn alarms_show_every_language() {
        use sclbench_hmi::{Alarm, AlarmText};
        let mut data = empty_pdata();
        data.alarms.push(Alarm {
            message_number: 0,
            number: 7,
            trigger: None,
            acknowledge: None,
            texts: vec![
                AlarmText {
                    lcid: 0x0407,
                    text: "Störung".into(),
                },
                AlarmText {
                    lcid: 0x0419,
                    text: "Alarm".into(),
                },
            ],
        });
        let md = render_alarms(&data);
        assert!(md.contains("de-DE"), "{md}");
        assert!(md.contains("ru-RU"), "{md}");
        assert!(md.contains("Störung"), "{md}");
        assert!(md.contains("Alarm"), "{md}");
    }

    #[test]
    fn text_lists_show_values_and_languages() {
        use sclbench_hmi::{TextList, TextListEntry, TextListText, TextListValue};
        let mut data = empty_pdata();
        data.tags.push(plc_tag("Mode"));
        let texts = |de: &str, ru: &str| {
            vec![
                TextListText {
                    lcid: 0x0407,
                    text: de.into(),
                },
                TextListText {
                    lcid: 0x0419,
                    text: ru.into(),
                },
            ]
        };
        data.text_lists.push(TextList {
            index: 3,
            tag: Some(0),
            entries: vec![
                TextListEntry {
                    value: TextListValue::Range { min: 0, max: 2 },
                    texts: texts("Aus", "Off"),
                },
                TextListEntry {
                    value: TextListValue::Value(5),
                    texts: texts("Ein", "On"),
                },
                TextListEntry {
                    value: TextListValue::Boolean(true),
                    texts: texts("Ja", "Yes"),
                },
                TextListEntry {
                    value: TextListValue::Default,
                    texts: texts("Standard", "Default"),
                },
            ],
        });
        let md = render_text_lists(&data);
        for needle in [
            "Mode",
            "DB1.DBB0",
            "range 0..=2",
            "value 5",
            "boolean true",
            "default",
            "de-DE",
            "ru-RU",
            "Aus",
            "Off",
            "Default",
        ] {
            assert!(md.contains(needle), "missing {needle} in:\n{md}");
        }
    }

    #[test]
    fn image_lists_and_dynamic_links_link_into_dumps() {
        use sclbench_hmi::{
            BindingVia, DynamicLink, ImageList, ImageListEntry, Picture, Rect, TextListValue,
            Widget, WidgetDataType, WidgetKind, WidgetTag,
        };
        let mut data = empty_pdata();
        let tag = plc_tag("Mode");
        let address = tag.address.clone();
        data.tags.push(tag);
        data.pictures.push(Picture {
            index: 2,
            prefix: 0,
            width: 16,
            height: 16,
            bpp: 1,
            compression: 0,
            colors_used: 0,
            dib: Vec::new(),
        });
        data.image_lists.push(ImageList {
            index: 7,
            tag: Some(0),
            entries: vec![
                ImageListEntry {
                    value: TextListValue::Value(1),
                    picture_index: 2,
                    section_id: 0x0086,
                },
                ImageListEntry {
                    value: TextListValue::Value(2),
                    picture_index: 9,
                    section_id: 0x0086,
                },
            ],
        });
        data.screens.push(Screen {
            index: 0,
            name: "Main".into(),
            width: 320,
            height: 240,
            widgets: vec![Widget {
                record_index: 0,
                kind: WidgetKind::ViewOcx,
                rect: Some(Rect {
                    x1: 0,
                    y1: 0,
                    x2: 10,
                    y2: 10,
                }),
                caption: String::new(),
                captions: Vec::new(),
                tag: Some(WidgetTag {
                    name: "Mode".into(),
                    address,
                    data_type: WidgetDataType::TextList,
                    via: BindingVia::Symbol,
                    symb_index: Some(7),
                }),
                events: Vec::new(),
                events_not_read: Vec::new(),
                wraps: Vec::new(),
            }],
        });
        data.dynamic_links.push(DynamicLink {
            index: 2,
            symb_index: 7,
            tag: Some(0),
            tag_name: Some("Mode".into()),
            params: [1, 2, 3],
        });
        let dir =
            std::env::temp_dir().join(format!("sclbench-hmi-dump-links-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert!(write_dump(&data, Path::new("panel.fwx"), &dir).is_ok());
        let screens = fs::read_to_string(dir.join("screens.md")).unwrap();
        let tags = fs::read_to_string(dir.join("tags.md")).unwrap();
        let xref = fs::read_to_string(dir.join("xref.md")).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert!(
            screens.contains("images=[pic_002_16x16.bmp, #9]"),
            "{screens}"
        );
        assert!(tags.contains("## Dynamic links (1)"), "{tags}");
        assert!(
            tags.contains("| 2 | 7 | `Mode` | `DB1.DBB0` | [1, 2, 3] |"),
            "{tags}"
        );
        assert!(
            xref.contains("image_list=[pic_002_16x16.bmp, #9]"),
            "{xref}"
        );
        assert!(xref.contains("dynamic link 2"), "{xref}");
        assert!(xref.contains("params [1, 2, 3]"), "{xref}");
    }

    #[test]
    fn dump_names_the_wrapper_on_a_widget_with_no_tag_or_caption() {
        let mut data = empty_pdata();
        data.screens.push(sclbench_hmi::Screen {
            index: 0,
            name: "Anim".into(),
            width: 320,
            height: 240,
            widgets: vec![sclbench_hmi::Widget {
                record_index: 4,
                kind: sclbench_hmi::WidgetKind::ViewButtons,
                rect: Some(sclbench_hmi::Rect {
                    x1: 10,
                    y1: 10,
                    x2: 90,
                    y2: 30,
                }),
                caption: String::new(),
                captions: Vec::new(),
                tag: None,
                events: Vec::new(),
                events_not_read: Vec::new(),
                wraps: vec![sclbench_hmi::WidgetWrap {
                    kind: sclbench_hmi::WidgetWrapKind::Movement,
                    tag: Some("Level_SP".into()),
                    tag_index: None,
                    appearance: None,
                    detail: None,
                }],
            }],
        });
        let dir =
            std::env::temp_dir().join(format!("sclbench-hmi-dump-wrappers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert!(write_dump(&data, Path::new("panel.fwx"), &dir).is_ok());
        let screens = fs::read_to_string(dir.join("screens.md")).unwrap();
        let svg =
            fs::read_to_string(dir.join("screens_svg").join("scr_00_Anim.svg")).unwrap_or_default();
        fs::remove_dir_all(&dir).unwrap();
        assert!(screens.contains("moves by Level_SP"), "{screens}");
        assert!(svg.contains("moves by Level_SP"), "{svg}");
    }
}
