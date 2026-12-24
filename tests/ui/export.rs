//! CSV export (EXPORT-1, EXPORT-3, EXPORT-4): the button asks the app, the view writes to what
//! the app gives it, and a failure is returned and shown.

use std::io::{self, Write};

use egui_kittest::kittest::Queryable;
use egui_tabular::{ColumnUid, ExportError, TableEvent, TableModel};

use crate::fixture::Table;

struct Full;

impl Write for Full {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("disk full"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn written(t: &mut Table) -> String {
    let app = t.h.state_mut();
    let mut out = Vec::new();
    app.view
        .write_csv(&app.table, &app.cell_ui, &mut out)
        .expect("written to memory");
    String::from_utf8(out).expect("CSV of text is UTF-8")
}

#[test]
fn export_button_is_offered_only_when_the_app_asks_for_it() {
    let mut t = Table::grid(2, 1);
    t.right_click_tool_header();
    assert!(t.has("Columns ⏵"), "the menu is open");
    assert!(!t.has("Export CSV"));
}

#[test]
fn export_button_reports_a_request() {
    let mut t = Table::grid(2, 1);
    t.options(|o| o.export_csv = true);
    t.right_click_tool_header();
    t.click("Export CSV");
    assert!(t.saw(|e| *e == TableEvent::ExportCsvRequested));
}

#[test]
fn a_skipped_column_is_left_out() {
    let mut t = Table::grid(3, 2);
    t.h.state_mut()
        .table
        .skip_column(ColumnUid(1), true)
        .expect("the column");
    t.h.run();
    assert_eq!(written(&mut t), "A,C\nA1,C1\nA2,C2\n");
}

#[test]
fn a_skipped_row_is_left_out() {
    let mut t = Table::grid(2, 2);
    let row = t.rows[0];
    let app = t.h.state_mut();
    app.table.skip_rows(&[row], true).expect("the row");
    t.h.run();
    assert_eq!(written(&mut t), "A,B\nA2,B2\n");
}

#[test]
fn a_failing_writer_gives_the_error_and_the_view_shows_it() {
    let mut t = Table::grid(2, 1);
    let app = t.h.state_mut();
    let e = app
        .view
        .write_csv(&app.table, &app.cell_ui, Full)
        .expect_err("the writer fails");
    assert!(e.to_string().contains("disk full"), "{e}");
    t.h.run();
    assert!(t.has("Export failed"));
    t.h.get_by_label("Close").click();
    t.h.run();
    assert!(!t.has("Export failed"));
}

#[test]
fn a_file_that_cannot_be_created_is_an_error() {
    let mut t = Table::grid(1, 1);
    let dir = std::env::temp_dir().join(format!("egui-tabular-missing-{}", std::process::id()));
    let app = t.h.state_mut();
    let e = app
        .view
        .save_csv(&app.table, &app.cell_ui, dir.join("table.csv"))
        .expect_err("the folder is missing");
    assert!(matches!(e, ExportError::Create { .. }), "{e:?}");
}

#[test]
fn a_saved_file_replaces_the_old_one_and_leaves_no_part() {
    let mut t = Table::grid(1, 1);
    let dir = std::env::temp_dir().join(format!("egui-tabular-save-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("table.csv");
    std::fs::write(&path, "old").expect("the old file");
    let app = t.h.state_mut();
    app.view
        .save_csv(&app.table, &app.cell_ui, &path)
        .expect("saved");
    assert_eq!(std::fs::read_to_string(&path).expect("the file"), "A\nA1\n");
    assert_eq!(std::fs::read_dir(&dir).expect("the folder").count(), 1);
    std::fs::remove_dir_all(&dir).expect("removed");
}

#[test]
fn a_pinned_column_is_written_first_as_it_is_shown() {
    let mut t = Table::grid(3, 1);
    t.right_click("C");
    t.click("Pin");
    assert_eq!(written(&mut t), "C,A,B\nC1,A1,B1\n");
}

#[test]
fn a_failed_export_asks_for_a_frame_to_show_it() {
    let mut t = Table::grid(1, 1);
    t.h.run();
    assert!(!t.h.ctx.has_requested_repaint());
    let app = t.h.state_mut();
    app.view
        .write_csv(&app.table, &app.cell_ui, Full)
        .expect_err("the writer fails");
    assert!(t.h.ctx.has_requested_repaint());
}
