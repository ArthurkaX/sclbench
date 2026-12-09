//! What the window needs from the system: child processes in their own group
//! ([`process`]) and what differs between systems ([`platform`]), and the words the cards share ([`text`]).

pub mod platform;
pub mod process;
pub mod text;
