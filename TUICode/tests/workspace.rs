use ratatui::layout::Rect;
use rcode::text::Document;
use rcode::workspace::{Axis, Workspace};
use std::path::Path;

fn ws() -> Workspace {
    Workspace::new(4, true)
}

fn named(path: &str) -> Document {
    Document::open(Path::new(path)).unwrap()
}

#[test]
fn the_first_file_replaces_the_empty_document() {
    let mut w = ws();
    w.open(named("/nonexistent/a"));
    assert_eq!(w.pane().views.len(), 1);
    w.open(named("/nonexistent/b"));
    assert_eq!((w.pane().views.len(), w.pane().active), (2, 1));
    let a = w.find(Path::new("/nonexistent/a")).unwrap();
    w.show(a);
    assert_eq!((w.pane().views.len(), w.pane().active), (2, 0));
}

#[test]
fn splits_share_the_document_but_not_the_cursor() {
    let mut w = ws();
    w.doc_mut().insert_text("hello");
    let first = w.active_pane();
    w.split(Axis::Row);
    assert_ne!(w.active_pane(), first);
    w.doc_mut().set_cursor(0, false);
    w.doc_mut().insert_text(">");
    w.focus_pane(first);
    assert_eq!((w.doc().text().as_str(), w.doc().cursor()), (">hello", 6));
}

#[test]
fn only_closing_the_last_view_loses_changes() {
    let mut w = ws();
    w.doc_mut().insert_text("x");
    w.split(Axis::Column);
    assert!(!w.closing_loses_changes() && !w.pane_loses_changes());
    w.close_tab();
    assert_eq!(w.pane_ids().len(), 1, "an emptied pane disappears");
    assert!(w.closing_loses_changes() && w.pane_loses_changes());
    assert_eq!(w.unsaved(), 1);
    w.close_tab();
    assert_eq!((w.unsaved(), w.doc().text().as_str()), (0, ""));
    assert_eq!(w.pane().views.len(), 1);
}

#[test]
fn panes_are_cycled_in_screen_order_and_closed() {
    let mut w = ws();
    w.split(Axis::Row);
    w.split(Axis::Column);
    let ids = w.pane_ids();
    assert_eq!(ids.len(), 3);
    w.focus_pane(ids[0]);
    w.cycle_pane(-1);
    assert_eq!(w.active_pane(), ids[2]);
    w.cycle_pane(1);
    assert_eq!(w.active_pane(), ids[0]);
    w.close_pane();
    assert_eq!(w.pane_ids(), ids[1..]);
}

#[test]
fn areas_cover_the_screen_without_overlapping() {
    let mut w = ws();
    w.split(Axis::Row);
    w.split(Axis::Row);
    let (panes, separators) = w.areas(Rect::new(0, 0, 32, 10));
    let widths: Vec<u16> = panes.iter().map(|p| p.1.width).collect();
    assert_eq!(widths, [10, 10, 10]);
    assert_eq!(separators.iter().map(|s| s.rect.x).collect::<Vec<_>>(), [10, 21]);
    w.split(Axis::Column);
    let (panes, _) = w.areas(Rect::new(0, 0, 32, 11));
    let heights: Vec<u16> = panes.iter().map(|p| p.1.height).collect();
    assert_eq!(heights, [11, 11, 6, 5]);
}

#[test]
fn removing_a_document_closes_all_its_views() {
    let mut w = ws();
    w.open(named("/nonexistent/a"));
    w.split(Axis::Row);
    w.open(named("/nonexistent/b"));
    let a = w.find(Path::new("/nonexistent/a")).unwrap();
    assert_eq!(w.documents_under(Path::new("/nonexistent")).len(), 2);
    w.remove_document(a);
    assert!(w.find(Path::new("/nonexistent/a")).is_none());
    assert_eq!(w.pane_ids().len(), 1);
}

fn sizes(w: &Workspace, area: Rect) -> Vec<(u16, u16)> {
    w.areas(area).0.iter().map(|p| (p.1.width, p.1.height)).collect()
}

#[test]
fn borders_move_between_their_two_neighbours() {
    let mut w = ws();
    w.split(Axis::Row);
    w.split(Axis::Row);
    let area = Rect::new(0, 0, 92, 20); // three panes of 30
    let border = w.areas(area).1[0].clone();
    w.resize_border(area, &border, 50);
    assert_eq!(sizes(&w, area).iter().map(|s| s.0).collect::<Vec<_>>(), [44, 16, 30]);
    let border = w.areas(area).1[0].clone();
    w.resize_border(area, &border, 0);
    assert_eq!(sizes(&w, area)[0].0, 16, "no pane gets too small");
    // The proportions survive a change of window size.
    let wide = Rect::new(0, 0, 182, 20);
    assert!(sizes(&w, wide)[1].0 > 80);
}

#[test]
fn stacked_panes_resize_at_the_lower_tab_bar() {
    let mut w = ws();
    w.split(Axis::Column);
    w.split(Axis::Row);
    let area = Rect::new(0, 0, 61, 30);
    let borders = w.areas(area).1;
    let horizontal = borders.iter().find(|b| b.axis == Axis::Column).unwrap().clone();
    assert_eq!((horizontal.rect.y, horizontal.rect.width, horizontal.rect.height), (15, 61, 1));
    w.resize_border(area, &horizontal, 22);
    assert_eq!(sizes(&w, area), [(61, 22), (30, 8), (30, 8)]);
}

#[test]
fn the_focused_pane_grows_along_an_axis() {
    let mut w = ws();
    w.split(Axis::Row);
    let area = Rect::new(0, 0, 81, 20);
    w.resize_pane(area, Axis::Row, 10); // the last pane grows leftwards
    assert_eq!(sizes(&w, area).iter().map(|s| s.0).collect::<Vec<_>>(), [30, 50]);
    w.cycle_pane(1);
    w.resize_pane(area, Axis::Row, 4);
    assert_eq!(sizes(&w, area).iter().map(|s| s.0).collect::<Vec<_>>(), [34, 46]);
    w.resize_pane(area, Axis::Column, 4); // nothing is stacked
    assert_eq!(sizes(&w, area)[0].1, 20);
}
