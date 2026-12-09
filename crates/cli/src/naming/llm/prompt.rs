//! What is said to the model: the rules (a file of the repository, general, with examples written
//! for it and no project's data) and the request of one unit.

use super::chat::Message;

/// Part of the cache key: raise it with every change of the rules, so no old reply is taken for a
/// reply to the new ones.
pub const VERSION: &str = "name-5";

const RULES: &str = include_str!("system.md");
const SINGLE: &str = include_str!("single.md");
// The agent's rules always name `docs/`, whether this project has documents or not: the same file
// serves every project, and a folder absent from an export is told as absent by the sentence itself.
// A prompt that changed with the store would also change the cache key of every reply.
const AGENT: &str = include_str!("agent.md");

/// The rules of naming, then how this mode is asked, then the user's `style`.
fn rules(how: &str, style: &str) -> Message {
    let mut text = format!("{RULES}\n{how}");
    if !style.trim().is_empty() {
        text += &format!("\n## Style of this project\n{}\n", style.trim());
    }
    Message::system(text)
}

/// The system message of the one-request mode.
pub fn system(style: &str) -> Message {
    rules(SINGLE, style)
}

/// The system message of the mode with tools over an export folder.
pub fn system_agent(style: &str) -> Message {
    rules(AGENT, style)
}

/// The request of one unit: what to name, what was cut from the context, the context.
pub fn request(
    block: &str,
    to_name: &[String],
    cut: &[String],
    context: &serde_json::Value,
) -> Message {
    let mut text = format!("Block: {block}\nto_name: {}\n", serde_json::json!(to_name));
    if !cut.is_empty() {
        text += &format!("The context is cut to fit: {}.\n", cut.join(", "));
    }
    text += &format!("Context (JSON):\n{context}\n");
    Message::user(text)
}

/// The second message of a request whose names were refused: the reasons, once.
pub fn refusals(refused: &[(String, String)]) -> Message {
    let mut text = String::from(
        "These names were refused. Answer again in the same JSON form with a corrected name for \
         each of them (or leave the variable out when no honest name is left):\n",
    );
    for (label, why) in refused {
        text += &format!("- {label}: {why}\n");
    }
    Message::user(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_names_what_is_asked_and_what_was_cut() {
        let context = serde_json::json!({"code": "x"});
        let m = request(
            "FB7",
            &["IN0".into(), "STAT1".into()],
            &["set values".into()],
            &context,
        );
        assert_eq!(m.role, "user");
        assert!(
            m.content
                .starts_with("Block: FB7\nto_name: [\"IN0\",\"STAT1\"]\n")
        );
        assert!(m.content.contains("cut to fit: set values."));
        assert!(m.content.ends_with("{\"code\":\"x\"}\n"));
        assert!(
            !request("FB7", &[], &[], &context)
                .content
                .contains("cut to fit")
        );
    }

    #[test]
    fn the_style_follows_the_rules_and_the_rules_hold_no_project_data() {
        assert!(system("  ").content.starts_with(RULES));
        assert!(system("  ").content.ends_with(SINGLE));
        assert!(system_agent("  ").content.ends_with(AGENT));
        assert!(
            system("Comments in German.")
                .content
                .ends_with("Comments in German.\n")
        );
        let m = refusals(&[("FB7 IN0 → Min".into(), "a standard function".into())]);
        assert!(m.content.contains("- FB7 IN0 → Min: a standard function"));
        assert!(SINGLE.contains("to_name") && AGENT.contains("to_name"));
        // the folder of the plant's documents and how a name from one is cited
        assert!(
            AGENT.contains("`docs/` holds the plant's manuals") && AGENT.contains("docs/FILE:LINE"),
            "{AGENT}"
        );
        // the prompt of the other mode has no folder to read
        assert!(!SINGLE.contains("docs/"));
        // the rules ask for what the checks demand
        for word in ["24 characters", "80 characters", "Min"] {
            assert!(RULES.contains(word), "{word}");
        }
    }
}
