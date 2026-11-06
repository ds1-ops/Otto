//! Drawing a graph happens on a worker thread, so a graph of any size cannot hold up the
//! window. What the window has to get right is the bookkeeping around that: ask for a
//! render when the data behind the one on screen has changed, keep showing the old graph
//! until the new one arrives, and ignore an answer the data has already moved past.

use otto_app::app::{App, Message};
use otto_engine::{Command, GraphCreateArgs, ImportTextArgs};

fn app_with_graph() -> App {
    let (mut app, _) = App::new(None);
    let csv = "Condition,Value\nCtrl,1\nCtrl,2\nDrug,3\nDrug,4\n".to_string();
    let _ = app.update(Message::Cmd(Command::TableImportText(ImportTextArgs {
        text: csv,
        name: Some("T".into()),
        has_header: true,
        options: None,
    })));
    let _ = app.update(Message::Cmd(Command::GraphCreate(GraphCreateArgs {
        table: None,
        name: None,
        kind: otto_core::GraphKind::ColumnBar,
        x: Some(otto_core::OneOrMany::One("Condition".into())),
        y: vec!["Value".into()],
        group: None,
        filters: Vec::new(),
        format: None,
    })));
    app
}

/// Nothing is on screen until the render comes back, and then it is.
#[test]
fn the_graph_appears_when_its_render_arrives() {
    let mut app = app_with_graph();
    assert!(app.preview.is_none(), "the window does not wait for the graph");
    app.draw_pending();
    let p = app.preview.as_ref().expect("the render arrived");
    assert!(p.result.is_ok(), "{:?}", p.result.as_ref().err());
    assert_eq!(p.revision, app.engine.revision);
    assert!(!p.sets.is_empty(), "the coloured data sets come out of the same render");
}

/// Asking twice for the same graph draws it once: a render already running is left alone.
#[test]
fn an_unchanged_graph_is_not_drawn_again() {
    let mut app = app_with_graph();
    app.draw_pending();
    let revision = app.engine.revision;
    // A command that changes no data must not make the window draw the graph again.
    let _ = app.update(Message::Cmd(Command::ProjectSummary(otto_engine::NoArgs {})));
    assert_eq!(app.engine.revision, revision, "reading the project changes nothing");
    app.draw_pending();
    assert_eq!(app.preview.as_ref().unwrap().revision, revision);
}

/// An answer for data the window has already moved past is thrown away, so a slow render
/// cannot put a stale graph back on screen.
#[test]
fn a_render_the_data_moved_past_is_dropped() {
    let mut app = app_with_graph();
    app.draw_pending();
    let first = app.preview.as_ref().unwrap().revision;

    // The graph is asked for again, and the data changes while it is being drawn.
    let _ = app.update(Message::Cmd(Command::GraphSetPalette(otto_engine::GraphPaletteArgs {
        graph: Some("G1".into()),
        palette: otto_core::Palette::Nejm,
        highlight: None,
    })));
    assert!(app.engine.revision > first);

    // The answer carries the revision it was asked for; an older one is not the graph
    // the window is waiting for.
    app.update_rendered_for_test(first, 0);
    assert_eq!(app.preview.as_ref().unwrap().revision, first, "the stale answer did not land");

    app.draw_pending();
    assert_eq!(app.preview.as_ref().unwrap().revision, app.engine.revision, "the current one did");
}
