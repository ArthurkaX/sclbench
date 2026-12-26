//! The context of one request cut to a budget in characters. What is cut goes in this order, the
//! least important first: values apart from declarations, the use lines, the calls and what the
//! callers pass, at last the code itself. The interface (the variables and their counts) stays.

use serde_json::Value;

/// The steps of a cut: how many use lines, then calls, are left.
const STEPS: [usize; 5] = [20, 10, 5, 2, 0];

/// Cuts `context` until its JSON is at most `budget` characters; what was cut, for the request to
/// tell the model.
pub fn fit(context: &mut Value, budget: usize) -> Vec<String> {
    let mut cut = Vec::new();
    if size(context) <= budget {
        return cut;
    }
    if drop_key(context, "values") {
        cut.push("set values".to_owned());
    }
    for keep in STEPS {
        if size(context) <= budget {
            return cut;
        }
        if limit(context, "uses", keep) {
            cut.push(format!("use lines beyond {keep} per list"));
        }
    }
    for keep in STEPS {
        if size(context) <= budget {
            return cut;
        }
        let callers = limit(context, "callers", keep);
        let passed = limit(context, "passed", keep);
        if callers || passed {
            cut.push(format!("calls beyond {keep}"));
        }
    }
    if size(context) > budget {
        cut_code(context, budget);
        cut.push("the end of the code".to_owned());
    }
    cut
}

fn size(value: &Value) -> usize {
    value.to_string().chars().count()
}

/// Removes every `key` of an object in the tree; whether any was there.
fn drop_key(value: &mut Value, key: &str) -> bool {
    match value {
        Value::Object(map) => {
            let mut found = map.remove(key).is_some();
            for child in map.values_mut() {
                found |= drop_key(child, key);
            }
            found
        }
        Value::Array(items) => items.iter_mut().fold(false, |f, v| drop_key(v, key) | f),
        _ => false,
    }
}

/// Keeps `keep` entries of every array under `key` in the tree; whether any was cut.
fn limit(value: &mut Value, key: &str, keep: usize) -> bool {
    match value {
        Value::Object(map) => {
            let mut cut = false;
            for (name, child) in map.iter_mut() {
                match child {
                    Value::Array(items) if name == key && items.len() > keep => {
                        items.truncate(keep);
                        cut = true;
                    }
                    _ => cut |= limit(child, key, keep),
                }
            }
            cut
        }
        Value::Array(items) => items.iter_mut().fold(false, |c, v| limit(v, key, keep) | c),
        _ => false,
    }
}

/// The code cut at a line end so that the whole fits, or to a fifth of the budget when the rest is
/// larger than the budget by itself.
fn cut_code(context: &mut Value, budget: usize) {
    let Some(code) = context
        .get("code")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        return;
    };
    let over = size(context).saturating_sub(budget);
    let keep = code.chars().count().saturating_sub(over).max(budget / 5);
    let head: String = code.chars().take(keep).collect();
    let head = head
        .rsplit_once('\n')
        .map_or(head.as_str(), |(lines, _)| lines);
    context["code"] = Value::String(format!("{head}\n... (the rest of the code is cut)"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn context(uses: usize, callers: usize, code: usize) -> Value {
        let line = json!({"line": "x := y;"});
        json!({
            "variables": [{"var": "IN0"}],
            "code": "a;\n".repeat(code),
            "callers": (0..callers).map(|_| json!({"caller": "FB1", "uses": vec![line.clone(); uses]})).collect::<Vec<_>>(),
            "uses": vec![line; uses],
            "values": {"IN0": "123456789".repeat(50)},
        })
    }

    #[test]
    fn a_context_within_the_budget_is_left_alone() {
        let mut c = context(3, 2, 10);
        let before = c.clone();
        assert!(fit(&mut c, 100_000).is_empty());
        assert_eq!(c, before);
    }

    #[test]
    fn the_least_important_goes_first_and_the_interface_stays() {
        let full = context(40, 6, 100);
        let total = size(&full);
        // enough without the values: nothing else is touched
        let mut c = full.clone();
        let cut = fit(&mut c, total - 300);
        assert_eq!(cut, ["set values"]);
        assert!(c.get("values").is_none());
        assert_eq!(c["uses"].as_array().unwrap().len(), 40);
        // the use lines next, the calls still whole
        let mut c = full.clone();
        let cut = fit(&mut c, total / 2);
        assert!(cut.iter().all(|s| !s.starts_with("calls")), "{cut:?}");
        assert_eq!(c["callers"].as_array().unwrap().len(), 6);
        assert!(c["uses"].as_array().unwrap().len() < 40);
        // the calls and at last the code: the variables are never cut
        let mut c = full.clone();
        let cut = fit(&mut c, 400);
        assert!(cut.iter().any(|s| s.starts_with("calls")), "{cut:?}");
        assert!(cut.contains(&"the end of the code".to_owned()));
        assert_eq!(c["variables"], full["variables"]);
        assert!(c["code"].as_str().unwrap().ends_with("is cut)"));
        assert!(c["callers"].as_array().unwrap().is_empty());
    }
}
