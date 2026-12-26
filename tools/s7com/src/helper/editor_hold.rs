//! Holds one `S7kafapx.exe` COM server alive across a multi-block `GenerateSource` pass.
//!
//! When no editor is running, STEP 7 spawns and exits a fresh `S7kafapx.exe` for every
//! `GenerateSource` call (~5 s per block). Holding one COM instance of the editor's local
//! server CLSID makes STEP 7 reuse it for the entire pass (~19 s for 445 blocks) and exit
//! cleanly on its own once the reference is released.

use super::project::Log;
use s7com::protocol::{Item, ItemKind};

/// Whether a `GenerateSource` pass should hold the editor COM server: `true` for a full
/// pass (`only` is `None`) or when at least two blocks are requested.
pub fn should_hold(only: Option<&[Item]>) -> bool {
    match only {
        None => true,
        Some(items) => items.iter().filter(|w| w.kind == ItemKind::Block).count() >= 2,
    }
}

/// RAII guard for the editor COM server. Releases the reference on drop and waits (pumping
/// messages, bounded) for any editor process started by this pass to exit on its own.
pub struct EditorHold<'a> {
    #[cfg(windows)]
    raw: *mut core::ffi::c_void,
    #[cfg(windows)]
    before: std::collections::BTreeSet<u32>,
    #[cfg(windows)]
    log: &'a Log,
    #[cfg(not(windows))]
    _log: core::marker::PhantomData<&'a Log>,
}

impl<'a> EditorHold<'a> {
    /// Creates one `S7kafapx.exe` local server instance, or logs one line and returns an
    /// inert guard if creation fails so the pass continues as before.
    pub fn open(log: &'a Log) -> Self {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance};
            use windows_sys::core::GUID;

            // {AAF82EEA-A253-11CE-A376-0020AF4C8E06} (LocalServer32: S7kafapx.exe)
            const CLSID_S7KAFAPX: GUID = GUID::from_u128(0xAAF82EEA_A253_11CE_A376_0020AF4C8E06);
            // {00000000-0000-0000-C000-000000000046} (IUnknown)
            const IID_IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_C000_000000000046);

            let before = editor_pids();
            let mut raw = core::ptr::null_mut();
            // SAFETY: COM is initialized on this STA thread; all pointers are valid and non-null
            // for the duration of the call, and `raw` is released in `Drop`.
            let hr = unsafe {
                CoCreateInstance(
                    &CLSID_S7KAFAPX,
                    core::ptr::null_mut(),
                    CLSCTX_LOCAL_SERVER,
                    &IID_IUNKNOWN,
                    &mut raw,
                )
            };
            if hr < 0 || raw.is_null() {
                log.say(&format!("editor hold skipped: CoCreateInstance 0x{hr:08X}"));
                return Self {
                    raw: core::ptr::null_mut(),
                    before,
                    log,
                };
            }
            Self { raw, before, log }
        }
        #[cfg(not(windows))]
        {
            let _ = log;
            Self {
                _log: core::marker::PhantomData,
            }
        }
    }
}

impl Drop for EditorHold<'_> {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use s7com::protocol::Editor;
            use std::time::Duration;

            if self.raw.is_null() {
                return;
            }
            // SAFETY: `self.raw` is a non-null `IUnknown` returned by `CoCreateInstance`, and is
            // cleared immediately so `Release` is called exactly once.
            unsafe {
                // IUnknown vtable: QueryInterface (0), AddRef (1), Release (2)
                let vtbl = *(self.raw
                    as *const *const unsafe extern "system" fn(*mut core::ffi::c_void) -> u32);
                let release = *vtbl.add(2);
                release(self.raw);
            }
            self.raw = core::ptr::null_mut();
            let ours: Vec<u32> = editor_pids().difference(&self.before).copied().collect();
            super::editors::wait_gone(
                Editor::Stl,
                &ours,
                Duration::from_secs(5),
                "after releasing editor hold",
                self.log,
            );
        }
    }
}

#[cfg(windows)]
fn editor_pids() -> std::collections::BTreeSet<u32> {
    super::win::pids_of("S7kafapx.exe").into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use s7com::protocol::Program;

    fn item(kind: ItemKind, name: &str) -> Item {
        Item {
            program: Program {
                name: "P".into(),
                parent: String::new(),
                station: String::new(),
                cpu: String::new(),
            },
            kind,
            name: name.into(),
        }
    }

    #[test]
    fn holds_for_full_pass_or_multiple_blocks_only() {
        assert!(should_hold(None));
        assert!(!should_hold(Some(&[])));
        assert!(!should_hold(Some(&[item(ItemKind::Block, "FC1")])));
        assert!(!should_hold(Some(&[
            item(ItemKind::Source, "S1"),
            item(ItemKind::Symbols, "Symbols"),
        ])));
        assert!(should_hold(Some(&[
            item(ItemKind::Block, "FC1"),
            item(ItemKind::Block, "FC2"),
        ])));
    }
}
