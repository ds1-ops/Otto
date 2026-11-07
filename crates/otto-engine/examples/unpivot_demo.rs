//! Melts a wide file and shows what came out:
//!
//!     cargo run --release -p otto-engine --example unpivot_demo -- "data/fixtures/cytokine panel (wide).csv" Donor Treatment "Timepoint (h)"
//!
//! Everything after the path names the columns that identify a row; the rest is melted.

use std::time::Instant;

use otto_engine::Engine;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: unpivot_demo <file> [keep columns…]");
    let keep: Vec<String> = args.collect();

    let mut e = Engine::new();
    e.call("table_import_file", serde_json::json!({ "path": path })).unwrap();
    let t = &e.project.tables[0];
    println!("read     {} rows x {} columns: {}", t.nrows, t.ncols(), t.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "));

    let start = Instant::now();
    let out = e.call("table_unpivot", serde_json::json!({ "keep": keep, "name_column": "Analyte", "drop_blank": true })).unwrap();
    println!("melted   {:?}\n         {}", start.elapsed(), out.message);

    let t = &e.project.tables[0];
    println!("now      {} rows x {} columns: {}", t.nrows, t.ncols(), t.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(", "));
    println!("\nfirst rows:");
    for r in 0..6.min(t.nrows) {
        let cells: Vec<String> = t.columns.iter().map(|c| c.display(r)).collect();
        println!("  {}", cells.join("  "));
    }

    // The shape a graph can actually use.
    e.call("graph_create", serde_json::json!({ "kind": "grouped_interleaved", "x": "Analyte", "y": ["Value"], "group": "Treatment" })).unwrap();
    let r = e.render_graph("G1").unwrap();
    println!("\ngraphed  {} bars from {} points", r.data.groups.len(), r.data.points.len());
}
