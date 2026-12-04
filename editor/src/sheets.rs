use crate::{DEMO_WORKBOOK_PATH, Document, EditorError, EditorExtension};
use arx_core::{Extensions, Plugin, PluginManifest, PluginResult};
use serde_json::Value;

pub const SHEETS_MANIFEST: PluginManifest = PluginManifest {
    name: "sheets",
    essential: false,
};
pub const SHEET_BLOCK: &str = "spreadsheet_embed";
const CONTRIBUTION: &str = "arxhub.sheets.embed";
const CONTRIBUTION_VERSION: u64 = 1;

#[derive(Default)]
pub struct SheetsPlugin;

impl Plugin for SheetsPlugin {
    fn create(&mut self, extensions: &mut Extensions) -> PluginResult {
        extensions.register(SheetsExtension)
    }

    fn configure(&mut self, extensions: &mut Extensions) -> PluginResult {
        extensions.get_mut::<EditorExtension>()?.register_block(
            SHEET_BLOCK,
            CONTRIBUTION,
            CONTRIBUTION_VERSION,
        )?;
        Ok(())
    }
}

pub struct SheetsExtension;

pub struct SheetBlock {
    pub path: String,
    pub sheet: String,
    pub range: String,
    pub rows: Vec<Vec<Cell>>,
}

pub struct Cell {
    pub address: String,
    pub text: String,
}

impl SheetsExtension {
    pub fn block(&self, document: &Document, index: usize) -> Result<SheetBlock, EditorError> {
        let embed = Embed::open(document, index)?;
        let cells = document
            .companion
            .pointer(&embed.cells)
            .expect("validated cell map");
        let mut rows = Vec::new();
        for row in embed.from.row..=embed.to.row {
            let mut cells_in_row = Vec::new();
            for column in embed.from.column..=embed.to.column {
                let address = Point { row, column }.address();
                let text = cells.get(&address).map_or(Ok(""), |cell| {
                    cell.as_str()
                        .ok_or(EditorError(arx_i18n::msgid!("Invalid cell value")))
                })?;
                cells_in_row.push(Cell {
                    address,
                    text: text.into(),
                });
            }
            rows.push(cells_in_row);
        }
        Ok(SheetBlock {
            path: embed.path.into(),
            sheet: embed.sheet.into(),
            range: embed.range.into(),
            rows,
        })
    }

    pub fn edit_cell(
        &self,
        document: &mut Document,
        index: usize,
        address: &str,
        text: &str,
    ) -> Result<bool, EditorError> {
        let embed = Embed::open(document, index)?;
        let point =
            Point::parse(address).ok_or(EditorError(arx_i18n::msgid!("Invalid cell address")))?;
        if point.address() != address
            || !(embed.from.row..=embed.to.row).contains(&point.row)
            || !(embed.from.column..=embed.to.column).contains(&point.column)
            || text.encode_utf16().count() > 4096
        {
            return Err(EditorError(arx_i18n::msgid!("Cell cannot be edited")));
        }
        let pointer = embed.cells;
        let cells = document
            .companion
            .pointer(&pointer)
            .expect("validated cell map");
        let before = cells.get(address).map_or(Ok(""), |cell| {
            cell.as_str()
                .ok_or(EditorError(arx_i18n::msgid!("Invalid cell value")))
        })?;
        if before == text {
            return Ok(false);
        }
        document.set_companion_entry(
            pointer,
            address,
            (!text.is_empty()).then(|| Value::String(text.into())),
        )
    }
}

struct Embed<'a> {
    path: &'a str,
    sheet: &'a str,
    range: &'a str,
    from: Point,
    to: Point,
    cells: String,
}

