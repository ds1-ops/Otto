//! Turning a wide table into the long one Otto plots from.
//!
//! Data usually arrives with one column per condition and one row per subject:
//!
//! ```text
//! Donor   Ctrl   DrugA   DrugB
//! D01     1.2    3.4     5.6
//! D02     1.9    3.1     6.0
//! ```
//!
//! Otto wants one row per measurement, with the thing that varies in a column of its own,
//! because that is what lets a graph say "X is Condition" and a test say "compare these
//! groups":
//!
//! ```text
//! Donor   Condition   Value
//! D01     Ctrl        1.2
//! D01     DrugA       3.4
//! D01     DrugB       5.6
//! D02     Ctrl        1.9
//! ...
//! ```
//!
//! The columns kept are repeated down each block, so every measurement still knows which
//! donor it came from -- which is exactly what a paired test or one line per subject needs.

use serde::{Deserialize, Serialize};

use crate::table::{Column, ColumnKind, DataTable};
use crate::CoreError;

/// Which columns to keep and what to call the two new ones.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Unpivot {
    /// Columns that identify the row and are repeated down each block: Donor, Well,
    /// Timepoint. Every other column is melted into the two new ones.
    #[serde(default)]
    pub keep: Vec<String>,
    /// Name for the column holding the melted column names (default "Condition").
    #[serde(default)]
    pub name_column: Option<String>,
    /// Name for the column holding their values (default "Value").
    #[serde(default)]
    pub value_column: Option<String>,
    /// Leave out rows whose value is blank. A wide table padded out to a rectangle turns
    /// into a long one full of gaps otherwise.
    #[serde(default)]
    pub drop_blank: bool,
}

impl Unpivot {
    pub fn name_column(&self) -> &str {
        self.name_column.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Condition")
    }

    pub fn value_column(&self) -> &str {
        self.value_column.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Value")
    }
}

/// The long form of `t`. The kept columns come first in their original order, then the
/// name column and the value column.
pub fn unpivot(t: &DataTable, opts: &Unpivot) -> Result<DataTable, CoreError> {
    let keep: Vec<usize> = opts.keep.iter().map(|n| t.require_column_index(n)).collect::<Result<_, _>>()?;
    let melt: Vec<usize> = (0..t.ncols()).filter(|i| !keep.contains(i)).collect();
    if melt.is_empty() {
        return Err(CoreError::Invalid(
            "every column is being kept, so there is nothing to melt; leave the measurement columns out of the kept list".into(),
        ));
    }
    if melt.len() == 1 {
        return Err(CoreError::Invalid(format!(
            "only '{}' would be melted, which is the shape the table is already in",
            t.columns[melt[0]].name
        )));
    }

    // All the melted columns numeric means the values stay numbers; a mixture has to come
    // through as text, since one column cannot be both.
    let numeric = melt.iter().all(|&i| t.columns[i].kind() == ColumnKind::Numeric);

    let mut kept_cells: Vec<Vec<Option<String>>> = vec![Vec::new(); keep.len()];
    let mut names: Vec<Option<String>> = Vec::new();
    let mut numbers: Vec<Option<f64>> = Vec::new();
    let mut texts: Vec<Option<String>> = Vec::new();
    // Row by row, so a subject's measurements stay together.
    for r in 0..t.nrows {
        for &m in &melt {
            let col = &t.columns[m];
            let blank = col.is_missing(r);
            if opts.drop_blank && blank {
                continue;
            }
            for (slot, &k) in keep.iter().enumerate() {
                kept_cells[slot].push(cell_text(&t.columns[k], r));
            }
            names.push(Some(col.name.clone()));
            if numeric {
                numbers.push(col.number(r));
            } else {
                texts.push((!blank).then(|| col.display(r)));
            }
        }
    }

    let mut out = DataTable::new(&t.id, &t.name);
    for (slot, &k) in keep.iter().enumerate() {
        let src = &t.columns[k];
        let cells = std::mem::take(&mut kept_cells[slot]);
        // A kept column keeps its own type: a numeric Timepoint stays numeric so it can
        // still be an X axis, and a categorical Donor keeps its level order.
        let col = match src.kind() {
            ColumnKind::Numeric => {
                let values = cells.iter().map(|c| c.as_deref().and_then(|s| crate::table::parse_number(s, false))).collect();
                Column::numeric_formatted(&src.name, values, src.format())
            }
            ColumnKind::Categorical => Column::categorical(&src.name, &cells),
            ColumnKind::Text => Column::text(&src.name, cells),
        };
        out.add_column(col, None)?;
    }
    let name_col = out.unique_column_name(opts.name_column());
    out.add_column(Column::categorical(&name_col, &names), None)?;
    let value_col = out.unique_column_name(opts.value_column());
    out.add_column(if numeric { Column::numeric(&value_col, numbers) } else { Column::text(&value_col, texts) }, None)?;
    Ok(out)
}

/// A cell as text, for carrying a kept column's values into the longer table.
fn cell_text(col: &Column, row: usize) -> Option<String> {
    if col.is_missing(row) {
        None
    } else {
        Some(col.display(row))
    }
}

