//! Small words shared by the cards.

/// `1 list`, `2 lists`: a count with its noun, the noun regular.
pub fn plural(n: usize, noun: &str) -> String {
    match n {
        1 => format!("1 {noun}"),
        _ => format!("{n} {noun}s"),
    }
}

#[cfg(test)]
mod tests {
    use super::plural;

    #[test]
    fn a_count_agrees_with_its_noun() {
        assert_eq!(plural(0, "block"), "0 blocks");
        assert_eq!(plural(1, "block"), "1 block");
        assert_eq!(plural(2, "IO list"), "2 IO lists");
    }
}
