pub mod config;
mod interaction;
mod layout;
mod scroll_bar;
mod spans;
mod state;
mod tool_column;

use crate::cell_ui::{CellSlot, CellUi, RowCells};
use crate::commands::TableCommand;
use crate::export::ExportError;
use crate::row_order::{self, RowOrderOptions, SortPolicy};
use crate::table_view::layout::{ColumnKey, MAX_AUTO_COLUMN_WIDTH};
use crate::table_view::state::{EditBuffer, OrderInputs, SelectedRange};
pub use config::TableViewConfig;
use egui::emath::GuiRounding;
use egui::epaint::{PathShape, PathStroke};
use egui::scroll_area::ScrollSource;
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, Id, Key, Label, Layout, Painter,
    PointerButton, PopupAnchor, Pos2, Rangef, Rect, Response, RichText, ScrollArea, Sense, Shape,
    Stroke, TextWrapMode, Tooltip, Ui, UiBuilder, UiKind, UiStackInfo, Vec2, Visuals,
};
use rvariant::VariantTy;
use std::collections::{BTreeSet, HashMap, HashSet};
use tabular_core::{
    Capabilities, CellCoord, CellLevel, ColumnInfo, ColumnUid, ModelError, Revision, RowPosition,
    RowUid, SortDirection, SortKey, TableModel,
};
use tap::Tap;

/// Body height used when the parent `Ui` has unbounded height, e.g. inside a vertical `ScrollArea`.
const DEFAULT_MAX_HEIGHT: f32 = 800.0;
const MIN_HEADER_HEIGHT: f32 = 20.0;
const RESIZE_HANDLE_HALF_WIDTH: f32 = 3.0;

/// Which side of the table a column is laid out in.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Pane {
    /// Tool column and pinned columns: laid out directly, never affected by horizontal scroll.
    Frozen,
    /// Everything else: inside the horizontal `ScrollArea`.
    Scroll,
}

/// Horizontal placement of a column in the current frame.
#[derive(Copy, Clone)]
struct Slot {
    key: ColumnKey,
    pane: Pane,
    x: f32,
    /// Full width, including padding.
    width: f32,
    auto: bool,
    /// Visible area for this slot's cells: the frozen strip, or the scroll viewport.
    clip: Rect,
    /// Horizontal alignment of the body cells' contents (VIEW-22).
    align: Align,
}

/// Column geometry shared by all cells of the current frame. `slots` holds every column, frozen
/// ones first; `clip` is only the decorative band used for lines that span the whole width
/// (header underline, row fill, selection outline) — per-cell clipping uses `Slot::clip`.
#[derive(Copy, Clone)]
struct Grid<'a> {
    slots: &'a [Slot],
    /// Space between a cell's edge and its contents.
    pad: Vec2,
    clip: Rect,
    id: Id,
}

impl Grid<'_> {
    fn x_range(&self) -> Rangef {
        match (self.slots.first(), self.slots.last()) {
            (Some(first), Some(last)) => Rangef::new(first.x, last.x + last.width),
            _ => Rangef::new(self.clip.left(), self.clip.left()),
        }
    }
}

impl Slot {
    fn rect(&self, y: Rangef) -> Rect {
        Rect::from_x_y_ranges(self.x..=self.x + self.width, y)
    }
}

/// Child `Ui` for one cell, laid out top-down inside `rect` minus `pad`, its contents aligned to
/// `align` horizontally. It is clipped to `clip` intersected with the column, and also to
/// `rect`'s height if `clip_height` is set. With `measure` set the contents may use up to
/// [`MAX_AUTO_COLUMN_WIDTH`], so that an auto-sized column can grow to fit them: past the right
/// edge, or for right-aligned contents past the left edge, so that they still end at the right.
#[allow(clippy::too_many_arguments)]
fn cell_child_ui(
    parent: &mut Ui,
    pad: Vec2,
    clip: Rect,
    rect: Rect,
    align: Align,
    measure: bool,
    clip_height: bool,
    id_salt: Id,
    sense: Sense,
) -> Ui {
    let fit_width = (rect.width() - 2.0 * pad.x).max(0.0);
    let content_width = if measure {
        MAX_AUTO_COLUMN_WIDTH
    } else {
        fit_width
    };
    let left = match align {
        Align::Max => rect.left() + pad.x + fit_width - content_width,
        Align::Min | Align::Center => rect.left() + pad.x,
    };
    let max_rect = Rect::from_min_size(
        Pos2::new(left, rect.top() + pad.y),
        Vec2::new(content_width, (rect.height() - 2.0 * pad.y).max(0.0)),
    );
    let mut ui = parent.new_child(
        UiBuilder::new()
            .id_salt(id_salt)
            .ui_stack_info(UiStackInfo::new(UiKind::TableCell))
            .max_rect(max_rect)
            .layout(Layout::top_down(align))
            .sense(sense),
    );
    let y = if clip_height {
        rect.y_range()
    } else {
        clip.y_range()
    };
    ui.set_clip_rect(clip.intersect(Rect::from_x_y_ranges(rect.x_range(), y)));
    // A selectable label senses clicks and drags on top of the cell, so clicking on text would
    // not select the cell or drag a header (EDIT-10).
    ui.style_mut().interaction.selectable_labels = false;
    if measure || clip_height {
        ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
    }
    ui
}

/// Dots under a column name that has a description: hovering the header shows it.
fn underline_described(ui: &Ui, name: Rect) {
    const SPACING: f32 = 3.0;
    const RADIUS: f32 = 0.75;
    let y = name.bottom() - RADIUS;
    let line = [Pos2::new(name.left(), y), Pos2::new(name.right(), y)];
    let color = ui.visuals().text_color();
    ui.painter()
        .extend(Shape::dotted_line(&line, color, SPACING, RADIUS));
}

/// Makes the whole cell `rect` interactive and returns the cell's response.
fn finish_cell(mut ui: Ui, rect: Rect) -> Response {
    ui.expand_to_include_rect(rect);
    ui.response()
}

/// With [`TableViewOptions::selectable_text`], a cell's text is a label that senses clicks and
/// drags (to select text) on top of the cell: the label under the pointer inside `cell` (the cell's
/// visible rect), whose clicks, double-clicks and hover are then the cell's. Widgets that take
/// focus (buttons, editors) are not text and keep their clicks.
fn text_under_pointer(ui: &Ui, cell: Rect) -> Option<Response> {
    let ctx = ui.ctx();
    let pos = ctx.pointer_interact_pos().filter(|p| cell.contains(*p))?;
    let id = ctx.viewport(|v| v.hits.click.map(|w| w.id))?;
    let r = ctx.read_response(id)?;
    (r.layer_id == ui.layer_id() && r.interact_rect.contains(pos) && !r.sense.is_focusable())
        .then_some(r)
}

/// View settings chosen by the app. User preferences live in [`TableViewConfig`].
pub struct TableViewOptions {
    /// Salts every id of the view, so that several tables can share a `Ui`.
    pub id_salt: Id,
    /// Height limit; by default the table fills the available height.
    pub max_height: Option<f32>,
    /// Show the row number column with the row and table menus.
    pub tool_column: bool,
    /// Disallow changes to the data, on top of what the model allows. Skipping stays allowed.
    pub read_only: bool,
    /// Choices of the combo box above each column. No combo boxes if empty.
    pub column_mapping_choices: Vec<String>,
    /// How rows are filtered and sorted.
    pub row_order: RowOrderOptions,
    /// The sort control in column headers.
    pub sort_indicator: SortIndicatorOptions,
    /// Show each column's type (`ColumnInfo::type_text`) under its name. Default: true.
    pub header_types: bool,
    /// The cells' text can be selected with a drag and copied (Ctrl+C copies what is highlighted:
    /// the selected text, else the selected cells). A click on the text still selects its cell,
    /// a double-click still double-clicks it. Drag-selecting cells (planned) then starts only
    /// outside the text. Default: false.
    pub selectable_text: bool,
    /// Offer "Export CSV" in the tool column's header menu. A click reports
    /// [`TableEvent::ExportCsvRequested`]; an app that turns this on handles it, see
    /// [`export`](crate::export). Default: false.
    pub export_csv: bool,
}

/// The sort control at the right edge of sortable column headers (SORT-2): click sorts by the
/// column (ascending, descending, off), Shift+click adds it as another key.
#[derive(Clone, Debug, PartialEq)]
pub struct SortIndicatorOptions {
    /// Width of the control. 0 hides it; the header menu still sorts. Default: 14.
    pub width: f32,
    /// Size of the arrow. Default: 7.
    pub arrow_size: f32,
    /// Show a dim control on sortable columns that aren't sorted, so users see they can sort.
    /// Default: true.
    pub show_unsorted: bool,
    /// Show each key's position (1, 2, ...) next to its arrow when sorting by several columns.
    /// Default: true.
    pub show_priority: bool,
}

impl Default for SortIndicatorOptions {
    fn default() -> Self {
        SortIndicatorOptions {
            width: 14.0,
            arrow_size: 7.0,
            show_unsorted: true,
            show_priority: true,
        }
    }
}

