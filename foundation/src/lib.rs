//! Native working-folder storage and per-plugin TOML settings.
mod vfs;

use arx_core::runtime::{Context, ServicePlugin};
use std::io;
use std::path::{Path, PathBuf};
pub use vfs::{Directory, Vfs};

#[derive(Clone, Copy)]
pub enum Location {
    Space,
    Device,
}

#[derive(Clone)]
pub struct Config(Vfs);

#[derive(Clone)]
pub struct PluginConfig {
    owner: String,
    space: Directory,
    device: Directory,
}

impl Config {
    pub fn for_plugin(&self, context: &Context<'_>) -> io::Result<PluginConfig> {
        let (space, device) = self.0.scope(context.id())?;
        Ok(PluginConfig {
            owner: context.id().into(),
            space,
            device,
        })
    }
}

impl PluginConfig {
    fn dir(&self, location: Location) -> &Directory {
        match location {
            Location::Space => &self.space,
            Location::Device => &self.device,
        }
    }

    pub fn read(&self, location: Location) -> io::Result<toml::Table> {
        let bytes = match self.dir(location).read("config.toml") {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Default::default()),
            Err(e) => return Err(e),
        };
        let bucket = match location {
            Location::Space => "space",
            Location::Device => "device",
        };
        let invalid = |e: String| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{bucket}/plugins/{}/config.toml: {e}", self.owner),
            )
        };
        let raw = std::str::from_utf8(&bytes).map_err(|e| invalid(e.to_string()))?;
        toml::from_str(raw).map_err(|e| invalid(e.to_string()))
    }

    pub fn get(
        &self,
        location: Location,
        key: &str,
        default: toml::Value,
    ) -> io::Result<toml::Value> {
        Ok(self.read(location)?.remove(key).unwrap_or(default))
    }

    pub fn set(&self, location: Location, key: &str, value: toml::Value) -> io::Result<()> {
        let dir = self.dir(location);
        let _lock = dir.lock_config()?;
        let mut data = self.read(location)?;
        data.insert(key.into(), value);
        dir.write(
            "config.toml",
            toml::to_string(&data).map_err(io::Error::other)?.as_bytes(),
        )
    }
}

pub fn vfs_plugin(workspace: impl AsRef<Path>, device: impl AsRef<Path>) -> ServicePlugin {
    let (workspace, device): (PathBuf, PathBuf) =
        (workspace.as_ref().into(), device.as_ref().into());
    ServicePlugin::new("vfs", move |ctx| {
        ctx.publish(Vfs::open(&workspace, &device)?)
    })
    .provides::<Vfs>()
}

pub fn config_plugin() -> ServicePlugin {
    ServicePlugin::new("config", |ctx| {
        ctx.publish(Config(ctx.get::<Vfs>()?.clone()))
    })
    .provides::<Config>()
    .requires::<Vfs>()
}
