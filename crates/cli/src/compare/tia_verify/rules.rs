//! The comparison rules for TIA Portal's accepted rewrites beyond single
//! token spelling: the empty network it adds to an empty body, system
//! functions it names, and header comments it moves.

use super::lexer::{SpanTok, Tok};
use super::line_comment_body;

/// Whether an export `NETWORK` token stands for an empty network TIA Portal
/// added to an empty body: the build has nothing between `BEGIN` and `END_...`,
/// and the network holds no code, no title text and no comment.
pub(super) fn empty_export_network(
    build: &[SpanTok],
    bi: usize,
    export: &[SpanTok],
    ei: usize,
) -> bool {
    let Some(Tok::Ident(end)) = build.get(bi).map(|t| &t.tok) else {
        return false;
    };
    if !end.starts_with("END_") {
        return false;
    }
    let begin = build[..bi]
        .iter()
        .rev()
        .find(|t| !matches!(t.tok, Tok::Comment(_)));
    if !matches!(begin.map(|t| &t.tok), Some(Tok::Ident(v)) if v == "BEGIN") {
        return false;
    }
    if !matches!(export.get(ei).map(|t| &t.tok), Some(Tok::Ident(v)) if v == "NETWORK") {
        return false;
    }
    let mut j = ei + 1;
    while j < export.len() {
        match &export[j].tok {
            Tok::Comment(c) if line_comment_body(c) == Some("") => j += 1,
            tok => return *tok == Tok::Ident(end.clone()),
        }
    }
    false
}

/// Whether `tokens[at]` is before the first declaration section or `BEGIN`.
fn in_header(tokens: &[SpanTok], at: usize) -> bool {
    tokens[..at].iter().all(|t| {
        !matches!(&t.tok, Tok::Ident(v) if matches!(v.as_str(),
            "VAR" | "VAR_INPUT" | "VAR_OUTPUT" | "VAR_IN_OUT" | "VAR_TEMP" | "VAR_CONSTANT"
                | "STRUCT" | "BEGIN" | "END_TYPE"))
    })
}

/// Index just past the export's header (before its first section or `BEGIN`).
fn export_body_start(export: &[SpanTok]) -> usize {
    export
        .iter()
        .position(|t| {
            matches!(&t.tok, Tok::Ident(v) if matches!(v.as_str(),
                "VAR" | "VAR_INPUT" | "VAR_OUTPUT" | "VAR_IN_OUT" | "VAR_TEMP"
                    | "VAR_CONSTANT" | "STRUCT" | "BEGIN" | "END_TYPE"))
        })
        .unwrap_or(export.len())
}

/// Whether a build line comment at `bi` may move into the export's header:
/// it is in the build's header and the same text stands later in the
/// export's header.
pub(super) fn build_header_comment_moves(
    build: &[SpanTok],
    bi: usize,
    export: &[SpanTok],
    ei: usize,
) -> bool {
    let Some(Tok::Comment(c)) = build.get(bi).map(|t| &t.tok) else {
        return false;
    };
    if line_comment_body(c).is_none() || line_comment_body(c) == Some("") {
        return false;
    }
    if !in_header(build, bi) || !in_header(export, ei) {
        return false;
    }
    let text = c.trim_end();
    let body = export_body_start(export);
    ei + 1 < body
        && export[ei + 1..body]
            .iter()
            .any(|t| matches!(&t.tok, Tok::Comment(x) if x.trim_end() == text))
}

/// Whether an export comment `c` is the moved build comment `moved` and stands
/// in the export's header.
pub(super) fn export_is_moved_comment(export: &[SpanTok], ei: usize, moved: &str) -> bool {
    matches!(&export[ei].tok, Tok::Comment(c) if c.trim_end() == moved) && in_header(export, ei)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compare::tia_verify::lexer::normalize;

    #[test]
    fn empty_network_only_before_the_end_token_and_without_content() {
        let build = normalize(b"FUNCTION FC1 : VOID\nBEGIN\nEND_FUNCTION\n").tokens;
        let export =
            normalize(b"FUNCTION \"FC1\" : VOID\nBEGIN\nNETWORK\nTITLE = \nEND_FUNCTION\n").tokens;
        let bi = build
            .iter()
            .position(|t| matches!(&t.tok, Tok::Ident(v) if v == "END_FUNCTION"))
            .unwrap();
        let ei = export
            .iter()
            .position(|t| matches!(&t.tok, Tok::Ident(v) if v == "NETWORK"))
            .unwrap();
        assert!(empty_export_network(&build, bi, &export, ei));

        // Code in the added network is not empty.
        let with_code =
            normalize(b"FUNCTION \"FC1\" : VOID\nBEGIN\nNETWORK\nTITLE = \n  L 1;\nEND_FUNCTION\n")
                .tokens;
        let ei2 = with_code
            .iter()
            .position(|t| matches!(&t.tok, Tok::Ident(v) if v == "NETWORK"))
            .unwrap();
        assert!(!empty_export_network(&build, bi, &with_code, ei2));

        // A title text or comment is not empty.
        let with_title =
            normalize(b"FUNCTION \"FC1\" : VOID\nBEGIN\nNETWORK\nTITLE = X\nEND_FUNCTION\n").tokens;
        let ei3 = with_title
            .iter()
            .position(|t| matches!(&t.tok, Tok::Ident(v) if v == "NETWORK"))
            .unwrap();
        assert!(!empty_export_network(&build, bi, &with_title, ei3));
        let with_comment =
            normalize(b"FUNCTION \"FC1\" : VOID\nBEGIN\nNETWORK\n// note\nEND_FUNCTION\n").tokens;
        let ei4 = with_comment
            .iter()
            .position(|t| matches!(&t.tok, Tok::Ident(v) if v == "NETWORK"))
            .unwrap();
        assert!(!empty_export_network(&build, bi, &with_comment, ei4));
    }
}
