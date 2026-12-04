use pglite_oxide::{Pglite, extensions};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = tempfile::tempdir()?;
    for script in [include_str!("../setup.sql"), include_str!("../verify.sql")] {
        let mut db = Pglite::builder()
            .path(data_dir.path())
            .extensions([extensions::PG_TRGM, extensions::UNACCENT])
            .open()?;
        db.exec(script, None)?;
        db.close()?;
    }
    println!("PGlite reopened the local database and found Hôtel using pg_trgm and unaccent.");
    Ok(())
}