impl Default for TableViewOptions {
    fn default() -> Self {
        TableViewOptions {
            id_salt: Id::unique("egui_tabular"),
            max_height: None,
            tool_column: true,
            read_only: false,
            column_mapping_choices: vec![],
            row_order: RowOrderOptions::default(),
            sort_indicator: SortIndicatorOptions::default(),
            header_types: true,
            selectable_text: false,
            export_csv: false,
        }
    }
}

/// What happened during [`TableView::show`].
pub struct TableViewOutput {
    pub response: Response,
    pub events: Vec<TableEvent>,
    /// The row under the pointer: the one a click there would name in
    /// [`TableEvent::RowClicked`] (a row span's first row). `None` when the pointer is outside
    /// the body or covered by another layer, e.g. a menu.
    pub hovered_row: Option<RowUid>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TableEvent {
    /// Rows touched by the selection, in view order. Empty when the selection was cleared.
    SelectionChanged {
        rows: Vec<RowUid>,
    },
    /// An edited value was written to the model.
    CellCommitted(CellCoord),
    /// An edit was left without writing the value.
    EditCancelled(CellCoord),
    /// The model refused a change.
    CommandFailed {
        command: Box<TableCommand>,
        error: ModelError,
    },
    ColumnMappingChanged(ColumnUid),
    ColumnsReordered,
    /// Primary click on a row: on a cell (`col`), or on its row number (`col: None`). Also
    /// when the row was already selected, e.g. to reopen a detail panel.
    RowClicked {
        row: RowUid,
        col: Option<ColumnUid>,
    },
    /// Double click on a row's cell or row number.
    RowDoubleClicked {
        row: RowUid,
        col: Option<ColumnUid>,
    },
    /// The user changed [`TableViewConfig::sort`].
    SortChanged,
    /// The view changed something in [`TableViewConfig`] (column order, widths, visibility,
    /// sort, filter): persist it now if you persist on change.
    ConfigChanged,
    RowsCreated(Vec<RowUid>),
    /// The user chose "Export CSV" ([`TableViewOptions::export_csv`]): ask for a place and call
    /// [`TableView::save_csv`] or [`TableView::write_csv`].
    ExportCsvRequested,
    /// Feedback for the user, e.g. for a toast or a status line.
    Message {
        level: CellLevel,
        text: String,
    },
}

/// Shows a [`TableModel`]. Owns all presentation state: column order and widths, row order and
/// scroll position, selection and the value being edited.
pub struct TableView {
    options: TableViewOptions,
    state: state::State,
}

impl Default for TableView {
    fn default() -> Self {
        Self::new(TableViewOptions::default())
    }
}

impl TableView {
    pub fn new(options: TableViewOptions) -> Self {
        TableView {
            options,
            state: state::State::default(),
        }
    }

    pub fn options(&self) -> &TableViewOptions {
        &self.options
    }

    pub fn options_mut(&mut self) -> &mut TableViewOptions {
        &mut self.options
    }

    /// Shown rows in display order: after filter and sort, as of the last [`show`](Self::show).
    pub fn visible_rows(&self) -> &[RowUid] {
        self.state.rows.rows()
    }

    /// Shown columns in display order, the pinned ones first, as of the last [`show`](Self::show).
    pub fn visible_columns(&self) -> &[ColumnUid] {
        &self.state.columns_shown
    }

    /// `(shown, total)` row counts, e.g. for "1 234 of 10 000 rows".
    pub fn row_counts(&self) -> (usize, usize) {
        (self.state.rows.len(), self.state.row_total)
    }

    /// Rows touched by the selection, in display order.
    pub fn selected_rows(&self) -> Vec<RowUid> {
        self.state
            .selected_range
            .map(|r| self.state.rows.rows()[r.row_start()..=r.row_end()].to_vec())
            .unwrap_or_default()
    }

    /// The selected row when the selection is within one row (a cell or the row), e.g. for a
    /// detail panel. `None` without a selection or when it spans several rows.
    pub fn active_row(&self) -> Option<RowUid> {
        let r = self.state.selected_range?;
        (r.row_start() == r.row_end())
            .then(|| self.state.rows.rows().get(r.row_start()).copied())
            .flatten()
    }

    /// Select `row` and scroll it into view on the next [`show`](Self::show). Ignored if the
    /// row isn't shown then (filtered out or gone). Not reported as
    /// [`TableEvent::SelectionChanged`]: that event is for the user's changes.
    pub fn select_row(&mut self, row: RowUid) {
        self.state.requests.push(state::Request::SelectRow(row));
    }

    /// Clear the selection on the next [`show`](Self::show), without a
    /// [`TableEvent::SelectionChanged`].
    pub fn clear_selection(&mut self) {
        self.state.requests.push(state::Request::ClearSelection);
    }

    /// Scroll `row` into view on the next [`show`](Self::show), if it is shown.
    pub fn scroll_to_row(&mut self, row: RowUid) {
        self.state.requests.push(state::Request::ScrollToRow(row));
    }

    /// Mark `row` as hovered in another view, e.g. a plot linked to the table: it gets the hover
    /// fill until changed. `None` removes the mark. Not reported as
    /// [`TableViewOutput::hovered_row`]: that is the pointer's row.
    pub fn set_linked_hover(&mut self, row: Option<RowUid>) {
        self.state.linked_row = row;
    }

    /// Re-apply sort and filter on the next [`show`](Self::show): for
    /// [`SortPolicy::OnDemand`](crate::SortPolicy::OnDemand), or after something a
    /// [`CellUi::compare`] or [`CellUi::matches`] hook depends on changed.
    pub fn refresh_rows(&mut self) {
        self.state.refresh_rows = true;
    }

    /// Under [`SortPolicy::OnDemand`](crate::SortPolicy::OnDemand): values changed since the
    /// rows were last sorted and filtered, so the order may be out of date.
    pub fn is_row_order_stale(&self) -> bool {
        self.state.order_stale
    }

    /// Show `model`, with cells drawn and edited by `cell_ui` (e.g. [`VariantCellUi`](crate::VariantCellUi)).
    ///
    /// Changes the user makes are applied to `model` during this call, but never while the table
    /// is being drawn.
    pub fn show<M: TableModel, C: CellUi<M>>(
        &mut self,
        ui: &mut Ui,
        model: &mut M,
        cell_ui: &mut C,
        config: &mut TableViewConfig,
    ) -> TableViewOutput {
        let id = ui.make_persistent_id(self.options.id_salt);
        let caps = self.capabilities(model);
        self.state.hovered_row = None;
        self.state.ctx = Some(ui.ctx().clone());
        self.sync_model(model, cell_ui, config);
        self.handle_requests();
        let prev_selection = self.selection_identity();
        let response = self.show_table(ui, id, caps, model, cell_ui, config);
        self.apply_commands(model, cell_ui, config);
        self.state.end_stale_edit();
        self.show_export_error(ui, id);

        if self.selection_identity() != prev_selection {
            let rows = self
                .state
                .selected_range
                .map(|r| {
                    (r.row_start()..=r.row_end())
                        .filter_map(|idx| self.state.rows.rows().get(idx).copied())
                        .collect()
                })
                .unwrap_or_default();
            self.state
                .events
                .push(TableEvent::SelectionChanged { rows });
        }
        TableViewOutput {
            response,
            events: std::mem::take(&mut self.state.events),
            hovered_row: self.state.hovered_row,
        }
    }

    /// Keeps the error of an export to show it, and hands the result back.
    pub(crate) fn report_export(
        &mut self,
        result: Result<(), ExportError>,
    ) -> Result<(), ExportError> {
        self.state.export_error = result.as_ref().err().map(ExportError::to_string);
        // an app may export outside a frame, after its file dialog: the error is not to wait for the next input
        if self.state.export_error.is_some()
            && let Some(ctx) = &self.state.ctx
        {
            ctx.request_repaint();
        }
        result
    }

    /// The last export's error, until it is closed.
    fn show_export_error(&mut self, ui: &Ui, id: Id) {
        let Some(text) = &self.state.export_error else {
            return;
        };
        let modal = egui::Modal::new(id.with("export_error")).show(ui.ctx(), |ui| {
            ui.colored_label(ui.visuals().error_fg_color, "Export failed");
            ui.label(text);
            ui.button("Close").clicked()
        });
        if modal.inner || modal.should_close() {
            self.state.export_error = None;
        }
    }

    /// The selection by position and by the rows at its ends, so that a re-sort that keeps the
    /// same rows selected is not reported as a change.
    fn selection_identity(&self) -> Option<(SelectedRange, Option<RowUid>, Option<RowUid>)> {
        let rows = self.state.rows.rows();
        self.state.selected_range.map(|r| {
            (
                r,
                rows.get(r.row_start()).copied(),
                rows.get(r.row_end()).copied(),
            )
        })
    }

    fn handle_requests(&mut self) {
        for request in std::mem::take(&mut self.state.requests) {
            match request {
                state::Request::SelectRow(row) => {
                    if let Some(idx) = self.state.rows.index_of(row) {
                        if let Some(coord) = self.state.selected_range.and_then(|r| r.editing()) {
                            self.state.commit_edit(coord);
                        }
                        self.state.selected_range = Some(SelectedRange::single_row(
                            idx,
                            self.state.columns_ordered.len(),
                        ));
                        self.state.rows.reveal_row(row);
                    }
                }
                state::Request::ClearSelection => {
                    if let Some(coord) = self.state.selected_range.and_then(|r| r.editing()) {
                        self.state.commit_edit(coord);
                    }
                    self.state.selected_range = None;
                }
                state::Request::ScrollToRow(row) => self.state.rows.reveal_row(row),
            }
        }
    }

