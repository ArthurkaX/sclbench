//! The probe families: each lifts the blocks of its oracle runs and checks
//! the lifted source against the one compiled, the held-out sets apart.

mod actuals;
mod checks;
mod control;
mod early;
mod flag_copies;
mod late;
mod stale;
