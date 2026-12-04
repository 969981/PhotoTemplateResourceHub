# V0.47 blind-fit benchmark

Run (generate the workspace lockfile first if absent):
`cargo generate-lockfile`

`cargo run --locked --release -p recipe-core --example inverse_fit_benchmark -- inverse-fit-report.json`

All 100 project-authored recipes are transformed into 33^3 LUTs. The fitter receives only each LUT and returns an editable approximation plus a signed 17^3 residual. The original Parameters are used only for reporting and a separate analytical-reference test.

- 729 training points and 4096 disjoint validation points per recipe, giving 72,900 training and 409,600 validation RGB points across the corpus.
- Independent 11^3 analytical-reference lattice with a 0.37-cell offset: 133,100 RGB points across the corpus. Compares both fitted and compensated outputs to the original forward model, rather than interpolated source LUT.
- JSON per recipe: original/fitted parameters, train and validation RMSE/MAE/P95/max, analytical reference RMSE/max, and whether compensation improves validation RMSE.
- Aggregate: mean, median, P95 and maximum of per-recipe RMSE, and improvement count. These are recipe-level summaries, not pooled channel quantiles.
- Coverage and finite-value assertions are hard requirements. Accuracy distributions are exploratory until measured; a successful workflow is not proof of parameter identifiability or a universal quality threshold.
- Output and generated Cargo.lock are CI artifacts, not a committed generated report. No third-party LUT or actual photo data used. The existing display RGB convention applies.

Next: use measured results to identify failure cases, derive regression thresholds, introduce per-channel curves and persist residuals with explicit signed-grid metadata. Do not equate source parameters with uniquely recoverable parameters.
