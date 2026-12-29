# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- The editor of a cell is named after its column in the accessibility tree.
- `ExportError`, `write_csv`, `TableView::{write_csv, save_csv}`; `save_csv` writes beside the file and renames over it.

### Changed

- **Breaking:** egui 0.38.1; rows are 1 px taller, as egui's item spacing grew.
- **Breaking:** egui's default fonts no longer come with this crate; an app turns on `egui/default_fonts` or brings its own.
- **Breaking:** "Export CSV" needs `TableViewOptions::export_csv` and reports `TableEvent::ExportCsvRequested`; the app asks for the path (EXPORT-4).

### Fixed

- A failed export returns an error and shows it, instead of panicking (EXPORT-1).
- Export leaves skipped columns out (EXPORT-3).
- `TableView::visible_columns` and the CSV export give pinned columns first, as they are shown.
- A failed export asks for a frame, so its error shows at once also when the app exports outside one.

## [0.6.0] - 2026-12-22

### Added

- `ColumnInfo::description` (VIEW-23): a tooltip over the whole column header; dots under the name mark a described column.

## [0.5.0] - 2026-12-17

### Added

- `TableViewOutput::hovered_row` (VIEW-20): the row under the pointer, for views linked to the table.
- `TableView::set_linked_hover` (VIEW-21): marks a row hovered in another view with the hover fill.
- Default features `file-dialogs` (rfd) and `local-time-zone` (jiff tz database); a viewer turns them off (DESIGN-7).

### Changed

- Cells of number columns (`Number`, `SI`, `SIRange`) are right-aligned, also with a custom `CellUi` (VIEW-22).
- rvariant 0.6.1 by git at its tag; a consumer needs no `[patch.crates-io]` for rvariant or si_dynamic.

## [0.4.0] - 2026-12-15

### Added

