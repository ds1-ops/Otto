# Fixtures

Two synthetic files for trying Otto out on something the size of real work. Neither is
measurement data: the numbers are generated. The curated worked example lives in
`examples/`; these are here to be awkward.

| File | Shape | What it is for |
|---|---|---|
| `large screening run (long).csv` | 5120 rows × 9 columns | Whether the app stays responsive |
| `cytokine panel (wide).csv` | 320 rows × 15 columns | Unpivot: melts to 3787 rows × 5 |

## `large screening run (long).csv`

40 donors × 4 conditions × 2 additives × 4 timepoints × 4 replicate wells, with three
cytokines read off each well. Already in the long shape Otto plots from.

It is built to be awkward in the specific ways that used to make the window stop
responding, so it is worth scrolling, selecting and plotting rather than just importing:

- **Donor has 40 levels**, so selecting it in the column inspector draws a long list of
  level counts — the panel used to recount every level over every row on every frame.
- **5120 points land in a handful of bars**, so a column bar showing every replicate has
  to lay out a beeswarm of thousands of markers.
- **Unstimulated wells at timepoint 0 read as a true zero** (323 rows), so switching the
  Y axis to log10 has something to leave off — the panel should say how many and why.
- **64 of the 15360 readings are blank**, as a real plate is.

Current timings on this file, release build
(`cargo run --release -p otto-engine --example big_import -- "data/fixtures/large screening run (long).csv"`):

```text
import                              17 ms
create column bar, every replicate 172 ms
  render + svg (5101 points)         62 ms
project_summary                     15 ms
50 cell edits (+ recompute)          9 ms
```

## `cytokine panel (wide).csv`

A 12-plex panel as the instrument writes it: one row per donor/treatment/timepoint, one
column per analyte. This is the shape data usually arrives in and the shape Otto cannot
plot, because the thing that varies — which analyte — is spread across the header
instead of sitting in a column.

Melt it with the **One row per measurement** box in the import wizard, keeping Donor,
Treatment and Timepoint, or afterwards:

```text
table_unpivot  keep: ["Donor", "Treatment", "Timepoint (h)"]  name_column: "Analyte"
```

320 × 15 becomes 3787 × 5 (3840 less the blanks, if those are dropped), which then plots
as 12 analytes × 4 treatments. The kept columns repeat down each block, so every
measurement still knows its donor — which is what a paired test needs.

`cargo run --release -p otto-engine --example unpivot_demo -- "data/fixtures/cytokine panel (wide).csv" Donor Treatment "Timepoint (h)"`
does it and prints the first rows.
