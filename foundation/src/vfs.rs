use cap_fs_ext::DirExt;
use cap_std::fs::{Dir, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use uuid::Uuid;

#[derive(Clone)]
pub struct Directory {
    dir: Arc<Dir>,
    changes: Arc<Mutex<Vec<mpsc::Sender<String>>>>,
}

impl Directory {
    fn new(dir: Dir) -> Self {
        Self {
            dir: Arc::new(dir),
            changes: Default::default(),
        }
    }

    fn child(&self, name: &str) -> io::Result<Self> {
        if let Err(error) = self.dir.create_dir(name)
            && error.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(error);
        }
        Ok(Self::new(self.dir.open_dir_nofollow(name)?))
    }

    fn parent(&self, path: &str, create: bool) -> io::Result<(Dir, String)> {
        let path = Path::new(path);
        if path
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(io::Error::other("expected relative path without traversal"));
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| io::Error::other("expected filename"))?;
        let mut dir = self.dir.try_clone()?;
        for component in path.parent().unwrap().components() {
            if create
                && let Err(error) = dir.create_dir(component.as_os_str())
                && error.kind() != io::ErrorKind::AlreadyExists
            {
                return Err(error);
            }
            dir = dir.open_dir_nofollow(component.as_os_str())?;
        }
        Ok((dir, name.to_string()))
    }

    pub fn read(&self, path: &str) -> io::Result<Vec<u8>> {
        use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
        use std::io::Read;
        let (dir, name) = self.parent(path, false)?;
        let mut data = Vec::new();
        dir.open_with(
            name,
            OpenOptions::new().read(true).follow(FollowSymlinks::No),
        )?
        .read_to_end(&mut data)?;
        Ok(data)
    }

    pub fn write(&self, path: &str, bytes: &[u8]) -> io::Result<()> {
        let (dir, name) = self.parent(path, true)?;
        let temp = format!(".pending-{}", Uuid::new_v4());
        let mut file = dir.open_with(&temp, OpenOptions::new().write(true).create_new(true))?;
        let commit: io::Result<()> = (|| {
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            dir.rename(&temp, &dir, name)?;
            #[cfg(unix)]
            dir.open(".")?.sync_all()?;
            Ok(())
        })();
        if commit.is_err() {
            let _ = dir.remove_file(temp);
        }
        commit?;
        self.changes
            .lock()
            .unwrap()
            .retain(|listener| listener.send(path.to_owned()).is_ok());
        Ok(())
    }

    pub fn subscribe(&self) -> mpsc::Receiver<String> {
        let (send, recv) = mpsc::channel();
        self.changes.lock().unwrap().push(send);
        recv
    }

    pub(crate) fn lock_config(&self) -> io::Result<std::fs::File> {
        use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
        let file = self
            .dir
            .open_with(
                ".config.lock",
                OpenOptions::new()
                    .create(true)
                    .read(true)
                    .write(true)
                    .follow(FollowSymlinks::No),
            )?
            .into_std();
        fs4::fs_std::FileExt::lock_exclusive(&file)?;
        Ok(file)
    }
}

#[derive(Clone)]
pub struct Vfs {
    pub vault: Directory,
    root: PathBuf,
    shared: Directory,
    local: Directory,
}

impl Vfs {
    pub fn open(workspace: &Path, device: &Path) -> io::Result<Self> {
        for root in [workspace, device] {
            std::fs::create_dir_all(root)?;
        }
        let workspace = workspace.canonicalize()?;
        let device = device.canonicalize()?;
        if workspace.starts_with(&device) || device.starts_with(&workspace) {
            return Err(io::Error::other(
                "workspace and device state must be separate directories",
            ));
        }
        let root = |path: &Path| {
            Dir::open_ambient_dir(path, cap_std::ambient_authority()).map(Directory::new)
        };
        let vault = root(&workspace)?;
        let shared = vault.child(".arxhub")?.child("plugins")?;
        Ok(Self {
            root: workspace,
            vault,
            shared,
            local: root(&device)?.child("plugins")?,
        })
    }

    pub fn working_folder(&self) -> &Path {
        &self.root
    }

    pub(crate) fn scope(&self, id: &str) -> io::Result<(Directory, Directory)> {
        if id.is_empty()
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
            || id.starts_with('.')
        {
            return Err(io::Error::other("invalid plugin ID"));
        }
        Ok((self.shared.child(id)?, self.local.child(id)?))
    }
}
