//! A project read from a mapped or network drive cannot be opened by STEP 7 over COM:
//! `Projects.Add` returns a project whose `Programs` collection is empty, so every block
//! copied from it fails as missing. Copy it to a local folder first (the same workaround
//! as passing a local path to `--other` by hand). A VirtIO-FS share is reported by Windows
//! as a fixed drive, though STEP 7 reads it like a network drive, so its file system name
//! is checked as well.

use std::path::{Path, PathBuf};

/// Whether STEP 7 over COM needs a local copy of `path`.
pub(super) fn is_remote(path: &Path) -> bool {
    let text = path.to_string_lossy();
    if text.starts_with(r"\\") || text.starts_with("//") {
        return true;
    }
    #[cfg(windows)]
    {
        let bytes = text.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            let root = [bytes[0] as u16, b':' as u16, b'\\' as u16, 0];
            // SAFETY: a NUL-terminated UTF-16 drive root.
            let kind =
                unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) };
            if kind == 4 {
                // DRIVE_REMOTE
                return true;
            }
            let mut volume = [0u16; 64];
            let mut filesystem = [0u16; 64];
            let (mut serial, mut longest, mut flags) = (0u32, 0u32, 0u32);
            // SAFETY: NUL-terminated drive root and the buffer sizes in UTF-16 code units.
            let ok = unsafe {
                windows_sys::Win32::Storage::FileSystem::GetVolumeInformationW(
                    root.as_ptr(),
                    volume.as_mut_ptr(),
                    volume.len() as u32,
                    &mut serial,
                    &mut longest,
                    &mut flags,
                    filesystem.as_mut_ptr(),
                    filesystem.len() as u32,
                )
            };
            if ok != 0 {
                let len = filesystem
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(filesystem.len());
                let name = String::from_utf16_lossy(&filesystem[..len]);
                return is_virtual_share(&name);
            }
            return false;
        }
    }
    false
}

/// Whether a file system is a host share Windows reports as a fixed drive (VirtIO-FS: the
/// VM's mapped host folder, which STEP 7 still cannot read over COM).
#[cfg(any(windows, test))]
fn is_virtual_share(filesystem: &str) -> bool {
    filesystem.eq_ignore_ascii_case("VirtIO-FS")
}

/// Copies the project tree at `from` into `to`, replacing an older copy there.
pub(super) fn copy_project(from: &Path, to: &Path) -> Result<(), String> {
    if to.exists() {
        std::fs::remove_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    copy_tree(from, to)
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    let meta = std::fs::metadata(from).map_err(|e| format!("{}: {e}", from.display()))?;
    if meta.is_dir() {
        std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
        let entries = std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("{}: {e}", from.display()))?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else {
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::copy(from, to).map_err(|e| format!("{}: {e}", from.display()))?;
    }
    Ok(())
}

/// Where a staged copy of `path` goes under `out`.
pub(super) fn destination(out: &Path, slot: &str, path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .unwrap_or_else(|| std::ffi::OsStr::new(slot));
    out.join("staged").join(slot).join(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("s7daemon-stage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn mapped_and_network_paths_are_remote_but_local_paths_are_not() {
        assert!(is_remote(Path::new(r"\\server\share\plant")));
        assert!(is_remote(Path::new("//server/share/plant")));
        assert!(!is_remote(Path::new("/tmp/plant")));
    }

    #[test]
    fn a_virtio_fs_share_is_remote_although_its_drive_is_fixed() {
        assert!(is_virtual_share("VirtIO-FS"));
        assert!(is_virtual_share("virtio-fs"));
        assert!(!is_virtual_share("NTFS"));
        assert!(!is_virtual_share(""));
    }

    #[test]
    fn a_project_tree_is_copied_and_replaces_an_older_copy() {
        let root = scratch("copy");
        let from = root.join("from");
        std::fs::create_dir_all(from.join("00000001")).unwrap();
        std::fs::write(from.join("Plant.s7p"), b"project").unwrap();
        std::fs::write(from.join("00000001/BAUSTEIN.DBF"), b"blocks").unwrap();
        let out = root.join("out");
        let to = destination(&out, "other", &from);
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(to.join("stale"), b"old").unwrap();
        copy_project(&from, &to).unwrap();
        assert_eq!(std::fs::read(to.join("Plant.s7p")).unwrap(), b"project");
        assert_eq!(
            std::fs::read(to.join("00000001/BAUSTEIN.DBF")).unwrap(),
            b"blocks"
        );
        assert!(!to.join("stale").exists());
        let _ = std::fs::remove_dir_all(root);
    }
}
