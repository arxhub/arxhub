use arx_siyuan::read_zip;
use std::{collections::BTreeMap, fs::File, process::ExitCode};

fn main() -> ExitCode {
    let Some(path) = std::env::args_os().nth(1) else {
        eprintln!("Usage: cargo run -p arx-siyuan --example dry_run -- EXPORT.zip");
        return ExitCode::FAILURE;
    };
    let Ok(input) = File::open(path) else {
        eprintln!("Could not open the archive.");
        return ExitCode::FAILURE;
    };
    let archive = match read_zip(input) {
        Ok(archive) => archive,
        Err(_) => {
            eprintln!("Could not create an import plan.");
            return ExitCode::FAILURE;
        }
    };
    let report = &archive.plan.report;
    let mut issues = BTreeMap::new();
    for issue in &report.issues {
        *issues.entry(issue.kind).or_insert(0) += 1;
    }
    println!(
        "{}",
        serde_json::json!({
            "notes": report.notes,
            "assets": report.assets,
            "asset_bytes": report.asset_bytes,
            "issues": issues,
        })
    );
    ExitCode::SUCCESS
}
