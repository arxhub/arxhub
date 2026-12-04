//! Public address book. Profiles and relay URLs stay in memory.
use crate::{Result, storage::Store};
use std::collections::BTreeSet;

const PREFIX: &str = "arxhub.shared-space-v1-";

fn address(name: &str) -> Option<&str> {
    name.strip_prefix(PREFIX).filter(|id| {
        id.len() == 64
            && id
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn load(store: &Store) -> Result<BTreeSet<String>> {
    use std::{fs, io};
    let entries = match fs::read_dir(&store.dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(error) => return Err(error.into()),
    };
    let mut ids = BTreeSet::new();
    for entry in entries {
        let entry = entry?;
        if let Some(id) = entry.file_name().to_str().and_then(address)
            && entry.file_type()?.is_file()
        {
            ids.insert(id.into());
        }
    }
    Ok(ids)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn remember(store: &Store, id: &str) -> Result<()> {
    use std::{fs, io};
    let name = format!("{PREFIX}{id}");
    address(&name).ok_or(arx_i18n::tr!("Invalid space address"))?;
    fs::create_dir_all(&store.dir)?;
    match fs::File::options()
        .write(true)
        .create_new(true)
        .open(store.dir.join(name))
    {
        Ok(file) => file.sync_all()?,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
        Err(error) => return Err(error.into()),
    }
    #[cfg(unix)]
    fs::File::open(&store.dir)?.sync_all()?;
    Ok(())
}

#[cfg(target_arch = "wasm32")]
pub fn load(store: &Store) -> Result<BTreeSet<String>> {
    let storage = store.browser()?;
    let error = arx_i18n::tr!("Could not read the list of shared spaces");
    let mut ids = BTreeSet::new();
    for index in 0..storage.length().map_err(|_| error)? {
        if let Some(id) = storage
            .key(index)
            .map_err(|_| error)?
            .as_deref()
            .and_then(address)
        {
            ids.insert(id.into());
        }
    }
    Ok(ids)
}

#[cfg(target_arch = "wasm32")]
pub fn remember(store: &Store, id: &str) -> Result<()> {
    let name = format!("{PREFIX}{id}");
    address(&name).ok_or(arx_i18n::tr!("Invalid space address"))?;
    store
        .browser()?
        .set_item(&name, "")
        .map_err(|_| arx_i18n::tr!("Could not save the list of shared spaces").into())
}
