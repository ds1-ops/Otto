//! Times the work a table the size of a real screening run puts the window through, from
//! the file to a drawn graph:
//!
//!     cargo run --release -p otto-engine --example big_import -- "data/fixtures/large screening run (long).csv"
//!
//! The columns are read off the file rather than named here, so this works on a table of
//! your own: the first categorical column becomes X, the second the data sets, the first
//! numeric one the values.
//!
//! `tests/scale.rs` holds the bounds that fail the build; this is for looking at where
//! the time actually goes.

use std::time::Instant;

use otto_core::ColumnKind;
use otto_engine::Engine;

fn main() {
    let path = std::env::args().nth(1).expect("usage: big_import <csv or xlsx>");
    let mut e = Engine::new();

    let t = Instant::now();
    e.call("table_import_file", serde_json::json!({ "path": path })).unwrap();
    let table = &e.project.tables[0];
    println!("{} rows x {} columns", table.nrows, table.ncols());
    println!("import                          {:>10.1?}", t.elapsed());

    let named = |kind: ColumnKind| -> Vec<String> {
        e.project.tables[0].columns.iter().filter(|c| c.kind() == kind).map(|c| c.name.clone()).collect()
    };
    let cats: Vec<String> = named(ColumnKind::Categorical);
    let nums: Vec<String> = named(ColumnKind::Numeric);
    let levels = |n: &str| e.project.tables[0].column(n).map_or(0, |c| c.levels().len());
    // Measurements sit to the right of the identifiers, so the last numeric column is
    // the one worth plotting; a column to group by has a handful of levels, and the one
    // with the most is the subject.
    let (Some(x), Some(y)) = (
        cats.iter().filter(|n| (2..=12).contains(&levels(n))).max_by_key(|n| levels(n)).or_else(|| cats.first()).cloned(),
        nums.last().cloned(),
    ) else {
        println!("needs at least one categorical and one numeric column to graph");
        return;
    };
    let subject = cats.iter().max_by_key(|n| levels(n)).cloned().unwrap_or_else(|| x.clone());
    let group = cats.iter().find(|n| **n != x && **n != subject && (2..=6).contains(&levels(n))).cloned();
    println!("graphing {y} by {x}{}, one line per {subject}\n", group.as_ref().map(|g| format!(" grouped by {g}")).unwrap_or_default());

    let t = Instant::now();
    e.call("table_describe", serde_json::json!({ "table": "T1" })).unwrap();
    println!("table_describe                  {:>10.1?}", t.elapsed());

    let cases: Vec<(&str, serde_json::Value)> = vec![
        ("column bar, every replicate ", serde_json::json!({ "kind": "column_bar", "x": &x, "y": [&y] })),
        ("grouped bars               ", serde_json::json!({ "kind": "grouped_interleaved", "x": &x, "y": [&y], "group": group.clone().unwrap_or_else(|| x.clone()) })),
        ("box plot                   ", serde_json::json!({ "kind": "box", "x": &x, "y": [&y] })),
    ];
    for (name, args) in cases {
        let t = Instant::now();
        let out = e.call("graph_create", args).unwrap();
        let id = out.data.as_ref().and_then(|d| d["id"].as_str()).unwrap().to_string();
        e.call("graph_set_mapping", serde_json::json!({ "graph": &id, "replicate_by": &subject })).ok();
        e.call("graph_set_summary", serde_json::json!({ "graph": &id, "replicates": "individual" })).ok();
        println!("create {name}     {:>10.1?}", t.elapsed());
        let t = Instant::now();
        let r = e.render_graph(&id).unwrap();
        let svg = r.svg();
        let hidden = otto_plot::hidden_by_log(&r.data, e.project.graph(&id).unwrap());
        println!(
            "  render + svg ({:>5} pts)      {:>10.1?}  {} KB{}",
            r.data.points.len(),
            t.elapsed(),
            svg.len() / 1024,
            if hidden > 0 { format!("  ({hidden} off a log axis)") } else { String::new() }
        );
    }

    let t = Instant::now();
    e.call("project_summary", serde_json::json!({})).unwrap();
    println!("project_summary                 {:>10.1?}", t.elapsed());

    let t = Instant::now();
    e.call("table_add_computed", serde_json::json!({ "formula": format!("log10([{y}] + 1)"), "name": "log10" })).unwrap();
    println!("add a computed column           {:>10.1?}", t.elapsed());

    let t = Instant::now();
    for r in 0..50 {
        e.call("table_set_cells", serde_json::json!({ "row": r, "column": &y, "values": [[1.0]] })).unwrap();
    }
    println!("50 cell edits (+ recompute)     {:>10.1?}", t.elapsed());

    let t = Instant::now();
    e.call("table_add_rows", serde_json::json!({ "count": 10 })).unwrap();
    println!("add 10 rows                     {:>10.1?}", t.elapsed());
}
