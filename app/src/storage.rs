use std::io;

const SHEETS_ENABLED: &str = "arxhub.device.sheets-enabled";

#[derive(Clone)]
pub struct Store {
    #[cfg(not(target_arch = "wasm32"))]
    pub dir: std::path::PathBuf,
}

impl Store {
    pub fn device_value(&self, key: &str) -> io::Result<Option<String>> {
        #[cfg(not(target_arch = "wasm32"))]
        return read_optional(self.dir.join("device").join(key));
        #[cfg(target_arch = "wasm32")]
        self.browser()?
            .get_item(key)
            .map_err(|_| io::Error::other(arx_i18n::tr!("Could not read setting {key}"; key)))
    }

    pub fn sheets_enabled(&self, fallback: bool) -> io::Result<bool> {
        let value = self.device_value(SHEETS_ENABLED)?;
        value.as_deref().map_or(Ok(fallback), |raw| {
            raw.parse().map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    arx_i18n::tr!("Invalid spreadsheet setting"),
                )
            })
        })
    }

    pub fn set_sheets_enabled(&self, enabled: bool) -> io::Result<()> {
        self.set_device_value(SHEETS_ENABLED, if enabled { "true" } else { "false" })
    }

    pub fn set_device_value(&self, key: &str, value: &str) -> io::Result<()> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let dir = self.dir.join("device");
            std::fs::create_dir_all(&dir)?;
            write_atomic(&dir, key, value.as_bytes())
        }
        #[cfg(target_arch = "wasm32")]
        self.browser()?
            .set_item(key, value)
            .map_err(|_| io::Error::other(arx_i18n::tr!("Could not save setting {key}"; key)))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn read(&self) -> io::Result<Option<String>> {
        read_optional(self.dir.join(arx_space::legacy::LEGACY_FILE))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn write(&self, expected: Option<&str>, raw: &str) -> io::Result<()> {
        use std::fs;
        fs::create_dir_all(&self.dir)?;
        let lock = fs::File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.dir.join("workspace.lock"))?;
        lock_file(&lock, true)?;
        match fs::symlink_metadata(self.dir.join(arx_space::legacy::LOCAL_FILE)) {
            Ok(_) => return Err(workspace_migrated()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        self.check_version(expected)?;
        // One rename commits the document and its companion workbook together.
        write_atomic(&self.dir, arx_space::legacy::LEGACY_FILE, raw.as_bytes())
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn browser(&self) -> io::Result<web_sys::Storage> {
        web_sys::window()
            .and_then(|w| w.local_storage().ok())
            .flatten()
            .ok_or_else(|| io::Error::other(arx_i18n::tr!("Browser local storage unavailable")))
    }

    #[cfg(target_arch = "wasm32")]
    pub fn read(&self) -> io::Result<Option<String>> {
        self.browser()?
            .get_item(arx_space::legacy::LEGACY_STORAGE_KEY)
            .map_err(|_| io::Error::other(arx_i18n::tr!("Could not read note in browser")))
    }

    #[cfg(target_arch = "wasm32")]
    /// The caller holds `arx_space::legacy::LOCAL_WORKSPACE_LOCK`.
    pub fn write(&self, expected: Option<&str>, raw: &str) -> io::Result<()> {
        let storage = self.browser()?;
        if storage
            .get_item(arx_space::legacy::LOCAL_STORAGE_KEY)
            .map_err(|_| {
                io::Error::other(arx_i18n::tr!("Could not check the note version in browser"))
            })?
            .is_some()
        {
            return Err(workspace_migrated());
        }
        self.check_version(expected)?;
        storage
            .set_item(arx_space::legacy::LEGACY_STORAGE_KEY, raw)
            .map_err(|_| io::Error::other(arx_i18n::tr!("Browser could not save the note")))
    }

    fn check_version(&self, expected: Option<&str>) -> io::Result<()> {
        if self.read()?.as_deref() != expected {
            return Err(io::Error::other(arx_i18n::tr!(
                "Another instance has saved changes. Reopen the note."
            )));
        }
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn write_atomic(dir: &std::path::Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let mut pending = tempfile::NamedTempFile::new_in(dir)?;
    pending.write_all(bytes)?;
    pending.as_file().sync_all()?;
    pending.persist(dir.join(name))?;
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn read_optional(path: std::path::PathBuf) -> io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(raw) => Ok(Some(raw)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn workspace_migrated() -> io::Error {
    io::Error::other(arx_i18n::tr!(
        "Note storage has been migrated. Reopen the note."
    ))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn lock_file(file: &std::fs::File, wait: bool) -> io::Result<()> {
    #[cfg(not(target_os = "android"))]
    {
        if wait {
            file.lock()
        } else {
            file.try_lock().map_err(io::Error::from)
        }
    }
    #[cfg(target_os = "android")]
    {
        use std::os::fd::AsRawFd;

        // std leaves File::lock unsupported on Android. The NDK lock lasts until the file closes.
        let flags = libc::LOCK_EX | if wait { 0 } else { libc::LOCK_NB };
        while unsafe { libc::flock(file.as_raw_fd(), flags) } != 0 {
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use arx_space::legacy::SavedNote;
    #[test]
    fn rejects_a_stale_save_without_changing_either_file() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store {
            dir: tmp.path().into(),
        };
        store.write(None, "first").unwrap();
        store.write(Some("first"), "second").unwrap();
        assert!(store.write(Some("first"), "third").is_err());
        assert_eq!(store.read().unwrap().as_deref(), Some("second"));
    }

    #[test]
    fn legacy_write_does_not_replace_data_after_cutover() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store {
            dir: tmp.path().into(),
        };
        let legacy = serde_json::to_string(&SavedNote {
            object_ids: None,
            note: include_str!("../../editor/fixtures/Заметка.arx").into(),
            workbook: include_str!("../../editor/fixtures/План.arxs").into(),
            sheets_enabled: true,
        })
        .unwrap();
        store.write(None, &legacy).unwrap();
        arx_space::legacy::migrate_dir(tmp.path()).unwrap().unwrap();
        assert!(store.write(Some(&legacy), "new legacy data").is_err());
        assert_eq!(store.read().unwrap().as_deref(), Some(legacy.as_str()));
    }
}
