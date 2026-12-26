//! The call graph of a program: who calls each block, with the actuals,
//! for `calls.md`; the order of work from the bottom of the graph up.

use super::super::view::{ActualsFrom, CallSite};
use std::collections::{BTreeMap, BTreeSet};

/// The calls of every FC and FB, by the block called.
pub(super) type Callers = BTreeMap<String, Vec<CallSite>>;

/// The blocks that call `block`, each once, in block order.
pub(super) fn callers_of(callers: &Callers, block: &str) -> Vec<String> {
    let names: BTreeSet<&str> = callers
        .get(block)
        .into_iter()
        .flatten()
        .map(|site| site.caller.as_str())
        .collect();
    sorted(names.into_iter().map(str::to_owned).collect())
}

/// `calls.md`: per block, one line per call.
pub(super) fn calls_md(callers: &Callers, symbol: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::from(
        "# Calls\n\nFor each FC and FB, the calls of it from the program's blocks, one line per \
         call: `CALLER [via INSTANCE] (where the actuals were read from) xTIMES: formal := actual, ...`.\n\
         `scl`: the caller lifted to SCL; `stl`: a CALL in its STL; `unrolled`: a UC/CC of a \
         block with parameters, the actuals are set by the code around the call (the inputs an FB's caller stores plainly right before it are listed, the others not); `declared`: \
         a multi-instance the caller declares and never calls.\n",
    );
    let mut uncalled = Vec::new();
    for block in sorted(callers.keys().cloned().collect()) {
        let sites = &callers[&block];
        if sites.is_empty() {
            uncalled.push(block);
            continue;
        }
        out += &format!("\n## {block}{}\n", quoted(symbol(&block)));
        for site in sites {
            out += &call_line(site);
        }
    }
    if !uncalled.is_empty() {
        out += &format!("\n## Not called by any block\n\n{}\n", uncalled.join(", "));
    }
    out
}

fn quoted(symbol: Option<String>) -> String {
    symbol.map_or(String::new(), |s| format!(" \"{s}\""))
}

fn call_line(site: &CallSite) -> String {
    let via = site
        .instance
        .as_ref()
        .map_or(String::new(), |i| format!(" via {i}"));
    let from = match site.from {
        ActualsFrom::Scl => "scl",
        ActualsFrom::Stl => "stl",
        ActualsFrom::Unrolled => "unrolled",
        ActualsFrom::Declared => "declared",
    };
    let args = match &site.args {
        Some(args) if !args.is_empty() => args
            .iter()
            .map(|a| format!("{} := {}", a.formal, a.actual))
            .collect::<Vec<_>>()
            .join(", "),
        _ => "(no actuals shown)".to_owned(),
    };
    format!("- {}{via} ({from}) x{}: {args}\n", site.caller, site.times)
}

/// The blocks of `callers` and the ones calling them by level, callees
/// first: level 0 calls no block of the list, level n calls one of level
/// n-1 at most. A cycle is cut where it is met. Each level is in block order.
pub(super) fn levels(callers: &Callers) -> Vec<Vec<String>> {
    let mut callees: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (callee, sites) in callers {
        callees.entry(callee.as_str()).or_default();
        for site in sites {
            callees
                .entry(site.caller.as_str())
                .or_default()
                .insert(callee.as_str());
        }
    }
    let mut level: BTreeMap<&str, usize> = BTreeMap::new();
    for &block in callees.keys() {
        depth(block, &callees, &mut level, &mut Vec::new());
    }
    let mut out: Vec<Vec<String>> = Vec::new();
    for (block, at) in level {
        if out.len() <= at {
            out.resize(at + 1, Vec::new());
        }
        out[at].push(block.to_owned());
    }
    out.into_iter().map(sorted).collect()
}

fn depth<'a>(
    block: &'a str,
    callees: &BTreeMap<&'a str, BTreeSet<&'a str>>,
    level: &mut BTreeMap<&'a str, usize>,
    path: &mut Vec<&'a str>,
) -> usize {
    if let Some(&at) = level.get(block) {
        return at;
    }
    if path.contains(&block) {
        return 0;
    }
    path.push(block);
    let at = callees[block]
        .iter()
        .map(|callee| depth(callee, callees, level, path) + 1)
        .max()
        .unwrap_or(0);
    path.pop();
    level.insert(block, at);
    at
}

/// Block names by kind and number (`FB2` before `FB10`).
pub(super) fn sorted(mut blocks: Vec<String>) -> Vec<String> {
    blocks.sort_by_key(|b| key(b));
    blocks
}

fn key(block: &str) -> (String, u32) {
    let at = block
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(block.len());
    (
        block[..at].to_owned(),
        block[at..].parse().unwrap_or(u32::MAX),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(caller: &str) -> CallSite {
        let mut site = CallSite::new(None, None, ActualsFrom::Scl);
        site.caller = caller.to_owned();
        site
    }

    #[test]
    fn levels_put_callees_first_and_survive_a_cycle() {
        let mut callers = Callers::new();
        callers.insert("FC1".into(), vec![site("FC2"), site("OB1")]);
        callers.insert("FC2".into(), vec![site("OB1")]);
        callers.insert("FC10".into(), vec![]);
        // a cycle: FC3 and FC4 call each other
        callers.insert("FC3".into(), vec![site("FC4")]);
        callers.insert("FC4".into(), vec![site("FC3")]);
        let got = levels(&callers);
        assert!(
            got[0].starts_with(&["FC1".to_owned(), "FC10".to_owned()]),
            "{got:?}"
        );
        assert!(got[1].contains(&"FC2".to_owned()), "{got:?}");
        assert!(got[2].contains(&"OB1".to_owned()), "{got:?}");
        let all: usize = got.iter().map(Vec::len).sum();
        assert_eq!(all, 6);
    }

    #[test]
    fn block_names_sort_by_number() {
        let got = sorted(vec!["FC10".into(), "FB2".into(), "FC2".into()]);
        assert_eq!(got, ["FB2", "FC2", "FC10"]);
    }

    #[test]
    fn the_calls_file_lists_each_call_and_the_blocks_nobody_calls() {
        let mut callers = Callers::new();
        callers.insert("FC1".into(), vec![site("OB1")]);
        callers.insert("FC2".into(), vec![]);
        let text = calls_md(&callers, |b| (b == "FC1").then(|| "Scale".to_owned()));
        assert!(
            text.contains("## FC1 \"Scale\"\n- OB1 (scl) x1: (no actuals shown)\n"),
            "{text}"
        );
        assert!(
            text.ends_with("## Not called by any block\n\nFC2\n"),
            "{text}"
        );
    }
}
