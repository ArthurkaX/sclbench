//! What the window needs from the system: child processes in their own group
//! ([`process`]) and what differs between systems ([`platform`]), the words the cards share ([`text`]), and s7daemon beside the window ([`daemon`]).

pub mod daemon;
pub mod platform;
pub mod process;
pub mod text;
