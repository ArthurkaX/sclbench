//! Function blocks reading each other's instance DBs: no order imports them, as TIA Portal takes a
//! block only with the tags it names and an instance DB only after its FB. Such an FB goes in first
//! as its declarations with an empty body, then the instance DBs, then the FB itself over it.

use crate::project::build::order::{Input, named_blocks, reached};
use std::collections::{BTreeMap, BTreeSet};

/// Folder of the build that holds the declarations alone; a row of `tia-order.txt` with a file in
/// it is no block of the program.
pub(crate) const INTERFACE_DIR: &str = "interface";

/// One FB's declarations with an empty body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Interface {
    pub(crate) file: String,
    pub(crate) text: String,
}

fn interface_name(block: &str) -> String {
    format!("{block} (interface)")
}

/// The text up to `BEGIN`, and an empty body in the FB's language.
fn declarations(text: &str, scl: bool) -> Option<String> {
    let mut head = String::new();
    for line in text.lines() {
        if line.trim().eq_ignore_ascii_case("BEGIN") {
            let body = if scl { "" } else { "NETWORK\nTITLE =\n" };
            return Some(format!("{head}BEGIN\n{body}END_FUNCTION_BLOCK\n"));
        }
        head.push_str(line);
        head.push('\n');
    }
    None
}

/// Adds the declarations of every FB on a cycle to `inputs` and points the cycle's DBs and the other
/// declarations at them. `texts` holds each input's text, `source_of` the input a quoted name means.
pub(crate) fn break_cycles(
    inputs: &mut Vec<Input>,
    texts: &BTreeMap<String, &str>,
    source_of: &BTreeMap<String, String>,
) -> Vec<Interface> {
    let on_cycle: BTreeMap<String, String> = inputs
        .iter()
        .filter(|input| reached(inputs, &input.block).contains(&input.block))
        .filter_map(|input| {
            let text = texts.get(&input.block)?;
            let scl = input.file.as_deref()?.ends_with(".scl");
            let is_fb = text
                .trim_start_matches('\u{feff}')
                .starts_with("FUNCTION_BLOCK");
            let head = is_fb.then(|| declarations(text, scl)).flatten()?;
            Some((input.block.clone(), head))
        })
        .collect();
    let to_interface = |needs: &BTreeSet<String>| -> BTreeSet<String> {
        needs
            .iter()
            .map(|need| match on_cycle.contains_key(need) {
                true => interface_name(need),
                false => need.clone(),
            })
            .collect()
    };
    let mut interfaces = Vec::new();
    let mut added = Vec::new();
    for input in inputs.iter_mut() {
        let Some(file) = input.file.as_deref() else {
            continue;
        };
        if let Some(text) = on_cycle.get(&input.block) {
            let file = format!("{INTERFACE_DIR}/{file}");
            let mut needs = to_interface(&named_blocks(text, source_of));
            needs.remove(&interface_name(&input.block));
            added.push(Input {
                block: interface_name(&input.block),
                file: Some(file.clone()),
                needs,
            });
            interfaces.push(Interface {
                file,
                text: text.clone(),
            });
            input.needs.insert(interface_name(&input.block));
        } else if file.ends_with(".db") {
            input.needs = to_interface(&input.needs);
        }
    }
    inputs.extend(added);
    interfaces
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::build::order::compile_order;

    fn fb(name: &str, held: &str, read: &str) -> String {
        format!(
            "FUNCTION_BLOCK \"{name}\"\nVAR\n  s : Bool;\n{held}END_VAR\nBEGIN\nNETWORK\nTITLE =\nA \"{read}\".s;\nEND_FUNCTION_BLOCK\n"
        )
    }

    #[test]
    fn fbs_reading_each_others_dbs_are_declared_first() {
        let texts = [
            ("One", "awl", fb("One", "  inner : \"Two\";\n", "TwoData")),
            ("Two", "awl", fb("Two", "", "OneData")),
            (
                "OneData",
                "db",
                "DATA_BLOCK \"OneData\"\n\"One\"\nBEGIN\n".into(),
            ),
            (
                "TwoData",
                "db",
                "DATA_BLOCK \"TwoData\"\n\"Two\"\nBEGIN\n".into(),
            ),
            ("Alone", "awl", fb("Alone", "", "OneData")),
        ];
        let source_of: BTreeMap<String, String> = texts
            .iter()
            .map(|(name, ..)| (name.to_uppercase(), (*name).to_owned()))
            .collect();
        let by_block = texts
            .iter()
            .map(|(name, _, text)| ((*name).to_owned(), text.as_str()))
            .collect();
        let mut inputs: Vec<Input> = texts
            .iter()
            .map(|(name, ext, text)| {
                let mut needs = named_blocks(text, &source_of);
                needs.remove(*name);
                Input {
                    block: (*name).to_owned(),
                    file: Some(format!("{name}.{ext}")),
                    needs,
                }
            })
            .collect();
        assert!(!compile_order(&inputs).1.is_empty());
        let interfaces = break_cycles(&mut inputs, &by_block, &source_of);
        let (order, cycles) = compile_order(&inputs);
        assert_eq!(cycles, []);
        let at = |name: &str| order.iter().position(|i| i.block == name).unwrap();
        // One holds Two as a multi-instance
        assert!(at("Two (interface)") < at("One (interface)"));
        assert!(at("One (interface)") < at("OneData") && at("OneData") < at("Two"));
        assert!(at("TwoData") < at("One"));
        assert_eq!(order.len(), 7, "Alone needs no declarations of its own");
        assert_eq!(interfaces[0].file, "interface/One.awl");
        assert!(interfaces[0].text.contains("inner : \"Two\";"));
        assert!(!interfaces[0].text.contains("TwoData"));
    }
}