    /// Numbers are right-aligned, so that their digits line up; everything else is left-aligned.
    fn cell_align(&self, key: ColumnKey) -> Align {
        let ty = match key {
            ColumnKey::Data(col) => self.state.columns.get(&col).and_then(|c| c.ty.as_ref()),
            ColumnKey::Tool => None,
        };
        match ty {
            Some(VariantTy::Number(_) | VariantTy::SI { .. } | VariantTy::SIRange { .. }) => {
                Align::Max
            }
            _ => Align::Min,
        }
    }

    fn capabilities(&self, model: &impl TableModel) -> Capabilities {
        let caps = model.capabilities();
        if self.options.read_only {
            caps.read_only()
        } else {
            caps
        }
    }

    fn show_table<M: TableModel, C: CellUi<M>>(
        &mut self,
        ui: &mut Ui,
        id: Id,
        caps: Capabilities,
        model: &mut M,
        cell_ui: &mut C,
        config: &mut TableViewConfig,
    ) -> Response {
        let pointer_over_table = ui.rect_contains_pointer(ui.max_rect());
        if pointer_over_table && caps.edit_cells && !self.state.is_editing() {
            let is_no_columns = self.state.columns_ordered.is_empty();
            self.handle_paste(is_no_columns, caps, ui);
            self.apply_commands(model, cell_ui, config);
        }

        if self.state.columns_ordered.is_empty() {
            self.state.columns_shown.clear();
            if caps.create_columns && ui.button("Create column").clicked() {
                self.state.commands.push(TableCommand::CreateColumn);
            }
            return ui.label("No columns, but can paste tabular data from clipboard");
        }

        // A row span is selected whole, also after a Shift+click in the last frame.
        self.state.grow_selection_to_spans(model);
        if pointer_over_table && !self.state.is_editing() {
            self.handle_key_input(model, cell_ui, caps, ui);
        } else if pointer_over_table && self.state.is_editing() {
            self.handle_key_input_when_editing(ui);
        }
        self.handle_paste_continue(id, ui);
        // Apply what the input queued, so that the table shows the result in this frame.
        self.apply_commands(model, cell_ui, config);

        let columns = core::mem::take(&mut self.state.columns_ordered);
        let (pinned_cols, scroll_cols) = self.split_pinned_columns(&columns, config);
        self.state.columns_shown.clear();
        self.state
            .columns_shown
            .extend(pinned_cols.iter().chain(&scroll_cols));
        let frozen_keys: Vec<ColumnKey> = self
            .options
            .tool_column
            .then_some(ColumnKey::Tool)
            .into_iter()
            .chain(pinned_cols.iter().map(|uid| ColumnKey::Data(*uid)))
            .collect();
        let scroll_keys: Vec<ColumnKey> = scroll_cols
            .iter()
            .map(|uid| ColumnKey::Data(*uid))
            .collect();

        let pad = ui.spacing().item_spacing * 0.5;
        self.state.rows.set_metrics(
            config.minimum_row_height + 2.0 * pad.y,
            !config.use_heterogeneous_row_heights,
        );

        // Fill the available height unless capped by max_height.
        let available = ui.available_rect_before_wrap();
        let mut height = self
            .options
            .max_height
            .map_or(available.height(), |m| m.min(available.height()));
        if !height.is_finite() {
            height = DEFAULT_MAX_HEIGHT;
        }
        let header_height = self.state.header_height;
        let body_height = (height - header_height)
            .max(3.0 * (config.minimum_row_height + 2.0 * pad.y))
            .round_ui();

        // Saved widths are the user's; columns without one size to fit.
        for col in &columns {
            let key = ColumnKey::Data(*col);
            match config.column_widths.get(col) {
                Some(&w) => {
                    let current = self.state.column_widths.get(key);
                    if current.auto || (current.width - w).abs() > 0.5 {
                        self.state.column_widths.set_manual(key, w);
                    }
                }
                None if self.state.column_widths.is_manual(key) => {
                    self.state.column_widths.reset(key)
                }
                None => {}
            }
        }

        // Auto-sizing changes ease in, user resizing is immediate.
        let ctx = ui.ctx().clone();
        let frozen_widths: Vec<(ColumnKey, f32, bool, Align)> = frozen_keys
            .iter()
            .map(|key| {
                let w = self.state.column_widths.get(*key);
                let time = self.state.column_widths.animation_time(*key);
                let shown = ctx
                    .animate_value_with_time(id.with(("column_width", *key)), w.width, time)
                    .round_ui();
                (*key, shown, w.auto, self.cell_align(*key))
            })
            .collect();
        let scroll_widths: Vec<(ColumnKey, f32, bool, Align)> = scroll_keys
            .iter()
            .map(|key| {
                let w = self.state.column_widths.get(*key);
                let time = self.state.column_widths.animation_time(*key);
                let shown = ctx
                    .animate_value_with_time(id.with(("column_width", *key)), w.width, time)
                    .round_ui();
                (*key, shown, w.auto, self.cell_align(*key))
            })
            .collect();
        let frozen_width: f32 = frozen_widths.iter().map(|(_, w, _, _)| w).sum();
        let scroll_width: f32 = scroll_widths.iter().map(|(_, w, _, _)| w).sum();
        let columns_width = frozen_width + scroll_width;

        self.handle_mouse_wheel(ui, body_height);
        self.state.rows.normalize(body_height);
        let bar_width = if self.state.rows.overflows() {
            scroll_bar::width(ui)
        } else {
            0.0
        };
        // Right after the last column, or at the right edge if the columns are wider.
        let bar_left = (available.left() + columns_width)
            .min(available.right() - bar_width)
            .round_ui();
        let bar_rect = Rect::from_x_y_ranges(
            bar_left..=bar_left + bar_width,
            available.top() + header_height..=available.top() + header_height + body_height,
        );
        if bar_width > 0.0 {
            scroll_bar::show(ui, id.with("v_scroll"), bar_rect, &mut self.state.rows);
            self.state.rows.normalize(body_height);
        }

        let outer_clip = ui.clip_rect();
        let content_rect = Rect::from_min_size(
            available.min,
            Vec2::new(
                if bar_width > 0.0 {
                    bar_left - available.left()
                } else {
                    available.width()
                }
                .max(0.0),
                header_height + body_height,
            ),
        );
        // Tool column and pinned columns are laid out directly (never scrolled); the rest lives
        // in the horizontal `ScrollArea`, starting right after them.
        let frozen_w = frozen_width.min(content_rect.width()).max(0.0);
        let frozen_rect =
            Rect::from_min_size(content_rect.min, Vec2::new(frozen_w, content_rect.height()));
        let scroll_area_rect = Rect::from_min_max(
            Pos2::new(content_rect.min.x + frozen_w, content_rect.min.y),
            content_rect.max,
        );
        let frozen_clip = Rect::from_x_y_ranges(
            Rangef::new(frozen_rect.left(), frozen_rect.left() + frozen_w),
            outer_clip.y_range(),
        );

        let mut move_columns = None;
        let response = ui
            .scope_builder(UiBuilder::new().max_rect(content_rect), |ui| {
                let mut frozen_ui = ui.new_child(
                    UiBuilder::new()
                        .id_salt(id.with("frozen"))
                        .max_rect(frozen_rect)
                        .layout(Layout::top_down(Align::Min)),
                );
                let top = frozen_rect.top().round_ui();
                let mut fx = frozen_rect.left().round_ui();
                let frozen_slots: Vec<Slot> = frozen_widths
                    .iter()
                    .map(|&(key, width, auto, align)| {
                        let slot = Slot {
                            key,
                            pane: Pane::Frozen,
                            x: fx,
                            width,
                            auto,
                            clip: frozen_clip,
                            align,
                        };
                        fx += width;
                        slot
                    })
                    .collect();

                ui.scope_builder(UiBuilder::new().max_rect(scroll_area_rect), |ui| {
                    ScrollArea::horizontal()
                        .id_salt(id.with("h_scroll"))
                        .scroll_source(ScrollSource::MOUSE_WHEEL)
                        .show(ui, |ui| {
                            let left = ui.cursor().left().round_ui();
                            let mut x = left;
                            // Horizontal clipping comes from the scroll area, vertical from the
                            // parent.
                            let scroll_clip = Rect::from_x_y_ranges(
                                ui.clip_rect().x_range(),
                                outer_clip.y_range(),
                            );
                            let scroll_slots: Vec<Slot> = scroll_widths
                                .iter()
                                .map(|&(key, width, auto, align)| {
                                    let slot = Slot {
                                        key,
                                        pane: Pane::Scroll,
                                        x,
                                        width,
                                        auto,
                                        clip: scroll_clip,
                                        align,
                                    };
                                    x += width;
                                    slot
                                })
                                .collect();

                            // Horizontal reveal (arrow-key navigation): only scrollable columns
                            // ever need it, pinned ones are always visible.
                            if let Some(col) = self.state.reveal_col.take()
                                && let Some(slot) =
                                    scroll_slots.iter().find(|s| s.key == ColumnKey::Data(col))
                            {
                                ui.scroll_to_rect(
                                    Rect::from_x_y_ranges(
                                        Rangef::new(slot.x, slot.x + slot.width),
                                        Rangef::new(top, top + 1.0),
                                    ),
                                    None,
                                );
                            }

                            let all_slots: Vec<Slot> = frozen_slots
                                .iter()
                                .copied()
                                .chain(scroll_slots.iter().copied())
                                .collect();
                            let band_clip = Rect::from_x_y_ranges(
                                Rangef::new(frozen_clip.left(), scroll_clip.right()),
                                outer_clip.y_range(),
                            );
                            let grid = Grid {
                                slots: &all_slots,
                                pad,
                                clip: band_clip,
                                id,
                            };
                            let body_top = self.show_header(
                                model,
                                cell_ui,
                                config,
                                caps,
                                &mut frozen_ui,
                                ui,
                                &grid,
                                top,
                                &mut move_columns,
                            );
                            let bottom = self.show_body(
                                model,
                                cell_ui,
                                config,
                                caps,
                                &mut frozen_ui,
                                ui,
                                &grid,
                                Rangef::new(body_top, body_top + body_height),
                                &columns,
                            );
                            ui.allocate_rect(
                                Rect::from_x_y_ranges(left..=x, top..=bottom),
                                Sense::hover(),
                            );
                            self.column_resize_handles(
                                &mut frozen_ui,
                                ui,
                                config,
                                &grid,
                                Rangef::new(top, body_top),
                                Rangef::new(top, bottom),
                            );
                        });
                });
            })
            .response;
        if self.state.column_widths.end_frame() {
            ctx.request_repaint();
        }
        self.state.table_rect = Some(if bar_width > 0.0 {
            content_rect.union(bar_rect)
        } else {
            content_rect
        });

        self.state.columns_ordered = columns.tap_mut(|columns| {
            if let Some((c1, c2)) = move_columns {
                Self::move_column(columns, c2, c1, &mut self.state.selected_range);
                self.state.events.push(TableEvent::ColumnsReordered);
                self.state.events.push(TableEvent::ConfigChanged);
            }
        });
        if move_columns.is_some() {
            let shown = self.state.columns_ordered.clone();
            self.store_column_order(config, &shown);
        }

        if self.state.rows.len() == 0 && caps.create_rows {
            let create_row = ui.button("Add row");
            if create_row.clicked() {
                self.state.commands.push(TableCommand::CreateRows {
                    at: RowPosition::Append,
                    count: 1,
                });
            }
            create_row.on_hover_text(
                "When table is not empty, right click tool column cell to create more rows",
            );
        }
        response
    }

