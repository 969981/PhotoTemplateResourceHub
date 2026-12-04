# V0.48 V2 inverse fit

V1 benchmark CI run 47281261630 (head ad745d1b089a1772519b7b802ec46066d3b7755c): 100/100 recipes, all residuals improved validation RMSE, 6/6 unit tests. Artifact 15815532019 contains full report and dependency lockfile. Statistics below are recomputed from 100 six-decimal per-recipe log rows:

| Per-recipe RMSE statistic | Pure | Compensated |
|---|---:|---:|
| Mean | 0.00813041 | 0.00201259 |
| Median | 0.007987 | 0.0019545 |
| P95 | 0.014176 | 0.003671 |
| Maximum | 0.019818 | 0.004703 |

Worst pure cases: seasonal-maple-deep, seasonal-ginkgo-v2, japanese-pastel, cinematic-teal-v2. Worst compensated: seasonal-ginkgo-v2, seasonal-maple-deep. These are display RGB RMSE, not perceptual errors.

V2 adds six shadow/highlight RGB coefficients and nine independent channel curve knot ordinates, expanding capacity from 28 to 43 coordinates. V1 remains unchanged as baseline. V2 initializes from V1 then jointly refines stage 3 (34 coordinates) and stage 4 (43 coordinates); only unregularized training loss selects among baseline and stage candidates. The holdout is not used for selection. Each candidate uses weak neutral regularization during search. Monotone curve knots have fixed endpoints.

The benchmark compares V1/V2 on the same 100 LUTs and grid, records both parameter sets and both validation error reports, reports counts of improvement separately for pure and compensated outputs. Training non-regression is asserted; holdout improvement is measured, not guaranteed. Independent analytical model verification is retained for V2. No claims of recovered true source parameters. No HDR, real third-party LUT or desktop validation yet. V2 CI pending.
