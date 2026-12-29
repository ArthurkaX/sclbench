//! WinCC flexible `.hmi` project databases: a generic SQL Server 2005 or
//! 2014 data file reader (`mdf`) kept apart from the WinCC flexible tag
//! tables (`wincc`).

pub mod mdf;
pub mod wincc;