    /// Apply the queued commands, then sync with the changed model.
    fn apply_commands<M: TableModel, C: CellUi<M>>(
        &mut self,
        model: &mut M,
        cell_ui: &C,
        config: &TableViewConfig,
    ) {
        let mut applied_any = false;
        for command in std::mem::take(&mut self.state.commands) {
            match command.apply(model) {
                Ok(applied) => {
                    applied_any = true;
                    if let TableCommand::Set { coord, .. } = &command {
                        self.state.events.push(TableEvent::CellCommitted(*coord));
                    }
                    if let Some(row) = applied.created_rows.last()
                        && matches!(command, TableCommand::CreateRows { .. })
                    {
                        self.state.rows.reveal_row(*row);
                    }
                    if !applied.created_rows.is_empty() {
                        self.state
                            .events
                            .push(TableEvent::RowsCreated(applied.created_rows));
                    }
                }
                Err(error) => self.state.events.push(TableEvent::CommandFailed {
                    command: Box::new(command),
                    error,
                }),
            }
        }
        if applied_any {
            self.state.own_cells = Some(model.revision().cells);
        }
        self.sync_model(model, cell_ui, config);
    }

    /// Scroll rows with the mouse wheel. The delta is consumed only if the table actually
    /// scrolled, so a parent scroll area takes over at the ends.
    fn handle_mouse_wheel(&mut self, ui: &mut Ui, body_height: f32) {
        let Some(rect) = self.state.table_rect else {
            return;
        };
        if !ui.rect_contains_pointer(rect) {
            return;
        }
        let dy = ui.input(|i| i.smooth_scroll_delta.y);
        if dy == 0.0 {
            return;
        }
        let rows = &mut self.state.rows;
        let before = rows.anchor();
        rows.scroll_by(-dy);
        rows.normalize(body_height);
        if rows.anchor() != before {
            ui.input_mut(|i| i.smooth_scroll_delta.y = 0.0);
        }
    }

    /// Pick up column and row changes from the model's revision counters and the user's column
    /// and row order from `config`. Columns the user moved keep their place; new columns are
    /// appended. Rows are also resynced when the row count differs, in case the model forgot to
    /// bump `revision.rows`.
    fn sync_model<M: TableModel, C: CellUi<M>>(
        &mut self,
        model: &M,
        cell_ui: &C,
        config: &TableViewConfig,
    ) {
        let rev = model.revision();
        let last = self.state.revision;
        if last.is_none_or(|l| l.columns != rev.columns || l.skips != rev.skips) {
            self.state.natural_columns = model.columns().collect();
            self.state.columns = self
                .state
                .natural_columns
                .iter()
                .filter_map(|col| model.column(*col).map(|info| (*col, info.clone())))
                .collect();
        }
        self.state.columns_ordered = self
            .all_columns_ordered(config)
            .into_iter()
            .filter(|col| !config.hidden_columns.contains(col))
            .collect();
        self.sync_rows(model, cell_ui, config, rev, last);
        self.state.revision = Some(rev);
    }

    /// Split the visible, ordered columns into pinned (shown frozen, in
    /// `config.pinned_columns`'s order) and the rest (scrollable, in their visual order).
    fn split_pinned_columns(
        &self,
        columns: &[ColumnUid],
        config: &TableViewConfig,
    ) -> (Vec<ColumnUid>, Vec<ColumnUid>) {
        let visible: HashSet<ColumnUid> = columns.iter().copied().collect();
        let pinned_set: HashSet<ColumnUid> = config
            .pinned_columns
            .iter()
            .copied()
            .filter(|col| visible.contains(col))
            .collect();
        let pinned = config
            .pinned_columns
            .iter()
            .copied()
            .filter(|col| pinned_set.contains(col))
            .collect();
        let scroll = columns
            .iter()
            .copied()
            .filter(|col| !pinned_set.contains(col))
            .collect();
        (pinned, scroll)
    }

    /// Every model column in the user's order, hidden ones included.
    fn all_columns_ordered(&self, config: &TableViewConfig) -> Vec<ColumnUid> {
        let present: HashSet<ColumnUid> = self.state.natural_columns.iter().copied().collect();
        let mut ordered: Vec<ColumnUid> = config
            .column_order
            .iter()
            .copied()
            .filter(|col| present.contains(col))
            .collect();
        let known: HashSet<ColumnUid> = ordered.iter().copied().collect();
        ordered.extend(
            self.state
                .natural_columns
                .iter()
                .filter(|col| !known.contains(col)),
        );
        ordered
    }

    /// Write the shown columns' new order `shown` into `config.column_order`. Hidden columns
    /// keep their slots, columns the model doesn't have stay listed at the end.
    fn store_column_order(&self, config: &mut TableViewConfig, shown: &[ColumnUid]) {
        let all = self.all_columns_ordered(config);
        let mut shown_iter = shown.iter().copied();
        let mut order: Vec<ColumnUid> = all
            .iter()
            .map(|col| {
                if config.hidden_columns.contains(col) {
                    *col
                } else {
                    shown_iter.next().unwrap_or(*col)
                }
            })
            .collect();
        let present: HashSet<ColumnUid> = all.iter().copied().collect();
        order.extend(
            config
                .column_order
                .iter()
                .filter(|col| !present.contains(col)),
        );
        config.column_order = order;
    }

