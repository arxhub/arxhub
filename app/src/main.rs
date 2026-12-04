#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    arx_demo::run_desktop()
}

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
fn main() {}
