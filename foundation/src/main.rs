use arx_core::runtime::{Runtime, ServicePlugin};
use arx_foundation::{Config, Location, PluginConfig, config_plugin, vfs_plugin};
use std::error::Error;

fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !(5..=6).contains(&args.len()) {
        return Err(
            "Usage: arx-foundation SPACE_DIR DEVICE_DIR space|device get KEY | ... set KEY VALUE"
                .into(),
        );
    }
    let location = match args[2].as_str() {
        "space" => Location::Space,
        "device" => Location::Device,
        _ => return Err("expected space or device".into()),
    };
    let consumer = ServicePlugin::new("settings-cli", |ctx| {
        let config = ctx.get::<Config>()?.for_plugin(ctx)?;
        ctx.publish(config)
    })
    .requires::<Config>()
    .provides::<PluginConfig>();
    let app = Runtime::launch(
        vec![consumer, config_plugin(), vfs_plugin(&args[0], &args[1])],
        &["settings-cli"],
    )?;
    let config = app.services().get::<PluginConfig>()?;
    match (args[3].as_str(), args.get(5)) {
        ("get", None) => {
            let data = config.read(location)?;
            println!("{}", data.get(&args[4]).ok_or("setting is absent")?);
        }
        ("set", Some(value)) => {
            config.set(location, &args[4], toml::Value::String(value.clone()))?
        }
        _ => return Err("expected get KEY or set KEY VALUE".into()),
    }
    for failure in app.stop() {
        eprintln!("{failure}");
    }
    Ok(())
}
