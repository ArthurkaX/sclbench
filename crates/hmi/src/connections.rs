//! Connection parameters: DEVICE_S7 (the S7ONLINE interface, HMI address,
//! bus profile, highest station and speed code) and CONNECTION_S7 (name,
//! device index, network type, PLC address, rack and slot).

use crate::record::SkippedRecord;
use crate::strings::read_utf16le;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceS7 {
    /// "S7ONLINE" when the record names it, otherwise "?" as in the
    /// reference parser.
    pub interface: String,
    pub hmi_address: Option<u8>,
    pub bus_profile: Option<u8>,
    pub highest_station: Option<u8>,
    pub speed_code: u32,
}

impl DeviceS7 {
    /// The reference parser's baudrate names; a code not in the table is
    /// printed in hex (the 13 panels checked carry 0x08520000, not in it).
    pub fn baudrate(&self) -> String {
        match self.speed_code {
            0x0008_5200 => "187.5 kbps".into(),
            0x0080_5200 => "1.5 Mbps".into(),
            0x0016_e360 => "1.5 Mbps".into(),
            0x0004_93e0 => "300 kbps".into(),
            0x0000_4b00 => "19.2 kbps".into(),
            0x0000_2580 => "9.6 kbps".into(),
            code => format!("0x{code:08x}"),
        }
    }
}

impl fmt::Display for DeviceS7 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "interface={}, hmi address={}, bus profile={}, highest station={}, baudrate={}",
            self.interface,
            option(self.hmi_address),
            option(self.bus_profile),
            option(self.highest_station),
            self.baudrate()
        )
    }
}

fn option<T: fmt::Display>(value: Option<T>) -> String {
    value.map_or_else(|| "?".into(), |v| v.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionS7 {
    pub name: String,
    pub device_index: u16,
    pub network_type: u16,
    pub plc_address: u16,
    pub rack: u8,
    pub slot: u8,
}

fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
    let bytes = data.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn align4(value: usize) -> usize {
    (value + 3) & !3
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

pub fn parse_devices(records: &[Option<&[u8]>], skipped: &mut Vec<SkippedRecord>) -> Vec<DeviceS7> {
    let mut devices = Vec::new();
    for (index, record) in records.iter().enumerate() {
        let Some(dr) = record else { continue };
        let Some(pos_s7) = find_bytes(dr, b"S7ONLINE") else {
            devices.push(DeviceS7 {
                interface: "?".into(),
                hmi_address: None,
                bus_profile: None,
                highest_station: None,
                speed_code: 0,
            });
            continue;
        };
        if pos_s7 < 22 || pos_s7 >= dr.len() {
            skipped.push(SkippedRecord {
                section: "DEVICE_S7".into(),
                index,
                reason: "S7ONLINE is closer to the start of the record than 22 bytes".into(),
            });
            continue;
        }
        let speed_code = if pos_s7 + 40 <= dr.len() {
            read_u32(dr, pos_s7 + 36).unwrap_or(0)
        } else {
            0
        };
        devices.push(DeviceS7 {
            interface: "S7ONLINE".into(),
            hmi_address: Some(dr[pos_s7 - 22]),
            bus_profile: Some(dr[pos_s7 - 21]),
            highest_station: Some(dr[pos_s7 - 4]),
            speed_code,
        });
    }
    devices
}

pub fn parse_connections(
    records: &[Option<&[u8]>],
    skipped: &mut Vec<SkippedRecord>,
) -> Vec<ConnectionS7> {
    let mut connections = Vec::new();
    for (index, record) in records.iter().enumerate() {
        let Some(cr) = record else { continue };
        let Some(name_len) = read_u16(cr, 2) else {
            skipped.push(SkippedRecord {
                section: "CONNECTION_S7".into(),
                index,
                reason: "name length past the end of the record".into(),
            });
            continue;
        };
        let name_end = 4 + usize::from(name_len) * 2;
        let Some(name_bytes) = cr.get(4..name_end) else {
            skipped.push(SkippedRecord {
                section: "CONNECTION_S7".into(),
                index,
                reason: "connection name past the end of the record".into(),
            });
            continue;
        };
        let name = read_utf16le(name_bytes);
        let m = align4(name_end);
        let Some(header) = cr.get(m..m + 20) else {
            skipped.push(SkippedRecord {
                section: "CONNECTION_S7".into(),
                index,
                reason: "connection header past the end of the record".into(),
            });
            continue;
        };
        let _ = header;
        let device_index = read_u16(cr, m + 6).unwrap_or(0);
        let network_type = read_u16(cr, m + 16).unwrap_or(0);
        let plc_address = read_u16(cr, m + 18).unwrap_or(0);
        let rack = if m + 39 < cr.len() { cr[m + 38] } else { 0 };
        let slot = if m + 40 <= cr.len() { cr[m + 39] } else { 0 };
        connections.push(ConnectionS7 {
            name,
            device_index,
            network_type,
            plc_address,
            rack,
            slot,
        });
    }
    connections
}
