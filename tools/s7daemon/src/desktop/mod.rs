//! What the daemon reads and shows on the desktop: SIMATIC Manager's window titles and
//! selection, the tray menu, and (on Windows) the tray program itself.

pub mod branches;
pub mod evidence;
pub mod front;
#[cfg_attr(not(windows), allow(dead_code))]
mod info;
pub mod menu;
pub mod menu_cli;
pub mod online_diff;
pub mod partner;
pub mod quick;
#[cfg(windows)]
mod remote;
pub mod selection;
pub mod title;
#[cfg(windows)]
pub mod tray;
#[cfg(windows)]
pub mod win;
#[cfg(windows)]
mod wnd;