    /// Recompute the display order (filter + sort) when the row set, the sort, the filter or,
    /// as `SortPolicy` says, the cell values changed.
    fn sync_rows<M: TableModel, C: CellUi<M>>(
        &mut self,
        model: &M,
        cell_ui: &C,
        config: &TableViewConfig,
        rev: Revision,
        last: Option<Revision>,
    ) {
        let s = &mut self.state;
        let inputs = OrderInputs {
            sort: config.sort.clone(),
            filter: config.filter.clone(),
            quick_columns: if config.filter.quick.trim().is_empty() {
                vec![]
            } else {
                s.columns_ordered.clone()
            },
        };
        let rows_changed =
            last.is_none_or(|l| l.rows != rev.rows) || s.row_total != model.row_count();
        let inputs_changed = s.order_inputs.as_ref() != Some(&inputs);
        let mut rebuild = rows_changed || inputs_changed || std::mem::take(&mut s.refresh_rows);
        let order_active = !inputs.sort.is_empty() || inputs.filter.is_active();
        if !rebuild && order_active && last.is_some_and(|l| l.cells != rev.cells) {
            match self.options.row_order.policy {
                SortPolicy::Live => rebuild = true,
                SortPolicy::OnExternalChange => rebuild = s.own_cells != Some(rev.cells),
                SortPolicy::OnDemand => s.order_stale = true,
            }
        }
        if !rebuild {
            return;
        }

        let order = row_order::compute(
            model,
            cell_ui,
            &inputs.quick_columns,
            &inputs.sort,
            &inputs.filter,
            &self.options.row_order,
        );
        // The selection follows its rows to their new places.
        let selected = s.selected_range.map(|r| {
            let rows = s.rows.rows();
            (
                rows.get(r.row_start()).copied(),
                rows.get(r.row_end()).copied(),
            )
        });
        let active = selected.and_then(|(a, b)| (a == b).then_some(a).flatten());
        if inputs_changed && !rows_changed {
            // A new sort or filter starts from the same scroll position, not from the row that
            // happened to be at the top.
            s.rows.keep_position();
        }
        s.rows.sync(order.rows);
        if let Some((start, end)) = selected {
            let start = start.and_then(|row| s.rows.index_of(row));
            let end = end.and_then(|row| s.rows.index_of(row));
            match (start, end) {
                (Some(a), Some(b)) => s.selected_range.as_mut().unwrap().set_rows(a, b),
                (Some(a), None) | (None, Some(a)) => {
                    s.selected_range.as_mut().unwrap().set_rows(a, a)
                }
                (None, None) => s.selected_range = None,
            }
        }
        if inputs_changed
            && let Some(row) = active
            && s.rows.index_of(row).is_some()
        {
            s.rows.reveal_row(row);
        }
        s.row_natural = order.natural;
        s.row_total = order.total;
        s.order_inputs = Some(inputs);
        s.order_stale = false;
    }

    /// Lays out the header row at `top`. Returns the y coordinate where the body starts.
    #[allow(clippy::too_many_arguments)]
    fn show_header<M: TableModel, C: CellUi<M>>(
        &mut self,
        model: &mut M,
        cell_ui: &mut C,
        config: &mut TableViewConfig,
        caps: Capabilities,
        frozen_ui: &mut Ui,
        ui: &mut Ui,
        grid: &Grid,
        top: f32,
        move_columns: &mut Option<(ColumnUid, ColumnUid)>,
    ) -> f32 {
        let Grid {
            slots,
            pad,
            clip,
            id,
        } = *grid;
        let ctx = ui.ctx().clone();
        let ui_layer_id = ui.layer_id();
        let visual = ui.visuals().clone();
        // Not `ui.painter().with_clip_rect`: that only narrows the ambient clip (the scroll
        // viewport), so it could never paint over the frozen pane. Spans the whole header band.
        let painter = Painter::new(ctx.clone(), ui_layer_id, clip);
        let estimate = Rangef::new(top, top + self.state.header_height);

        let mut cells = Vec::with_capacity(slots.len());
        for slot in slots {
            let target: &mut Ui = match slot.pane {
                Pane::Frozen => &mut *frozen_ui,
                Pane::Scroll => &mut *ui,
            };
            let mut cell = cell_child_ui(
                target,
                pad,
                slot.clip,
                slot.rect(estimate),
                Align::Min,
                slot.auto,
                false,
                id.with(("header", slot.key)),
                Sense::click_and_drag(),
            );
            match slot.key {
                ColumnKey::Tool => Self::draw_table_icon(&mut cell),
                ColumnKey::Data(column_uid) => {
                    if let Some(column) = self.state.columns.get(&column_uid) {
                        let ui = &mut cell;
                        cell_ui.header_ui(model, column_uid, ui);
                        let changed = Self::column_mapping_ui(
                            &self.options.column_mapping_choices,
                            column_uid,
                            &mut config.column_mapped_to,
                            ui,
                            id,
                        );
                        if changed {
                            self.state
                                .events
                                .push(TableEvent::ColumnMappingChanged(column_uid));
                        }
                        let col_name = if column.name.is_empty() {
                            "No name"
                        } else {
                            column.name.as_str()
                        };
                        let col_name = Label::new(RichText::new(col_name).strong().monospace())
                            .selectable(false)
                            .wrap_mode(TextWrapMode::Extend);
                        let name = ui.add(col_name).on_hover_cursor(CursorIcon::Grab);
                        if column.description.is_some() {
                            // the whole header shows the description, below
                            underline_described(ui, name.rect);
                        } else {
                            name.on_hover_ui(|ui| Self::column_name_hover_ui(column, ui));
                        }
                        if let Some(ty) = column.type_text().filter(|_| self.options.header_types) {
                            ui.add(Label::new(ty.as_ref()).wrap_mode(TextWrapMode::Extend));
                        }
                    }
                }
            }
            cells.push(cell);
        }

        let content_height = cells
            .iter()
            .map(|c| c.min_rect().height())
            .fold(0.0, f32::max);
        let height = (content_height + 2.0 * pad.y)
            .max(MIN_HEADER_HEIGHT)
            .round_ui();
        if (height - self.state.header_height).abs() > 0.5 {
            self.state.header_height = height;
            ctx.request_repaint();
        }
        let y_range = Rangef::new(top, top + height);

        for (slot, cell) in slots.iter().zip(cells) {
            let target: &mut Ui = match slot.pane {
                Pane::Frozen => &mut *frozen_ui,
                Pane::Scroll => &mut *ui,
            };
            let indicator_width = match slot.key {
                ColumnKey::Data(col) if self.has_sort_indicator(col) => {
                    self.options.sort_indicator.width
                }
                _ => 0.0,
            };
            self.state.column_widths.observe(
                slot.key,
                cell.min_rect().width() + 2.0 * pad.x + indicator_width,
            );
            let resp = finish_cell(cell, slot.rect(y_range));
            let column_uid = match slot.key {
                ColumnKey::Tool => {
                    let all_columns = self.all_columns_ordered(config);
                    let export_csv = self.options.export_csv;
                    resp.context_menu(|ui| {
                        if export_csv {
                            tool_column::export_csv_ui(ui, &mut self.state.events);
                        }
                        tool_column::tool_column_header_menu_ui(
                            ui,
                            caps,
                            &all_columns,
                            &self.state.columns,
                            &mut config.hidden_columns,
                            &mut self.state.events,
                            &mut self.state.commands,
                        );
                    });
                    resp.on_hover_text("Tool column, right click for actions");
                    continue;
                }
                ColumnKey::Data(column_uid) => column_uid,
            };
            let Some(column) = self.state.columns.get(&column_uid) else {
                continue;
            };

            let resp = if column.description.is_some() {
                resp.on_hover_ui(|ui| Self::column_name_hover_ui(column, ui))
            } else {
                resp
            };

            // Set drag payload for column reordering.
            resp.dnd_set_drag_payload(column_uid);

            if resp.dragged() {
                Tooltip::always_open(
                    ctx.clone(),
                    ui_layer_id,
                    Id::unique("_egui_tabular_column_move"),
                    PopupAnchor::Pointer,
                )
                .gap(12.0)
                .show(|ui| {
                    ui.label(column.name.as_str());
                });
            }

            if resp.dnd_hover_payload::<ColumnUid>().is_some() {
                let mut rect = resp.rect;
                rect.set_height(rect.height() * 0.66);
                painter.rect_filled(
                    rect,
                    CornerRadius::ZERO,
                    visual.selection.bg_fill.gamma_multiply(0.5),
                );
            }

            if let Some(payload) = resp.dnd_release_payload::<ColumnUid>() {
                *move_columns = Some((column_uid, *payload));
            }

            let mut sort_changed = Self::column_context_menu(
                column,
                column_uid,
                resp,
                caps,
                &mut config.hidden_columns,
                &mut config.pinned_columns,
                &mut self.state.events,
                &mut self.state.commands,
                &mut config.sort,
            );
            if indicator_width > 0.0 {
                let rect = Rect::from_x_y_ranges(
                    slot.x + slot.width - RESIZE_HANDLE_HALF_WIDTH - indicator_width
                        ..=slot.x + slot.width - RESIZE_HANDLE_HALF_WIDTH,
                    y_range,
                );
                let name = column.name.clone();
                sort_changed |=
                    self.sort_indicator(target, &painter, id, rect, column_uid, &name, config);
            }
            if sort_changed {
                self.state.events.push(TableEvent::SortChanged);
                self.state.events.push(TableEvent::ConfigChanged);
            }
        }

        painter.hline(
            grid.x_range(),
            top + height,
            visual.widgets.noninteractive.bg_stroke,
        );
        top + height
    }

