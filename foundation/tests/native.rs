use arx_core::runtime::{Runtime, ServicePlugin};
use arx_foundation::{Config, Location, PluginConfig, Vfs, config_plugin, vfs_plugin};
use tempfile::tempdir;
use toml::Value;

#[test]
fn config_scopes_survive_restart_and_keep_damaged_file() {
    struct Alpha(PluginConfig);
    struct Beta(PluginConfig);
    let home = tempdir().unwrap();
    let make = || {
        Runtime::launch(
            vec![
                ServicePlugin::new("alpha", |c| {
                    c.publish(Alpha(c.get::<Config>()?.for_plugin(c)?))
                })
                .provides::<Alpha>()
                .requires::<Config>(),
                ServicePlugin::new("beta", |c| {
                    c.publish(Beta(c.get::<Config>()?.for_plugin(c)?))
                })
                .provides::<Beta>()
                .requires::<Config>(),
                config_plugin(),
                vfs_plugin(home.path().join("vault"), home.path().join("device")),
            ],
            &["alpha", "beta"],
        )
        .unwrap()
    };
    let app = make();
    let a = &app.services().get::<Alpha>().unwrap().0;
    let b = &app.services().get::<Beta>().unwrap().0;
    for (plugin, scope, value) in [
        (a, Location::Space, "one"),
        (b, Location::Space, "two"),
        (a, Location::Device, "local"),
    ] {
        plugin.set(scope, "theme", Value::from(value)).unwrap();
    }
    let fs = &app.services().get::<Vfs>().unwrap().vault;
    let events = fs.subscribe();
    fs.write("notes/example.arx", b"data").unwrap();
    assert_eq!(events.recv().unwrap(), "notes/example.arx");
    assert_eq!(fs.read("notes/example.arx").unwrap(), b"data");
    assert!(fs.read("../device/plugins/alpha/config.toml").is_err());
    assert!(app.stop().is_empty());
    let app = make();
    let a = &app.services().get::<Alpha>().unwrap().0;
    let b = &app.services().get::<Beta>().unwrap().0;
    assert_eq!(
        a.read(Location::Space).unwrap()["theme"].as_str(),
        Some("one")
    );
    assert_eq!(
        b.read(Location::Space).unwrap()["theme"].as_str(),
        Some("two")
    );
    assert_eq!(
        a.read(Location::Device).unwrap()["theme"].as_str(),
        Some("local")
    );
    let path = home.path().join("vault/.arxhub/plugins/alpha/config.toml");
    std::fs::write(&path, "[").unwrap();
    assert!(
        a.set(Location::Space, "x", Value::from(1))
            .unwrap_err()
            .to_string()
            .contains("plugins/alpha/config.toml")
    );
    assert_eq!(std::fs::read(path).unwrap(), b"[");
}

#[cfg(unix)]
#[test]
fn rejects_redirected_plugin_scope() {
    let root = tempdir().unwrap();
    let vault = root.path().join("vault");
    let device = root.path().join("local");
    std::fs::create_dir_all(vault.join(".arxhub/plugins/beta")).unwrap();
    std::os::unix::fs::symlink("beta", vault.join(".arxhub/plugins/alpha")).unwrap();
    let a = ServicePlugin::new("alpha", |c| {
        c.get::<Config>()?.for_plugin(c)?;
        Ok(())
    })
    .requires::<Config>();
    assert!(
        Runtime::launch(
            vec![config_plugin(), a, vfs_plugin(vault, device)],
            &["alpha"]
        )
        .is_err()
    );
}
