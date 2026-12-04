#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [address, state_file] = args.as_slice() else {
        return Err("Usage: arx-relay <listen-addr> <state-file>".into());
    };
    let address = address.to_str().ok_or("listen address must be UTF-8")?;
    let mut relay = arx_relay::Relay::open(state_file)?;
    let server = tiny_http::Server::http(address)?;
    println!(
        "Relay listening at http://{}/commands",
        server.server_addr()
    );
    relay.run(&server);
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn main() {}
