//! Row hover and the selection outline.

use crate::fixture::Table;

/// Pixel snapshot of a selected cell in the middle of the table while the pointer is on the row
/// below, whose fill used to cover the shared bottom edge: all four edges of the outline show.
/// `UPDATE_SNAPSHOTS=1 cargo test --test ui` regenerates it.
#[test]
fn selection_outline_snapshot() {
    let mut t = Table::grid_with(
        egui_kittest::Harness::builder().with_size(egui::Vec2::new(260.0, 160.0)),
        3,
        5,
    );
    t.click("B3");
    t.hover("C4");
    t.h.snapshot("selection_outline");
}

/// The view reports the row under the pointer, and none once the pointer leaves the body.
#[test]
fn hovered_row_follows_the_pointer() {
    let mut t = Table::grid(3, 5);
    t.hover("B3");
    assert_eq!(t.hovered_row(), Some(2));
    t.hover("C5");
    assert_eq!(t.hovered_row(), Some(4));
    t.hover("A");
    assert_eq!(t.hovered_row(), None, "the header is not a row");
    t.hover("C5");
    t.pointer_away();
    assert_eq!(t.hovered_row(), None);
}

/// A row marked as hovered in another view looks as if the pointer were on it, and only while
/// it is marked.
#[test]
fn linked_hover_looks_like_pointer_hover() {
    let size = egui::Vec2::new(260.0, 160.0);
    let mut pointer = Table::grid_with(egui_kittest::Harness::builder().with_size(size), 3, 5);
    // on the cell's empty part: a label under the pointer is drawn a shade darker
    let at = pointer.center("C3") + egui::Vec2::new(25.0, 0.0);
    // where the harness draws its cursor, left out of every comparison
    let cursor = egui::Rect::from_min_size(at, egui::Vec2::splat(18.0)).expand(2.0);
    pointer.hover_at(at);
    assert_eq!(pointer.hovered_row(), Some(2));
    let hovered = pointer.pixels(cursor);

    let mut t = Table::grid_with(egui_kittest::Harness::builder().with_size(size), 3, 5);
    let plain = t.pixels(cursor);
    assert!(plain != hovered, "the pointer's hover fill shows");
    t.link_hover(Some(2));
    assert_eq!(t.hovered_row(), None, "a linked hover is not the pointer's");
    assert!(t.pixels(cursor) == hovered, "row 3 has the hover fill");
    t.link_hover(None);
    assert!(t.pixels(cursor) == plain, "the mark is gone");
}
