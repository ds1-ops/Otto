//! Times the work a table the size of a real screening run puts the window through, from
//! the file to a drawn graph:
//!
//!     cargo run --release -p otto-engine --example big_import -- path/to.csv
//!
//! `tests/scale.rs` holds the bounds that fail the build; this is for looking at where the
//! time actually goes on a table of your own.
use std::time::Instant;
use otto_engine::Engine;

fn main() {
    let path = std::env::args().nth(1).expect("csv path");
    let mut e = Engine::new();
    let t = Instant::now();
    e.call("table_import_file", serde_json::json!({ "path": path })).unwrap();
    println!("import                      {:>10.1?}", t.elapsed());

    let t = Instant::now();
    e.call("table_describe", serde_json::json!({ "table": "T1" })).unwrap();
    println!("table_describe              {:>10.1?}", t.elapsed());

    for (name, args) in [
        ("column_bar, replicates shown", serde_json::json!({ "kind": "column_bar", "x": "Condition", "y": ["IL2"] })),
        ("grouped, 8 bars            ", serde_json::json!({ "kind": "grouped_interleaved", "x": "Condition", "y": ["IL2"], "group": ["Additive"] })),
        ("xy, one line per donor     ", serde_json::json!({ "kind": "xy_points_line", "x": "Timepoint", "y": ["IL2"], "group": ["Condition"] })),
    ] {
        let t = Instant::now();
        let out = e.call("graph_create", args).unwrap();
        let id = out.data.as_ref().and_then(|d| d["id"].as_str()).unwrap().to_string();
        e.call("graph_set_mapping", serde_json::json!({ "graph": &id, "replicate_by": "Donor" })).ok();
        e.call("graph_set_summary", serde_json::json!({ "graph": &id, "replicates": "individual" })).unwrap();
        println!("create {name} {:>10.1?}", t.elapsed());
        let t = Instant::now();
        let r = e.render_graph(&id).unwrap();
        let svg = r.svg();
        println!("  render + svg ({:>5} pts)  {:>10.1?}  {} KB", r.data.points.len(), t.elapsed(), svg.len() / 1024);
    }

    let t = Instant::now();
    e.call("project_summary", serde_json::json!({})).unwrap();
    println!("project_summary             {:>10.1?}", t.elapsed());

    let t = Instant::now();
    for r in 0..50 {
        e.call("table_set_cells", serde_json::json!({ "row": r, "column": "IL2", "values": [[1.0]] })).unwrap();
    }
    println!("50 cell edits               {:>10.1?}", t.elapsed());

    let t = Instant::now();
    e.call("table_add_rows", serde_json::json!({ "count": 10 })).unwrap();
    println!("add 10 rows                 {:>10.1?}", t.elapsed());
}