/// The columns a wide table would most likely want kept: the ones at the front that are
/// not numeric, which is what an identifier usually looks like. A table that is numeric
/// all the way across gets nothing, and melts whole.
pub fn likely_keep(t: &DataTable) -> Vec<String> {
    t.columns
        .iter()
        .take_while(|c| c.kind() != ColumnKind::Numeric)
        .map(|c| c.name.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide() -> DataTable {
        let mut t = DataTable::new("T1", "wide");
        let donors: Vec<Option<String>> = ["D01", "D02", "D03"].iter().map(|s| Some(s.to_string())).collect();
        t.add_column(Column::categorical("Donor", &donors), None).unwrap();
        t.add_column(Column::numeric("Ctrl", vec![Some(1.2), Some(1.9), None]), None).unwrap();
        t.add_column(Column::numeric("DrugA", vec![Some(3.4), Some(3.1), Some(2.8)]), None).unwrap();
        t.add_column(Column::numeric("DrugB", vec![Some(5.6), Some(6.0), Some(5.1)]), None).unwrap();
        t
    }

    fn opts(keep: &[&str]) -> Unpivot {
        Unpivot { keep: keep.iter().map(|s| s.to_string()).collect(), name_column: None, value_column: None, drop_blank: false }
    }

    #[test]
    fn a_wide_table_becomes_one_row_per_measurement() {
        let long = unpivot(&wide(), &opts(&["Donor"])).unwrap();
        assert_eq!(long.ncols(), 3);
        assert_eq!(long.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Donor", "Condition", "Value"]);
        assert_eq!(long.nrows, 9, "three donors by three conditions");

        // A subject's measurements stay together, in the order the columns had.
        let at = |r: usize| (long.columns[0].display(r), long.columns[1].display(r), long.columns[2].number(r));
        assert_eq!(at(0), ("D01".into(), "Ctrl".into(), Some(1.2)));
        assert_eq!(at(1), ("D01".into(), "DrugA".into(), Some(3.4)));
        assert_eq!(at(2), ("D01".into(), "DrugB".into(), Some(5.6)));
        assert_eq!(at(3).0, "D02");
        // The blank stays blank rather than becoming a zero.
        assert_eq!(long.columns[2].number(6), None, "D03 has no Ctrl value");
        assert_eq!(long.columns[0].display(6), "D03", "and still knows whose it is");
    }

    #[test]
    fn blank_measurements_can_be_left_out() {
        let mut o = opts(&["Donor"]);
        o.drop_blank = true;
        let long = unpivot(&wide(), &o).unwrap();
        assert_eq!(long.nrows, 8, "the one blank is gone");
        assert!((0..long.nrows).all(|r| long.columns[2].number(r).is_some()));
    }

    #[test]
    fn the_new_columns_can_be_named() {
        let mut o = opts(&["Donor"]);
        o.name_column = Some("Treatment".into());
        o.value_column = Some("IL2".into());
        let long = unpivot(&wide(), &o).unwrap();
        assert_eq!(long.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Donor", "Treatment", "IL2"]);
        // The name column is categorical, so it can order the bars of a graph.
        assert_eq!(long.columns[1].kind(), ColumnKind::Categorical);
        assert_eq!(long.columns[1].levels(), ["Ctrl", "DrugA", "DrugB"]);
    }

    /// A kept column keeps its own type, so a numeric one can still be an X axis.
    #[test]
    fn kept_columns_keep_their_type() {
        let mut t = DataTable::new("T1", "w");
        t.add_column(Column::numeric("Timepoint", vec![Some(0.0), Some(24.0)]), None).unwrap();
        t.add_column(Column::numeric("A", vec![Some(1.0), Some(2.0)]), None).unwrap();
        t.add_column(Column::numeric("B", vec![Some(3.0), Some(4.0)]), None).unwrap();
        let long = unpivot(&t, &opts(&["Timepoint"])).unwrap();
        assert_eq!(long.columns[0].kind(), ColumnKind::Numeric);
        assert_eq!(long.columns[0].number(0), Some(0.0));
        assert_eq!(long.columns[0].number(2), Some(24.0));
    }

    /// Melted columns of different types cannot share one numeric column, so the values
    /// come through as text rather than silently dropping the ones that are not numbers.
    #[test]
    fn a_mixture_of_types_melts_into_text() {
        let mut t = DataTable::new("T1", "w");
        t.add_column(Column::text("Id", vec![Some("a".into())]), None).unwrap();
        t.add_column(Column::numeric("Num", vec![Some(1.0)]), None).unwrap();
        t.add_column(Column::text("Note", vec![Some("high".into())]), None).unwrap();
        let long = unpivot(&t, &opts(&["Id"])).unwrap();
        assert_eq!(long.columns[2].kind(), ColumnKind::Text);
        assert_eq!(long.columns[2].display(0), "1");
        assert_eq!(long.columns[2].display(1), "high");
    }

    #[test]
    fn nothing_to_melt_is_refused_with_a_reason() {
        let t = wide();
        let err = unpivot(&t, &opts(&["Donor", "Ctrl", "DrugA", "DrugB"])).unwrap_err().to_string();
        assert!(err.contains("nothing to melt"), "{err}");
        let err = unpivot(&t, &opts(&["Donor", "Ctrl", "DrugA"])).unwrap_err().to_string();
        assert!(err.contains("already in"), "{err}");
        let err = unpivot(&t, &opts(&["Nope"])).unwrap_err().to_string();
        assert!(err.contains("Nope"), "{err}");
    }

    #[test]
    fn the_likely_identifying_columns_are_the_leading_non_numeric_ones() {
        assert_eq!(likely_keep(&wide()), ["Donor"]);
        let mut t = DataTable::new("T1", "w");
        t.add_column(Column::numeric("A", vec![Some(1.0)]), None).unwrap();
        assert!(likely_keep(&t).is_empty(), "a table that is numeric throughout melts whole");
    }
}