    /// Lays out rows downwards from the scroll anchor until the body is full. Returns the bottom
    /// of the body: the bottom of the last row if the table fits, otherwise `body.max`.
    #[allow(clippy::too_many_arguments)]
    fn show_body<M: TableModel, C: CellUi<M>>(
        &mut self,
        model: &mut M,
        cell_ui: &mut C,
        config: &TableViewConfig,
        caps: Capabilities,
        frozen_ui: &mut Ui,
        ui: &mut Ui,
        grid: &Grid,
        body: Rangef,
        columns: &[ColumnUid],
    ) -> f32 {
        let (top, height) = (body.min, body.span());
        let clip = grid
            .clip
            .intersect(Rect::from_x_y_ranges(grid.clip.x_range(), body));
        // Each cell clips to its slot: narrowed to the body too, or a row scrolled part way up would
        // draw over the header and take its clicks (VIEW-18).
        let body_slots: Vec<Slot> = grid
            .slots
            .iter()
            .map(|slot| Slot {
                clip: slot
                    .clip
                    .intersect(Rect::from_x_y_ranges(slot.clip.x_range(), body)),
                ..*slot
            })
            .collect();
        let grid = &Grid {
            clip,
            slots: &body_slots,
            ..*grid
        };
        let Grid { slots, pad, id, .. } = *grid;
        let ctx = ui.ctx().clone();
        let style = ui.style().clone();
        let visual = &style.visuals;
        // Not `ui.painter().with_clip_rect`: that only narrows the ambient clip (the scroll
        // viewport), so it could never paint over the frozen pane. Spans the whole body band.
        let painter = Painter::new(ctx.clone(), ui.layer_id(), clip);
        let uniform = !config.use_heterogeneous_row_heights;
        let min_row_height = config.minimum_row_height + 2.0 * pad.y;
        // `slots` is in rendering order (frozen columns first), not `columns`' order, so a
        // column's selection index comes from this map, not from its position in `slots`.
        let col_index: HashMap<ColumnUid, usize> = columns
            .iter()
            .enumerate()
            .map(|(idx, col)| (*col, idx))
            .collect();
        let x_range = grid.x_range();
        let hover_pos = ctx
            .pointer_hover_pos()
            .filter(|_| ui.rect_contains_pointer(clip));
        let selectable_text = self.options.selectable_text;
        let s = &mut self.state;
        let linked_row = s.linked_row;
        let mut commit_edit = None;
        let mut repaint = false;

        let (start, offset) = s.rows.anchor();
        let mut y = (top - offset).round_ui();
        let mut row_idx = start;
        let mut outline = Vec::new();
        let natural_order = s.row_natural.is_none();
        let mut spans = Vec::new();
        while row_idx < s.rows.len() && y < top + height {
            let row_uid = s.rows.rows()[row_idx];
            let estimate = Rangef::new(y, y + s.rows.height(row_idx));
            let is_editing_cell_on_this_row = s
                .selected_range
                .map(|r| r.is_editing() && r.contains_row(row_idx))
                .unwrap_or(false);
            let row_skipped = model.is_row_skipped(row_uid);
            let row_bg = painter.add(Shape::Noop);

            // Create every cell first: the tool cell, the editor, then the row builder fills the rest.
            let mut tool_cell = None;
            let mut data_cells = Vec::with_capacity(columns.len());
            let mut data_slots = Vec::with_capacity(columns.len());
            for slot in slots.iter() {
                let cell_bg = painter.add(Shape::Noop);
                let col_idx = match slot.key {
                    ColumnKey::Tool => usize::MAX,
                    ColumnKey::Data(col_uid) => {
                        col_index.get(&col_uid).copied().unwrap_or(usize::MAX)
                    }
                };
                let target: &mut Ui = match slot.pane {
                    Pane::Frozen => &mut *frozen_ui,
                    Pane::Scroll => &mut *ui,
                };
                // A cell covered by a row span is drawn with the span, after all rows.
                if let ColumnKey::Data(col_uid) = slot.key
                    && let Some((first_idx, last_idx)) =
                        spans::span_at(model, &s.rows, natural_order, row_idx, col_uid)
                {
                    if row_idx == first_idx || row_idx == start {
                        let first_row = s.rows.rows()[first_idx];
                        spans.push(spans::SpanCell {
                            slot: *slot,
                            col_idx,
                            col_uid,
                            first_idx,
                            last_idx,
                            first_row,
                            owner_idx: row_idx,
                            owner_y: y,
                            skipped: model.is_row_skipped(first_row)
                                || s.columns.get(&col_uid).is_some_and(|c| c.is_skipped),
                        });
                    }
                    let hidden = cell_child_ui(
                        target,
                        pad,
                        slot.clip,
                        slot.rect(estimate),
                        Align::Min,
                        false,
                        true,
                        id.with(("cell", row_uid, slot.key)),
                        Sense::hover(),
                    );
                    data_cells.push(CellSlot {
                        ui: hidden,
                        shown: false,
                        level: None,
                        tooltips: vec![],
                    });
                    data_slots.push((slot, col_idx, cell_bg, false, false, true));
                    continue;
                }
                let is_editing_current_cell = matches!(slot.key, ColumnKey::Data(_))
                    && s.selected_range
                        .map(|r| {
                            r.is_editing() && r == SelectedRange::single_cell(row_idx, col_idx)
                        })
                        .unwrap_or(false);
                let mut cell = cell_child_ui(
                    target,
                    pad,
                    slot.clip,
                    slot.rect(estimate),
                    slot.align,
                    // An editor sizes itself to the available width, don't let it grow the column.
                    slot.auto && !is_editing_current_cell,
                    uniform,
                    id.with(("cell", row_uid, slot.key)),
                    Sense::click(),
                );
                if is_editing_cell_on_this_row {
                    cell.style_mut().visuals.override_text_color =
                        Some(visual.selection.stroke.color);
                }
                if selectable_text && !is_editing_current_cell {
                    cell.style_mut().interaction.selectable_labels = true;
                }
                let col_uid = match slot.key {
                    ColumnKey::Tool => {
                        let number = s
                            .row_natural
                            .as_ref()
                            .and_then(|natural| natural.get(&row_uid).copied())
                            .unwrap_or(row_idx);
                        cell.add(Label::new(format!("{number}")).selectable(false));
                        tool_cell = Some((slot, cell, cell_bg));
                        continue;
                    }
                    ColumnKey::Data(col_uid) => col_uid,
                };
                let coord = CellCoord { row_uid, col_uid };
                let skipped = row_skipped || s.columns.get(&col_uid).is_some_and(|c| c.is_skipped);
                if skipped && !is_editing_cell_on_this_row {
                    cell.style_mut().visuals.override_text_color = Some(visual.weak_text_color());
                }
                let mut shown = true;
                if is_editing_current_cell {
                    if s.edit.as_ref().map(|e| e.coord) != Some(coord) {
                        s.edit = cell_ui.begin_edit(model, coord).map(|value| EditBuffer {
                            coord,
                            value,
                            first_frame: true,
                        });
                    }
                    match &mut s.edit {
                        Some(edit) => {
                            shown = false;
                            // Whatever the `CellUi` adds: a screen reader names it by its column.
                            let name = match s.columns.get(&col_uid) {
                                Some(column) if !column.name.is_empty() => column.name.as_str(),
                                _ => "No name",
                            };
                            let r = cell.name_inputs(name, |cell| {
                                cell_ui.show_editor(model, coord, &mut edit.value, cell)
                            });
                            if edit.first_frame {
                                r.response.request_focus();
                                edit.first_frame = false;
                            }
                            if r.commit || cell.input(|i| i.key_pressed(Key::Enter)) {
                                commit_edit = Some(coord);
                            }
                            if cell.input(|i| i.key_pressed(Key::Escape))
                                && let Some(r) = &mut s.selected_range
                            {
                                r.set_editing(None);
                            }
                        }
                        // Not editable: show the value instead.
                        None => {
                            if let Some(r) = &mut s.selected_range {
                                r.set_editing(None);
                            }
                        }
                    }
                }
                data_cells.push(CellSlot {
                    ui: cell,
                    shown,
                    level: None,
                    tooltips: vec![],
                });
                data_slots.push((
                    slot,
                    col_idx,
                    cell_bg,
                    is_editing_current_cell,
                    skipped,
                    false,
                ));
            }
            cell_ui.show_row(
                model,
                row_uid,
                &mut RowCells::new(row_uid, columns, &mut data_cells),
            );

            let row_height = if uniform {
                estimate.span()
            } else {
                let content = tool_cell
                    .iter()
                    .map(|(_, c, _)| c)
                    .chain(data_cells.iter().map(|c| &c.ui))
                    .map(|c| c.min_rect().height())
                    .fold(0.0, f32::max);
                (content + 2.0 * pad.y).max(min_row_height).round_ui()
            };
            repaint |= s.rows.set_measured(row_idx, row_height);
            let y_range = Rangef::new(y, y + row_height);
            let row_rect = Rect::from_x_y_ranges(x_range, y_range);

            let hovered = hover_pos.is_some_and(|p| row_rect.contains(p));
            if hovered {
                s.hovered_row = Some(row_uid);
            }
            let row_fill = if is_editing_cell_on_this_row {
                Some(visual.selection.bg_fill)
            } else if hovered || linked_row == Some(row_uid) {
                Some(visual.widgets.hovered.bg_fill)
            } else if row_idx % 2 == 1 {
                Some(visual.faint_bg_color)
            } else {
                None
            };
            if let Some(fill) = row_fill {
                painter.set(
                    row_bg,
                    Shape::rect_filled(row_rect, CornerRadius::ZERO, fill),
                );
            }

            if let Some((slot, cell, _)) = tool_cell {
                s.column_widths
                    .observe(slot.key, cell.min_rect().width() + 2.0 * pad.x);
                let resp = finish_cell(cell, slot.rect(y_range));
                resp.context_menu(|ui| {
                    tool_column::tool_column_row_menu_ui(ui, model, caps, row_uid, &mut s.commands);
                });
                if resp.double_clicked() {
                    s.events.push(TableEvent::RowDoubleClicked {
                        row: row_uid,
                        col: None,
                    });
                }
                if resp.clicked() {
                    s.events.push(TableEvent::RowClicked {
                        row: row_uid,
                        col: None,
                    });
                    // Leaving the cell commits the edit (EDIT-1).
                    if let Some(coord) = s.selected_range.and_then(|r| r.editing()) {
                        commit_edit = Some(coord);
                    }
                    if let Some(r) = &mut s.selected_range
                        && ctx.input(|i| i.modifiers.shift)
                    {
                        r.stretch_multi_row(row_idx, columns.len());
                    } else {
                        s.selected_range = Some(SelectedRange::single_row(row_idx, columns.len()));
                    }
                }
            }

            for (cell, (slot, col_idx, cell_bg, is_editing_current_cell, skipped, covered)) in
                data_cells.into_iter().zip(data_slots)
            {
                if covered {
                    continue;
                }
                if !is_editing_current_cell {
                    s.column_widths
                        .observe(slot.key, cell.ui.min_rect().width() + 2.0 * pad.x);
                }
                let cell_rect = slot.rect(y_range);
                let content_rect = cell.ui.max_rect();
                let text = selectable_text
                    .then(|| text_under_pointer(&cell.ui, cell.ui.clip_rect().intersect(cell_rect)))
                    .flatten();
                let resp = finish_cell(cell.ui, cell_rect);
                // the cell's own response, or its text's where that took the pointer
                let resp = text.unwrap_or(resp);
                let ColumnKey::Data(col_uid) = slot.key else {
                    continue;
                };
                let coord = CellCoord { row_uid, col_uid };
                let current_cell = SelectedRange::single_cell(row_idx, col_idx);
                let (
                    is_first_row_in_selection,
                    is_last_row_in_selection,
                    is_current_cell_in_selection,
                ) = s
                    .selected_range
                    .map(|r| {
                        (
                            r.row_start() == row_idx,
                            r.row_end() == row_idx,
                            r.contains(row_idx, col_idx),
                        )
                    })
                    .unwrap_or((false, false, false));

                let meta = model.metadata(coord);
                let level = cell.level.or_else(|| meta.as_ref().and_then(|m| m.level));
                let in_selection = is_current_cell_in_selection && !is_editing_cell_on_this_row;
                let color = if let Some(level) = level {
                    Some(level_color(level, visual).gamma_multiply(if in_selection {
                        0.4
                    } else {
                        0.2
                    }))
                } else if in_selection {
                    // Light orange background inside selection
                    Some(visual.warn_fg_color.gamma_multiply(0.2))
                } else {
                    None
                };
                if let Some(color) = color {
                    painter.set(
                        cell_bg,
                        Shape::rect_filled(cell_rect, CornerRadius::ZERO, color),
                    );
                }

                if let Some(corner) = meta.as_ref().and_then(|m| m.corner) {
                    let r = cell_rect.right_top();
                    painter.add(PathShape {
                        points: vec![Pos2::new(r.x - 10.0, r.y), r, Pos2::new(r.x, r.y + 10.0)],
                        closed: true,
                        fill: level_color(corner, visual),
                        stroke: PathStroke::NONE,
                    });
                }

                if skipped && !is_editing_current_cell {
                    // Cross out the cell.
                    let stroke = Stroke::new(1.0, visual.weak_text_color());
                    let r = content_rect;
                    painter.line_segment([r.min, r.max], stroke);
                    painter.line_segment([r.left_bottom(), r.right_top()], stroke);
                }

                // Outline of the selection: inset by half the stroke so it stays inside the cell,
                // and painted after the whole body, so no row fill covers a shared edge.
                if is_current_cell_in_selection && let Some(range) = s.selected_range {
                    let st = Stroke {
                        width: 1.,
                        color: visual.warn_fg_color.gamma_multiply(0.5),
                    };
                    let r = cell_rect.shrink(st.width / 2.0);
                    if is_first_row_in_selection {
                        outline.push(Shape::line_segment([r.left_top(), r.right_top()], st));
                    }
                    if is_last_row_in_selection {
                        outline.push(Shape::line_segment([r.left_bottom(), r.right_bottom()], st));
                    }
                    if col_idx == range.col_start() {
                        outline.push(Shape::line_segment([r.left_top(), r.left_bottom()], st));
                    }
                    if col_idx == range.col_end() {
                        outline.push(Shape::line_segment([r.right_top(), r.right_bottom()], st));
                    }
                }

                if resp.double_clicked() {
                    s.events.push(TableEvent::RowDoubleClicked {
                        row: row_uid,
                        col: Some(col_uid),
                    });
                }
                if resp.clicked_by(PointerButton::Primary) {
                    s.events.push(TableEvent::RowClicked {
                        row: row_uid,
                        col: Some(col_uid),
                    });
                    if let Some(r) = &mut s.selected_range {
                        if ctx.input(|i| i.modifiers.shift) {
                            r.stretch_to(row_idx, col_idx);
                        } else if *r == current_cell {
                            if caps.edit_cells {
                                r.set_editing(Some(coord));
                            }
                        } else {
                            if let Some(coord) = r.editing() {
                                commit_edit = Some(coord);
                            }
                            s.selected_range = Some(current_cell);
                        }
                    } else {
                        s.selected_range = Some(current_cell);
                    }
                }
                let tooltips: Vec<&str> = meta
                    .iter()
                    .flat_map(|m| m.tooltips.iter().map(|t| t.as_str()))
                    .chain(cell.tooltips.iter().map(String::as_str))
                    .collect();
                if !tooltips.is_empty() {
                    resp.on_hover_ui(|ui| {
                        ui.vertical(|ui| {
                            for msg in tooltips {
                                ui.label(msg);
                            }
                        });
                    });
                }
            }

            y += row_height;
            row_idx += 1;
        }

        let shift = ctx.input(|i| i.modifiers.shift);
        spans::show_span_cells(
            s,
            model,
            cell_ui,
            frozen_ui,
            ui,
            spans::SpanFrame {
                grid,
                painter: &painter,
                hover_pos,
                shift,
                reach: 2.0 * height,
                spans,
            },
            &mut outline,
            &mut commit_edit,
        );
        painter.add(Shape::Vec(outline));
        s.rows.finish_layout(row_idx, y - top, height);
        if repaint {
            ctx.request_repaint();
        }

        if let Some(coord) = commit_edit {
            s.commit_edit(coord);
        }

        if s.rows.overflows() {
            top + height
        } else {
            y.min(top + height)
        }
    }