impl<'a> Embed<'a> {
    fn open(document: &'a Document, index: usize) -> Result<Self, EditorError> {
        let block = document
            .content()
            .get(index)
            .filter(|block| {
                block["type"] == SHEET_BLOCK
                    && document.supports(CONTRIBUTION, CONTRIBUTION_VERSION)
            })
            .ok_or(EditorError(arx_i18n::msgid!("Spreadsheet unavailable")))?;
        let attrs = &block["attrs"];
        let path = attrs["path"].as_str().ok_or(EditorError(arx_i18n::msgid!(
            "Spreadsheet file not specified"
        )))?;
        // shortcut: the demo has one companion .arxs, resolve arbitrary vault paths when it gains vault access.
        if path != DEMO_WORKBOOK_PATH {
            return Err(EditorError(arx_i18n::msgid!("Spreadsheet file not found")));
        }
        let sheet = attrs["sheet"]
            .as_str()
            .ok_or(EditorError(arx_i18n::msgid!("Sheet not specified")))?;
        let range = attrs["range"]
            .as_str()
            .ok_or(EditorError(arx_i18n::msgid!("Range not specified")))?;
        let (from, to) =
            range_bounds(range).ok_or(EditorError(arx_i18n::msgid!("Invalid range")))?;

        let workbook = &document.companion;
        let pointer = match workbook["version"].as_u64() {
            Some(1) if sheet.is_empty() || sheet == "Sheet1" => String::new(),
            Some(2) => {
                let index = workbook["sheets"]
                    .as_array()
                    .and_then(|sheets| {
                        sheets
                            .iter()
                            .position(|entry| sheet.is_empty() || entry["name"] == sheet)
                    })
                    .ok_or(EditorError(arx_i18n::msgid!("Sheet not found")))?;
                format!("/sheets/{index}/sheet")
            }
            _ => return Err(EditorError(arx_i18n::msgid!("Could not open sheet"))),
        };
        let worksheet = workbook
            .pointer(&pointer)
            .ok_or(EditorError(arx_i18n::msgid!("Sheet not found")))?;
        if worksheet["version"] != 1
            || worksheet["rows"]
                .as_u64()
                .is_none_or(|rows| !(to.row..=10_000).contains(&rows))
            || worksheet["columns"]
                .as_u64()
                .is_none_or(|columns| !(to.column..=256).contains(&columns))
            || !worksheet["cells"].is_object()
        {
            return Err(EditorError(arx_i18n::msgid!(
                "Range exceeds sheet dimensions"
            )));
        }
        Ok(Self {
            path,
            sheet,
            range,
            from,
            to,
            cells: format!("{pointer}/cells"),
        })
    }
}

struct Point {
    row: u64,
    column: u64,
}

/// Interprets an embedded range as 1-based row numbers and column labels.
pub fn sheet_range(range: &str) -> Option<Vec<(usize, Vec<String>)>> {
    let (from, to) = range_bounds(range)?;
    let columns: Vec<_> = (from.column..=to.column).map(column_name).collect();
    Some(
        (from.row..=to.row)
            .map(|row| (row as usize, columns.clone()))
            .collect(),
    )
}

fn range_bounds(range: &str) -> Option<(Point, Point)> {
    let (start, end) = range.split_once(':').unwrap_or((range, range));
    let from = Point::parse(start)?;
    let to = Point::parse(end)?;
    (to.row.checked_sub(from.row)? < 20 && to.column.checked_sub(from.column)? < 8)
        .then_some((from, to))
}

impl Point {
    fn parse(value: &str) -> Option<Self> {
        let value = value.strip_prefix('$').unwrap_or(value);
        let separator = value.bytes().position(|byte| !byte.is_ascii_alphabetic())?;
        let (letters, digits) = value.split_at(separator);
        let digits = digits.strip_prefix('$').unwrap_or(digits);
        if letters.is_empty()
            || letters.len() > 3
            || digits.starts_with('0')
            || digits.len() > 5
            || !digits.bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        let row: u64 = digits.parse().ok()?;
        let column = letters.bytes().fold(0, |column, letter| {
            column * 26 + u64::from(letter.to_ascii_uppercase() - b'A' + 1)
        });
        (row <= 10_000 && column <= 256).then_some(Self { row, column })
    }

    fn address(&self) -> String {
        format!("{}{}", column_name(self.column), self.row)
    }
}

fn column_name(mut column: u64) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        column -= 1;
        letters.push(char::from(b'A' + (column % 26) as u8));
        column /= 26;
    }
    letters.into_iter().rev().collect()
}
