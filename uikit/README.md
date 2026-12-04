# ArxHub Slint UIKit

The public library entry point is `index.slint`. It exports the shared theme and metrics, controls, and component catalog. Applications and independent UI plugins can use it with Slint’s Fluent style.

Register the entry point in the Slint build configuration. In a Cargo build script, use the path from the `arx-uikit` build dependency.

```rust
let config = slint_build::CompilerConfiguration::new()
    .with_library_paths(std::collections::HashMap::from([
        ("uikit".into(), std::path::PathBuf::from(arx_uikit::SLINT_LIBRARY)),
    ]))
    .with_style("fluent".into());
slint_build::compile_with_config("ui/main.slint", config)?;
```

```slint
import { Theme, ThemeChoice, UiButton, UiField } from "@uikit";
```

Apply the current device preference through `Theme.apply` before showing the window. Apply subsequent changes through the same function. The application owns preference storage. Set `touch` on controls that need larger targets, and pass input from the application through `model-text` on `UiField` and `UiEditor`.

Use `Metrics.code-font` for source code, inline code and their text measurements. UIKit embeds Fira Code Regular with its OpenType programming ligatures. [Editor render](../issue-board/evidence/rust-workspace/fira-code-ligatures.png).

Run the standalone component harness from the repository root with `cargo test -p arx-uikit-harness`. The harness uses Slint window events and the software renderer. Desktop keyboard and pointer events and the touch-sized controls are covered.

## Surface depth

The desktop workspace has two resting surfaces. The navigation rails, title, tree, status bar and inspector share `Theme.chrome`. The file tab strip uses the document canvas. The focused group's selected tab uses the theme selection fill across its full width, including the close action. The theme preview uses the same palette. Light and dark use Obsidian's neutral base-00 for the document and base-20 for its surroundings. Slate keeps its cool tint. [Obsidian base colors](https://github.com/obsidianmd/obsidian-developer-docs/blob/main/en/Reference/CSS%20variables/Foundations/Colors.md)

On the phone, the open-file list uses the same file icon, dirty marker and full-row selection as desktop tabs. The file bar is 48 logical pixels tall and the section row below it is 80, including its top divider. The system navigation inset sits below both rows. File icons are 16 with a 16-pixel leading inset and an 8-pixel gap to the title. Section icons are 20 with a 4-pixel gap to a label line of at least 16. A second tap on the active section opens its bottom sheet. Independent touch actions keep a minimum target of 48.

The desktop title bar starts with a square the width of the navigation rail. It centres the ArxHub app mark above the navigation icons. The workspace name follows on the same text guide as the tree header. The header uses a continuous frame surface across the mark and workspace name. Below it, one `Geometry.hairline` in `Theme.border` encloses the navigation tree, editor tabs and document. The title bar, status bar and both rails sit outside the outline. File Details opens from the right rail and expands it inward; the right edge of the content outline follows the inner edge of the expanded rail. Split Right belongs to the file tab strip in each editor group. Adjacent document groups share one hairline. The tree resize divider appears on hover or drag.

The desktop content outline ends two grid units above the bottom edge when idle. Delivery in progress, an offline relay or a failed save opens a compact, right-aligned status line on the frame surface. A save error stays visible through edits until a successful retry. Save All appears in the workspace title bar while local changes are pending. The document title keeps its centre when the action appears.

## Geometry

Use `ControlSize` on a button, toggle or single-line field. Controls in one group share the same size. `Geometry` exports lengths in Slint logical pixels and computes each half from its full size.

| ControlSize | XS | S (sm) | M (md) | L (lg) | XL |
|---|---:|---:|---:|---:|---:|
| Desktop minimum | 32 | 36 | 40 | 44 | 48 |
| Half / button icon | 16 | 18 | 20 | 22 | 24 |

Touch controls use a minimum height of 48 and a button icon of 24. Reserve at least 48 logical pixels in both axes for standalone touch actions. Use the existing row, strip and app-bar roles for navigation. The base spacing unit is 4, the focus ring 2, the separator 1. Use half sizes for icon geometry and centering. Use multiples of 4 and 8 for spacing and line heights. A 2-pixel step is reserved for small optical adjustments. See the working example in Settings → About → UIKit catalog.

The steps preserve ArxHub's existing scale. The spacing approach follows [Fluent layout](https://fluent2.microsoft.design/layout); pairing button and field heights follows the [Carbon button guidelines](https://www.carbondesignsystem.com/building-blocks/core/components/button/guidelines).

## Action rows

The selected row keeps its accent during pointer hover and press. An unselected row uses the neutral hover fill. Touch rows show press feedback while held. The keyboard focus ring covers the full target. In two-line icon rows, leave 8 logical pixels between icon and text on desktop and 16 on touch, with 4 between title and description. [Desktop](../issue-board/evidence/rust-workspace/settings-data/revised-appearance-desktop.png) · [Phone](../issue-board/evidence/rust-workspace/settings-data/revised-settings-phone.png)

For secondary row actions in a desktop tree, bind `UiActionRow.reveal-action` to the owning row’s hover or keyboard focus. The button keeps its space and reveals itself while hovered or keyboard-focused. Touch keeps the same action visible. [Resting vault tree](../issue-board/evidence/rust-workspace/siyuan-reference/tree-quiet.png) · [Hovered vault](../issue-board/evidence/rust-workspace/siyuan-reference/tree-hover.png)

Use `UiRowIcon` for an icon beside a row label. Its square glyph is vertically centred inside the available row height. In ArxCompose the desktop block handle has two columns of three dots. Align its middle pair with the optical centre of the first text line, using capital-letter height as the reference. [ArxCompose](../issue-board/issues/0026-rust-workspace-ux.md#результат)

When a text-only action row follows static text in the same column, align its label with the text above. Let the hit target extend into the gutter to keep space around the label on hover and focus. [About in Settings](../issue-board/evidence/rust-workspace/settings-data/about-aligned-desktop.png)

Use `UiChoiceGroup` for one-of-many settings. Vertical choices use radio marks, horizontal choices use an underline. The group has one keyboard stop and follows the selected item with the focus ring. The caller supplies the labels and persists the selection.

## Resize divider

Use `UiResizeDivider` between horizontally arranged panes. It draws the grip on hover and during a drag. Apply each `resize-by(delta)` to the current pane width and persist the choice on `released`. The host supplies the width limits. [Desktop example](../issue-board/evidence/rust-workspace/settings-data/navigation-hover-only-active.png)
