//! The panel comparison window's state: A/B sources, background generation
//! guard, section counts and the rows and A | B fields built from the
//! comparison report (never from its English text).

mod model;
mod sections;
mod state;
#[cfg(test)]
mod tests;
mod verdict;

pub use model::*;
pub use state::*;
