//! An .otto file written before the newest graph settings existed must still open, with
//! every new field falling back to the way Otto has always drawn.
use otto_core::{Project, Replicates, SymbolFill};

#[test]
fn an_old_project_opens_with_the_new_settings_at_their_defaults() {
    let bytes = std::fs::read("../../examples/Otto functional test.otto").unwrap();
    let project: Project = serde_json::from_slice(&bytes).unwrap();
    assert!(!project.graphs.is_empty(), "the example project has graphs");
    for g in project.graphs.iter() {
        assert!(g.outline, "{}: filled shapes keep their outline", g.name);
        assert_eq!(g.y_axis.divisions, None, "{}: Y ticks stay automatic", g.name);
        assert_eq!(g.x_axis.divisions, None, "{}: X ticks stay automatic", g.name);
        assert_eq!(g.symbol_fill, SymbolFill::Solid, "{}: symbols stay filled", g.name);
        assert!(g.spread.is_empty(), "{}: no precomputed spread", g.name);
        assert_ne!(g.summary.replicates, Replicates::Precomputed, "{}", g.name);
    }
}