    /// Drag a column's right edge to resize it, double-click it to return to auto width.
    fn column_resize_handles(
        &mut self,
        frozen_ui: &mut Ui,
        ui: &mut Ui,
        config: &mut TableViewConfig,
        grid: &Grid,
        header: Rangef,
        full: Rangef,
    ) {
        let Grid {
            slots, clip, id, ..
        } = *grid;
        // Not `ui.painter().with_clip_rect`: that only narrows the ambient clip (the scroll
        // viewport), so a frozen column's resize line would never show.
        let painter = Painter::new(ui.ctx().clone(), ui.layer_id(), clip);
        let widgets = ui.visuals().widgets.clone();
        for slot in slots {
            let x = slot.x + slot.width;
            let rect = Rect::from_x_y_ranges(
                x - RESIZE_HANDLE_HALF_WIDTH..=x + RESIZE_HANDLE_HALF_WIDTH,
                full,
            );
            let target: &mut Ui = match slot.pane {
                Pane::Frozen => &mut *frozen_ui,
                Pane::Scroll => &mut *ui,
            };
            let resp =
                target.interact(rect, id.with(("resize", slot.key)), Sense::click_and_drag());
            if resp.dragged() && resp.drag_delta().x != 0.0 {
                self.state
                    .column_widths
                    .resize(slot.key, resp.drag_delta().x);
                if let ColumnKey::Data(col) = slot.key {
                    config
                        .column_widths
                        .insert(col, self.state.column_widths.get(slot.key).width);
                    self.state.events.push(TableEvent::ConfigChanged);
                }
            }
            if resp.double_clicked() {
                self.state.column_widths.reset(slot.key);
                if let ColumnKey::Data(col) = slot.key
                    && config.column_widths.remove(&col).is_some()
                {
                    self.state.events.push(TableEvent::ConfigChanged);
                }
            }
            let (stroke, y) = if resp.dragged() {
                (widgets.active.bg_stroke, full)
            } else if resp.hovered() {
                (widgets.hovered.bg_stroke, full)
            } else {
                (widgets.noninteractive.bg_stroke, header)
            };
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeColumn);
            }
            painter.vline(x, y, stroke);
        }
    }

    fn draw_table_icon(ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(18.0, 14.0), Sense::hover());
        let stroke = Stroke::new(1.0_f32, ui.visuals().text_color());
        let p = ui.painter();
        p.rect_stroke(
            rect,
            CornerRadius::same(3),
            stroke,
            egui::StrokeKind::Middle,
        );
        p.line_segment([rect.center_top(), rect.center_bottom()], stroke);
        p.line_segment([rect.left_center(), rect.right_center()], stroke);
    }

    fn has_sort_indicator(&self, col: ColumnUid) -> bool {
        self.options.sort_indicator.width > 0.0
            && self.state.columns.get(&col).is_some_and(|c| c.is_sortable)
    }

    /// Draw the sort control of column `col` in `rect` and handle clicks on it. Returns true if
    /// `config.sort` changed.
    #[allow(clippy::too_many_arguments)]
    fn sort_indicator(
        &mut self,
        ui: &mut Ui,
        painter: &egui::Painter,
        id: Id,
        rect: Rect,
        col: ColumnUid,
        name: &str,
        config: &mut TableViewConfig,
    ) -> bool {
        let options = &self.options.sort_indicator;
        let position = config.sort.iter().position(|k| k.col == col);
        let stale = position.is_some() && self.state.order_stale;
        let resp = ui
            .interact(rect, id.with(("sort", col)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Sort by {name}"))
        });
        let visuals = ui.visuals();
        let color = if stale {
            visuals.warn_fg_color
        } else if position.is_some() || resp.hovered() {
            visuals.strong_text_color()
        } else {
            visuals.weak_text_color()
        };
        let size = options.arrow_size;
        let center = rect.center();
        let arrow = |up: bool, center: Pos2, size: f32| {
            let dy = if up { -size * 0.5 } else { size * 0.5 };
            PathShape::convex_polygon(
                vec![
                    Pos2::new(center.x, center.y + dy),
                    Pos2::new(center.x + size * 0.5, center.y - dy),
                    Pos2::new(center.x - size * 0.5, center.y - dy),
                ],
                color,
                Stroke::NONE,
            )
        };
        match position.map(|i| (i, config.sort[i].direction)) {
            Some((i, direction)) => {
                let numbered = options.show_priority && config.sort.len() > 1;
                // With a key number the arrow moves left to make room for it.
                let at = if numbered {
                    Pos2::new(rect.left() + size * 0.5, center.y)
                } else {
                    center
                };
                painter.add(arrow(direction == SortDirection::Ascending, at, size));
                if numbered {
                    painter.text(
                        Pos2::new(rect.right(), center.y + size * 0.5),
                        Align2::RIGHT_BOTTOM,
                        format!("{}", i + 1),
                        egui::TextStyle::Small.resolve(ui.style()),
                        color,
                    );
                }
            }
            None if options.show_unsorted || resp.hovered() => {
                // Two small arrows, up and down: "sortable, not sorted".
                let small = size * 0.6;
                let gap = small * 0.4;
                painter.add(arrow(true, center - Vec2::new(0.0, gap), small));
                painter.add(arrow(false, center + Vec2::new(0.0, gap), small));
            }
            None => {}
        }
        let hover = if stale {
            "Values changed since the rows were sorted. Click to sort again."
        } else {
            "Click to sort by this column. Shift+click to add it as another sort key."
        };
        let resp = resp.on_hover_text(hover);
        if !resp.clicked() {
            return false;
        }
        if stale {
            self.state.refresh_rows = true;
            return false;
        }
        let add = ui.input(|i| i.modifiers.shift);
        row_order::click_sort(&mut config.sort, col, add)
    }

    /// The header's context menu. Returns true if it changed `sort`.
    #[allow(clippy::too_many_arguments)]
    fn column_context_menu(
        col: &ColumnInfo,
        col_uid: ColumnUid,
        resp: Response,
        caps: Capabilities,
        hidden_columns: &mut BTreeSet<ColumnUid>,
        pinned_columns: &mut Vec<ColumnUid>,
        events: &mut Vec<TableEvent>,
        commands: &mut Vec<TableCommand>,
        sort: &mut Vec<SortKey>,
    ) -> bool {
        let mut sort_changed = false;
        resp.context_menu(|ui| {
            for (text, key) in [
                ("Sort ascending", SortKey::ascending(col_uid)),
                ("Sort descending", SortKey::descending(col_uid)),
            ] {
                let button = ui
                    .add_enabled(col.is_sortable, egui::Button::new(text))
                    .on_disabled_hover_text("This column can't be sorted");
                if button.clicked() {
                    sort_changed |= *sort != [key];
                    *sort = vec![key];
                    ui.close_kind(UiKind::Menu);
                }
            }
            if !sort.is_empty() && ui.button("Clear sort").clicked() {
                sort.clear();
                sort_changed = true;
                ui.close_kind(UiKind::Menu);
            }
            if caps.create_columns && ui.button("Add column").clicked() {
                commands.push(TableCommand::CreateColumn);
                ui.close_kind(UiKind::Menu);
            }
            if ui.button("Hide").clicked() {
                hidden_columns.insert(col_uid);
                events.push(TableEvent::ConfigChanged);
                ui.close_kind(UiKind::Menu);
            }
            let mut pinned = pinned_columns.contains(&col_uid);
            if ui.checkbox(&mut pinned, "Pin").changed() {
                if pinned {
                    pinned_columns.push(col_uid);
                } else {
                    pinned_columns.retain(|c| *c != col_uid);
                }
                events.push(TableEvent::ConfigChanged);
                ui.close_kind(UiKind::Menu);
            }
            if caps.skip_columns {
                let mut skipped = col.is_skipped;
                if ui.checkbox(&mut skipped, "Skip").changed() {
                    commands.push(TableCommand::SkipColumn {
                        col: col_uid,
                        skipped,
                    });
                    ui.close_kind(UiKind::Menu);
                }
            }
        });
        sort_changed
    }

    fn column_name_hover_ui(col: &ColumnInfo, ui: &mut Ui) {
        if let Some(description) = &col.description {
            ui.label(description);
            if col.is_used && !col.is_required {
                return;
            }
            ui.separator();
        }
        if col.is_required {
            ui.label("Required column, synonyms:");
            for synonym_name in &col.synonyms {
                ui.horizontal(|ui| {
                    ui.label(synonym_name);
                    ui.label("or");
                    ui.label(synonym_name.to_lowercase());
                });
            }
        } else {
            if col.is_used {
                ui.label("Additional column, used");
            } else {
                ui.label("Additional column, not used");
            }
        }
    }

    /// Move `moved` to the place of `target` (move semantics: the columns in between shift).
    fn move_column(
        columns: &mut Vec<ColumnUid>,
        moved: ColumnUid,
        target: ColumnUid,
        selected_range: &mut Option<SelectedRange>,
    ) {
        let from = columns.iter().position(|uid| *uid == moved);
        let to = columns.iter().position(|uid| *uid == target);
        let (Some(from), Some(to)) = (from, to) else {
            return;
        };
        let selected_uid = selected_range
            .as_ref()
            .filter(|r| r.is_single_cell())
            .and_then(|r| columns.get(r.col_start()).copied());
        let deselect = selected_range
            .as_ref()
            .is_some_and(|r| !r.is_single_cell() && !(r.contains_col(from) && r.contains_col(to)));
        let col = columns.remove(from);
        columns.insert(to, col);
        if deselect {
            *selected_range = None;
        } else if let (Some(r), Some(uid)) = (selected_range, selected_uid)
            && let Some(idx) = columns.iter().position(|c| *c == uid)
        {
            // A single selected cell stays on its column.
            r.set_col(idx);
        }
    }

    fn column_mapping_ui(
        choices: &[String],
        col_uid: ColumnUid,
        column_mapped_to: &mut HashMap<ColumnUid, String>,
        ui: &mut Ui,
        id: Id,
    ) -> bool {
        if choices.is_empty() {
            return false;
        }
        let is_used_elsewhere = if let Some(selected) = column_mapped_to.get(&col_uid) {
            if selected.is_empty() {
                false
            } else {
                column_mapped_to
                    .iter()
                    .any(|(col, value)| *col != col_uid && value == selected)
            }
        } else {
            false
        };
        let selected = column_mapped_to.entry(col_uid).or_default();
        let selected_text = if selected.is_empty() {
            RichText::new("Skip")
        } else {
            if is_used_elsewhere {
                RichText::new(selected.as_str()).color(ui.visuals().warn_fg_color)
            } else {
                RichText::new(selected.as_str())
            }
        };
        let mut changed = false;
        let resp = egui::ComboBox::from_id_salt(id.with(col_uid.0))
            .selected_text(selected_text)
            .show_ui(ui, |ui| {
                changed |= ui
                    .selectable_value(selected, String::new(), "Skip")
                    .changed();
                for m in choices {
                    changed |= ui
                        .selectable_value(selected, m.clone(), m.as_str())
                        .changed();
                }
            })
            .response;
        if is_used_elsewhere {
            resp.on_hover_text("Cannot map more than one column to the same entity");
        }
        changed
    }
}

/// Color of a cell highlight in the current theme.
fn level_color(level: CellLevel, visuals: &Visuals) -> Color32 {
    match level {
        CellLevel::Info => visuals.hyperlink_color,
        CellLevel::Warning => visuals.warn_fg_color,
        CellLevel::Error => visuals.error_fg_color,
        CellLevel::Changed => visuals.selection.bg_fill,
        CellLevel::Custom(rgb) => Color32::from_rgb(rgb.r, rgb.g, rgb.b),
    }
}