- Sorting (SORT-1): `TableViewConfig::sort` takes multi-key `SortKey`s; stable; numbers by value, text case-insensitive and empties last (`RowOrderOptions`); `CellUi::compare` for custom columns; `TableModel::sorted_rows` for delegated sorting (e.g. SQL); `SortPolicy::{OnExternalChange, Live, OnDemand}` with `TableView::{refresh_rows, is_row_order_stale}`.
- Filtering (FILTER-1): `TableViewConfig::filter` = `RowFilter { quick, columns }` with `ColumnFilter::{Contains, OneOf, Range, Empty, Custom}` and the `CellUi::matches` hook; `TableView::row_counts()`.
- Saved view state (VIEW-12): column order, resized widths and hidden columns in `TableViewConfig` (serde, missing fields default); `TableEvent::ConfigChanged` when the view changed it.
- Sort control in column headers (SORT-2): click cycles ascending/descending/off, Shift+click adds a key, key numbers, stale marker under `SortPolicy::OnDemand`; header menu "Sort ascending/descending" and "Clear sort"; `SortIndicatorOptions`; `click_sort` for apps with their own headers.
- Rows by uid (VIEW-13): `TableEvent::{RowClicked, RowDoubleClicked, SortChanged}`, `TableView::{active_row, selected_rows, visible_rows, visible_columns, select_row, clear_selection, scroll_to_row}`.
- EDIT-13: `Date`, `Time` and `DateTime` cells. `FormattedCellUi` takes `CellFormats` (format strings per kind, optional relative days such as "3 d ago" or "in 2 d") and shows and edits with them; the text editor parses the format, ISO 8601 and relative words, and an invalid text is outlined and doesn't change the value. `show_value_with` / `edit_value_with` for custom `CellUi`s.
- Dates and date-times sort by their point in time, also mixed in one column, and filter with `ColumnFilter::Range`.
- Dependency on `jiff` (local "today" and date formats), without its default features.
- Hidden columns UI (VIEW-14): "Hide" in the column header menu and a "Columns" checkbox list in the tool-column header menu to show them again; both emit `TableEvent::ConfigChanged`.
- `TableViewOptions::header_types` (default true) hides the type line under column names; `CellFormats::list_separator` shows `StrList` cells on one line.
- `demos/simple` shows sorting, a quick filter box, a status filter, a date column, an "N of M rows" line, a row details side panel and saves `TableViewConfig` with eframe persistence.
- Row spans (VIEW-16): `TableModel::row_span` reports a cell that covers several rows of its column (`RowSpan { first, rows }`); the view draws it once over those rows, also when it starts above the viewport, and treats it as one unit for hover, click, selection and arrow keys. Read-only, shown in the natural row order. `demos/row_spans` shows a schedule.
- `just test --changed` runs only the workspace crates changed against main and their dependents (nextest's `rdeps()`); plain `just test` runs everything, as `just test-all` does.
- Pinned left columns (VIEW-17): `TableViewConfig::pinned_columns` keeps the tool column and chosen data columns on screen while the rest scrolls sideways; "Pin" in the column header menu toggles it; arrow-key column navigation scrolls the scrollable columns minimally into view and never needs to for a pinned one.
- `TableViewOptions::selectable_text` (VIEW-19, off by default): the cells' text can be selected with a drag and copied; a click on the text still selects the cell.

### Changed

- **Breaking:** date cells use rvariant's jiff types instead of chrono; `CellFormats::today` is a `jiff::civil::Date` (EDIT-13).
- Date cells reject years beyond ±9999 and read `:60` seconds as `:59` (EDIT-13).
- The date editor also reads ISO 8601 date-times without seconds or offset, `+0100` offsets and negative `%s` (EDIT-13).
- Dependency: `si_dynamic`'s git source now points at `github.com/romixlab/napier` (the repo was renamed 2 Nov 2026); same tag `v0.3.0`, same commit.
- On rvariant 0.5 (si_dynamic 0.3 units). No code changes were needed. The built-in enum editor lists `Variant::Enum` variants, which a value loaded from JSON only has after `Variant::restore(ty)` (rvariant 0.4: enum values store only the selection), so restore values before they reach a `VariantTable`.
- **Breaking:** the core contract is new (DESIGN-8): `TableBackend`/`TableFrontend` and the flag system are replaced by `tabular_core::TableModel` (egui-free) and `CellUi` with the row builder, a `TableCommand` queue, `TableViewOptions`/`TableViewOutput`/`TableEvent`; `VariantBackend` is `VariantTable`, the derive macro generates `<Row>Table`. Apps on 0.2 port to these types; the renames below are breaking too.
- `DateFormats` is now `CellFormats` and `DateCellUi` is `FormattedCellUi`: the formats cover more than dates.
- `ColumnInfo::is_sortable` defaults to true.
- The selection follows its rows when the row order changes; the row number column shows the model's row number.

### Fixed

- `%Z` in a parsed date-time reads a numeric offset instead of ignoring it; `%:::z` shows offset minutes (EDIT-13).
- A date format that can't apply, such as `%^b`, shows the value's own text instead of panicking (EDIT-13).
- Date-times within one second sort by their fraction (EDIT-13).
- Ctrl+C (and Cmd+C on macOS) copies the selection in a real window: egui delivers the shortcut as `Event::Copy`, not as a key press, and the view only listened for the key (SEL-5).
- The header stays on top: a row scrolled part way up is cut at the header's edge instead of drawing over it and taking its clicks (VIEW-18).
- Builds for wasm (`wasm32-unknown-unknown`): `rfd` is a native-only dependency; the tool column's Export CSV and the importer's Open button are left out on wasm, which has no blocking file dialog (EXPORT-4).
- VIEW-15: the selection outline is painted after all row fills and on all four sides, so the row below no longer covers its bottom edge.
- DND-1: dropping a column header moves the column instead of swapping it with the target.
- DND-3: a selected cell follows its column when columns are moved.
- DND-5: user column order is saved in `TableViewConfig`.

### Docs

- docs: internal references removed.
