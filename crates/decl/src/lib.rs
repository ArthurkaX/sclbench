//! STEP 7 text read below any one source format: the lexer of sources over
//! bytes, and the declaration sections (`VAR_INPUT ... END_VAR`, a bare
//! `STRUCT`, `CONST`) that both awl (sources) and mc7 (the declaration
//! text stored beside a block) read with it.

mod lexer;
mod lexical;
mod lines;

pub use lexer::{Comments, Kind, Lexeme, lexeme_at, lexemes};
pub use lexical::find_code;
pub use lines::{
    BlockComments, Decl, DeclSection, Declarations, Line, Position, Problem, ProblemKind, code,
    is_end_keyword, names_a_udt, type_continues,
};
