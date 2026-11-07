# A worked example

Seven synthetic experiments, the Otto project built from them, and what came out.
None of it is real measurement data: the numbers were generated to exercise every
graph type and every analysis Otto offers.

Open `Otto functional test.otto` to see the finished project, or import the CSVs
and rebuild it yourself.

## What is here

| Folder | Contents |
|---|---|
| `data/` | The seven input experiments, as they would come off a plate reader or an animal study |
| `output/` | What Otto exported: vector graphs (SVG), rasters (PNG), the plotted data (CSV) and equivalent ggplot2 / R code |
| `matplotlib/` | The same two graphs drawn in matplotlib, for comparison with Otto's publication format |

## The experiments

| File | Columns | Suits |
|---|---|---|
| `E1 cytokine release.csv` | Donor, Treatment, IL-6 (pg/mL) | Column bar, one-way ANOVA matched by donor |
| `E2 dose response.csv` | Cell line, log[Cmpd A] (nM), Replicate, Viability (%) | XY with a fitted dose-response curve |
| `E3 genotype x treatment.csv` | Genotype, Treatment, Mouse, Histology score | Grouped bars, two-way ANOVA |
| `E4 tumor growth.csv` | Group, Mouse, Day, Tumor volume (mm3) | XY over time, one line per animal |
| `E5 survival.csv` | Group, Mouse, Time (days), Event | Kaplan-Meier |
| `E6 target engagement.csv` | Animal, pS6 inhibition (%), Tumor change (%) | Scatter with correlation |
| `E7 qpcr panel.csv` | Gene, Condition, Replicate, log2 fold change | Heatmap |
| `E8 standard curve.csv` | Sample, IL-6 (pg/mL), Replicate, OD 450 | ELISA standard curve, unknowns interpolated off it |

The exported R script in `output/` had one line edited: Otto writes the absolute
path of its package library into exported code, so the copy here reads that path
from `LOCALAPPDATA` instead of naming one machine. Everything else is exactly what
Otto produced.

`E1`, `E3`, `E4` and `E5` measure the same subject more than once, so a graph or a
paired analysis needs that subject column (`Donor`, `Mouse`) set as **replicate by**
or **match by**. Without it nothing says which value belongs to which subject, and
one missing timepoint would shift every later value onto the wrong animal.

`E8` is a plate as it comes off the reader: eight standards in duplicate, then six
serum samples whose concentration is what the assay is for, so their `IL-6 (pg/mL)`
cell is empty. Those rows are not plotted and do not enter the fit. Fit the
standards with **4PL – [agonist] vs. response, variable slope** and tick
**Interpolate** in the fit dialog, and each serum row comes back with its
concentration read off the curve: Serum 01 at about 18 pg/mL up to Serum 05 at
about 400. Serum 06 reads above the top standard, so it has no concentration and
says "outside the curve" — dilute and repeat, as you would in the lab.
