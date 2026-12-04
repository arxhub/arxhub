use std::{collections::HashMap, path::PathBuf};

fn main() {
    let config = slint_build::CompilerConfiguration::new()
        .with_library_paths(HashMap::from([(
            "uikit".into(),
            PathBuf::from(arx_uikit::SLINT_LIBRARY),
        )]))
        .with_style("fluent".into());
    slint_build::compile_with_config("tests/harness.slint", config).expect("compile UIKit harness");
}
