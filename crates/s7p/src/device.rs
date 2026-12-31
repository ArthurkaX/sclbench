//! Reads a station's CPU order number and firmware version from a classic
//! STEP 7 V5.x project folder (`hOmSave7/s7hstatx/<station_id>.s7h`).
//!
//! Proven across 10 projects with 5 distinct S7-300 CPU/firmware combinations:
//! inside `hOmSave7/s7hstatx/<id>.s7h`, the CPU record holds a length-prefixed
//! ASCII order number (`0x13` followed by `6ES7 xxx-xxxxx-xxxx`) immediately
//! followed by a length-prefixed ASCII firmware (`V<major>.<minor>[.<patch>]`).
//!
//! A program without a station (bare upload), an S7-400 project without the
//! record in `s7hstatx/*.s7h`, or a station file holding multiple distinct
//! CPUs returns `Err(NoCpuDevice::...)`; no guess is made.

use crate::{Error, Project};
use std::collections::BTreeSet;
use std::fmt;
use std::path::PathBuf;

/// CPU order number and firmware formatted for TIA (`ORDER/VERSION`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CpuDevice {
    pub order_number: String,
    pub firmware: String,
}

impl fmt::Display for CpuDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.order_number, self.firmware)
    }
}

/// Why a program folder yielded no unique CPU device string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoCpuDevice {
    /// The program is not linked to an S7-300 station (a bare upload, an S7-400).
    NoStation,
    /// `hOmSave7/s7hstatx/<station_id>.s7h` is missing.
    NoStationFile { station_id: u32 },
    /// The station file holds no length-prefixed CPU + firmware record.
    NotFound { station_id: u32 },
    /// The station file holds several distinct CPUs.
    Ambiguous { station_id: u32, count: usize },
}

impl fmt::Display for NoCpuDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NoCpuDevice::NoStation => write!(f, "program is not linked to an S7-300 station"),
            NoCpuDevice::NoStationFile { station_id } => {
                write!(
                    f,
                    "station file hOmSave7/s7hstatx/{station_id}.s7h not found"
                )
            }
            NoCpuDevice::NotFound { station_id } => {
                write!(
                    f,
                    "no CPU order number and firmware record found in hOmSave7/s7hstatx/{station_id}.s7h"
                )
            }
            NoCpuDevice::Ambiguous { station_id, count } => {
                write!(
                    f,
                    "station file hOmSave7/s7hstatx/{station_id}.s7h holds {count} distinct CPUs"
                )
            }
        }
    }
}

impl Project {
    /// The CPU block folder `folder` runs on, from the project's own files: on disk or kept
    /// in a store.
    pub fn cpu_device(&self, folder: &str) -> Result<Result<CpuDevice, NoCpuDevice>, Error> {
        let Some(station_id) = self.s7_300_station_of_folder(folder) else {
            return Ok(Err(NoCpuDevice::NoStation));
        };
        let missing = Ok(Err(NoCpuDevice::NoStationFile { station_id }));
        let mut path = PathBuf::new();
        for name in ["hOmSave7", "s7hstatx", &format!("{station_id}.s7h")] {
            let Some(found) = self.files.locate(&path, name)? else {
                return missing;
            };
            path = found;
        }
        Ok(scan_s7h_cpu(&self.files.read(&path)?, station_id))
    }
}

