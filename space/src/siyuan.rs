//! Native SiYuan attachment import through the encrypted LFS transfer paths.
use crate::{Result, lfs::LfsQueue, lfs_format::parse_pointer};
use arx_collaboration::Replica;
use arx_relay::{LfsClient, SpaceKey};
use arx_siyuan::{ImportArchive, ImportAsset};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Read, Seek, Write},
    path::Path,
};

fn for_new_assets<R: Read + Seek>(
    archive: &mut ImportArchive<R>,
    replica: &Replica,
    mut publish: impl FnMut(&Path, &ImportAsset) -> Result<()>,
) -> Result<usize> {
    let existing = replica
        .objects()?
        .into_iter()
        .map(|object| (object.path, object.id))
        .collect::<BTreeMap<_, _>>();
    let mut handled = BTreeSet::new();
    for asset in archive.plan.assets.clone() {
        if let Some(id) = existing.get(&asset.path) {
            // Imported paths already include the plaintext digest. Keep the existing immutable reference.
            if parse_pointer(&replica.file(id)?)?.bytes() != asset.size {
                return Err(arx_i18n::tr!(
                    "Import will not overwrite the existing attachment {}",
                    asset.path
                )
                .into());
            }
            continue;
        }
        if !handled.insert(asset.path.clone()) {
            continue;
        }
        let mut file = tempfile::NamedTempFile::new()?;
        archive.copy_asset(&asset, &mut file)?;
        file.flush()?;
        publish(file.path(), &asset)?;
    }
    Ok(handled.len())
}

pub fn stage_assets<R: Read + Seek>(
    archive: &mut ImportArchive<R>,
    replica: &Replica,
    queue: &LfsQueue,
) -> Result<usize> {
    for_new_assets(archive, replica, |source, asset| {
        queue.stage(source, &asset.path)
    })
}

pub fn upload_assets<R: Read + Seek>(
    archive: &mut ImportArchive<R>,
    replica: &mut Replica,
    lfs: &LfsClient<'_>,
    key: &SpaceKey,
) -> Result<()> {
    let mut pointers = Vec::new();
    for_new_assets(archive, replica, |source, asset| {
        let (pointer, _) = lfs.put_file(key, source, None)?;
        pointers.push((asset.path.clone(), pointer));
        Ok(())
    })?;
    for (path, pointer) in pointers {
        replica.create(&path, pointer.to_string().as_bytes())?;
    }
    Ok(())
}
