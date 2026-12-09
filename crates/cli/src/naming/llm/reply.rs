//! A model's answer read as names: `{"names":[{block, var, name, why, comment, type}]}`. The
//! answer may come in a code fence or after a sentence; a cut-off or empty one is an error, so the
//! request is tried again.

/// One name as the model gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub block: String,
    pub var: String,
    pub name: String,
    pub why: String,
    pub comment: String,
    pub data_type: Option<String>,
}

pub fn parse(content: &str) -> Result<Vec<Item>, String> {
    if content.trim().is_empty() {
        return Err("empty content".into());
    }
    let Some(start) = content.find('{') else {
        return Err("no JSON object in the reply".into());
    };
    // the first value of the text: what follows it (a closing fence, a remark) is not read
    let mut values =
        serde_json::Deserializer::from_str(&content[start..]).into_iter::<serde_json::Value>();
    let value = match values.next() {
        Some(Ok(value)) => value,
        Some(Err(e)) if e.is_eof() => return Err(format!("the reply is cut off: {e}")),
        Some(Err(e)) => return Err(format!("the reply is no JSON: {e}")),
        None => return Err("no JSON object in the reply".into()),
    };
    let names = value
        .get("names")
        .and_then(|n| n.as_array())
        .ok_or("the JSON has no `names` array")?;
    Ok(names.iter().filter_map(item).collect())
}

/// An entry with a variable and a name; one without is the model's gap, not an error.
fn item(value: &serde_json::Value) -> Option<Item> {
    let text = |key: &str| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_owned())
    };
    Some(Item {
        block: text("block").unwrap_or_default(),
        var: text("var").filter(|v| !v.is_empty())?,
        name: text("name").filter(|n| !n.is_empty())?,
        why: text("why").unwrap_or_default(),
        comment: text("comment").unwrap_or_default(),
        data_type: text("type").filter(|t| !t.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(content: &str) -> Result<Vec<(String, String)>, String> {
        parse(content).map(|items| items.into_iter().map(|i| (i.var, i.name)).collect())
    }

    #[test]
    fn a_plain_object_a_fence_and_a_remark_are_read() {
        let body =
            r#"{"names":[{"block":"FB1","var":"IN0","name":"Start","why":"w","comment":"c"}]}"#;
        let want = Ok(vec![("IN0".to_owned(), "Start".to_owned())]);
        assert_eq!(names(body), want);
        assert_eq!(names(&format!("```json\n{body}\n```")), want);
        assert_eq!(names(&format!("Here it is: {body}\nDone.")), want);
        let item = &parse(body).unwrap()[0];
        assert_eq!(
            (
                item.block.as_str(),
                item.why.as_str(),
                item.comment.as_str()
            ),
            ("FB1", "w", "c")
        );
    }

    #[test]
    fn garbage_a_cut_reply_and_a_gap_are_told_apart() {
        assert_eq!(parse("").unwrap_err(), "empty content");
        assert_eq!(parse("  \n").unwrap_err(), "empty content");
        assert!(parse("sorry, no").unwrap_err().contains("no JSON object"));
        assert!(
            parse(r#"{"names":[{"var":"IN0","na"#)
                .unwrap_err()
                .contains("cut off")
        );
        assert!(parse("{names}").unwrap_err().contains("no JSON"));
        assert!(parse(r#"{"other":[]}"#).unwrap_err().contains("`names`"));
        // an entry without a var or a name is left out, the others stay
        let got = names(
            r#"{"names":[{"var":"IN0"},{"name":"X"},{"var":"IN1","name":"Stop","type":"INT"},5]}"#,
        );
        assert_eq!(got, Ok(vec![("IN1".to_owned(), "Stop".to_owned())]));
        assert_eq!(parse(r#"{"names":[]}"#), Ok(vec![]));
    }
}