/// Scans an `s7hstatx/<id>.s7h` blob for `0x13` + 19-byte ASCII order number
/// + 1-byte length + ASCII firmware version.
///
/// Succeeds only when exactly one distinct `(order_number, firmware)` pair is
/// present.
fn scan_s7h_cpu(bytes: &[u8], station_id: u32) -> Result<CpuDevice, NoCpuDevice> {
    const ORDER_LEN: usize = 19;
    let mut found: BTreeSet<(String, String)> = BTreeSet::new();
    let mut i = 0;
    while i + 1 + ORDER_LEN + 2 <= bytes.len() {
        if bytes[i] == ORDER_LEN as u8 {
            let order = &bytes[i + 1..i + 1 + ORDER_LEN];
            if is_cpu_order_number(order) {
                let fw_len = bytes[i + 1 + ORDER_LEN] as usize;
                let fw_start = i + 1 + ORDER_LEN + 1;
                if (1..=15).contains(&fw_len) && fw_start + fw_len <= bytes.len() {
                    let fw = &bytes[fw_start..fw_start + fw_len];
                    if is_firmware_version(fw) {
                        found.insert((
                            String::from_utf8_lossy(order).into_owned(),
                            String::from_utf8_lossy(fw).into_owned(),
                        ));
                    }
                }
            }
        }
        i += 1;
    }
    match found.len() {
        0 => Err(NoCpuDevice::NotFound { station_id }),
        1 => {
            let (order_number, firmware) = found.into_iter().next().expect("len == 1");
            Ok(CpuDevice {
                order_number,
                firmware,
            })
        }
        count => Err(NoCpuDevice::Ambiguous { station_id, count }),
    }
}

/// `6ES7 3xx-xxxxx-xxxx` or `6ES7 4xx-xxxxx-xxxx` (19 ASCII bytes).
fn is_cpu_order_number(b: &[u8]) -> bool {
    b.len() == 19
        && b.starts_with(b"6ES7 ")
        && matches!(b[5], b'3' | b'4')
        && b[6] == b'1'
        && b[7].is_ascii_digit()
        && b[8] == b'-'
        && b[9..14].iter().all(|c| c.is_ascii_alphanumeric())
        && b[14] == b'-'
        && b[15..19].iter().all(|c| c.is_ascii_alphanumeric())
}

/// `V<digits>.<digits>[.<digits>]`.
fn is_firmware_version(b: &[u8]) -> bool {
    let Some(rest) = b.strip_prefix(b"V") else {
        return false;
    };
    let mut parts = rest.split(|&c| c == b'.');
    let Some(major) = parts.next() else {
        return false;
    };
    let Some(minor) = parts.next() else {
        return false;
    };
    let patch = parts.next();
    if parts.next().is_some() {
        return false;
    }
    !major.is_empty()
        && major.iter().all(|c| c.is_ascii_digit())
        && !minor.is_empty()
        && minor.iter().all(|c| c.is_ascii_digit())
        && patch.is_none_or(|p| !p.is_empty() && p.iter().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(order: &str, fw: &str) -> Vec<u8> {
        let mut v = Vec::new();
        v.push(order.len() as u8);
        v.extend_from_slice(order.as_bytes());
        v.push(fw.len() as u8);
        v.extend_from_slice(fw.as_bytes());
        v
    }

    #[test]
    fn scans_single_and_duplicate_cpu_records() {
        let mut blob = vec![0; 16];
        blob.extend_from_slice(&record("6ES7 315-2EH14-0AB0", "V3.2"));
        blob.extend_from_slice(&[0x01, b'2', 0x01, b' ']);
        blob.extend_from_slice(&record("6ES7 315-2EH14-0AB0", "V3.2"));
        let dev = scan_s7h_cpu(&blob, 1).unwrap();
        assert_eq!(dev.order_number, "6ES7 315-2EH14-0AB0");
        assert_eq!(dev.firmware, "V3.2");
        assert_eq!(dev.to_string(), "6ES7 315-2EH14-0AB0/V3.2");
    }

    #[test]
    fn refuses_ambiguous_missing_and_io_module_records() {
        let mut two = record("6ES7 315-2EH14-0AB0", "V3.2");
        two.extend_from_slice(&record("6ES7 318-3EL01-0AB0", "V3.2"));
        assert_eq!(
            scan_s7h_cpu(&two, 1),
            Err(NoCpuDevice::Ambiguous {
                station_id: 1,
                count: 2
            })
        );

        let io_only = record("6ES7 321-1BL00-0AA0", "V1.0");
        assert_eq!(
            scan_s7h_cpu(&io_only, 1),
            Err(NoCpuDevice::NotFound { station_id: 1 })
        );

        let no_fw = b"\x136ES7 315-2EH14-0AB0\x00\x05";
        assert_eq!(
            scan_s7h_cpu(no_fw, 1),
            Err(NoCpuDevice::NotFound { station_id: 1 })
        );
    }
}
