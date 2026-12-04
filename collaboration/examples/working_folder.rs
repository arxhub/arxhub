#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use arx_collaboration::{Checkout, Replica};
    use std::fs;

    let folder = tempfile::tempdir()?;
    fs::write(
        folder.path().join("Заметка.arx"),
        include_bytes!("../../editor/fixtures/Заметка.arx"),
    )?;
    fs::write(
        folder.path().join("План.arxs"),
        include_bytes!("../../editor/fixtures/План.arxs"),
    )?;
    let mut left = Checkout::open(folder.path())?;
    assert!(left.reconcile()?.is_empty());
    let note = left.replica().resolve_path("Заметка.arx")?.unwrap().id;
    let book = left.replica().resolve_path("План.arxs")?.unwrap().id;
    let row = left.replica().rows(&book)?[1].id.clone();
    let original = left.replica().text(&note)?;
    let heads = left.replica_mut().heads();
    let mut right = Replica::load(&left.replica_mut().save())?;

    left.replica_mut().splice_text(&note, 0, 0, "Сегодня: ")?;
    left.replica_mut().set_cell(&book, &row, "B", "6")?;
    right.splice_text(&note, original.chars().count(), 0, " Готово.")?;
    let inserted = right.insert_row(&book, 1)?;
    right.set_cell(&book, &inserted, "A", "Новая задача")?;
    let updates = right.changes_since(&heads);
    for update in updates.iter().rev() {
        left.replica_mut().absorb(update)?;
    }

    fs::rename(
        folder.path().join("План.arxs"),
        folder.path().join("Задачи.arxs"),
    )?;
    left.materialize()?;
    drop(left);

    let mut reopened = Checkout::open(folder.path())?;
    assert!(reopened.reconcile()?.is_empty());
    let doc = reopened.replica();
    assert_eq!(doc.text(&note)?, format!("Сегодня: {original} Готово."));
    assert_eq!(doc.links(&note)?, vec![book.clone()]);
    assert_eq!(doc.object(&book)?.path, "Задачи.arxs");
    assert_eq!(doc.rows(&book)?[1].id, inserted);
    assert_eq!(doc.rows(&book)?[2].id, row);
    assert_eq!(doc.cell(&book, &row, "B")?.as_deref(), Some("6"));

    println!("{}", doc.text(&note)?);
    println!(
        "Книга {} и строка {} сохранили идентификаторы.",
        doc.object(&book)?.path,
        row
    );
    println!(
        "После повторного открытия доступно версий: {}.",
        reopened.replica_mut().history().len()
    );
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn main() {}
