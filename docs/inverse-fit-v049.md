# V0.49 residual precision and persistence

V2 CI 47282919397, artifact 15815728758: 7/7 tests and 100/100 recipes. Recomputed from six-decimal CI log rows: V2 pure mean RMSE 0.00660402 versus V1 0.00813041; compensated 0.00175917 versus 0.00201259. 97/100 pure and 87/100 compensated improved; all 100 improved with compensation relative to V2 pure. Pure regressions: cinematic-bleach, fest-midautumn, cinematic-noir. No universal holdout non-regression guarantee.

PTRFIT01 binary package:
- byte 0..8: ASCII magic/version PTRFIT01.
- byte 8..12: u32 LE grid side (17/33/65).
- byte 12..16: u32 LE UTF-8 JSON parameter byte count (max 65536).
- following bytes: existing Parameters JSON, then exactly 12*N^3 bytes of signed RGB f32 LE, red-fast lattice, unit display RGB convention, trilinear input-indexed residual.
- Decoder rejects unsupported version, invalid length, unsupported grid, invalid parameters, nonfinite or outside [-1,1] residual values. No trailing bytes. No checksum/authentication yet; valid-value corruption is not detectable. No source LUT provenance or profile stored yet. Not a CUBE or Hald.
- Reconstruct clamp(P(x)+strength*R(x)); after editing P, residual remains fixed unless rebuilt from source.

Benchmark 100 recipes x 3 resolutions, rebuild each residual from same source 33^3 LUT and same fitted parameters (not upsampled residual). For each package encode/decode, compare residual exactly and rendered values within 1e-12, evaluate on 23^3 grid with offset 0.37. This grid is disjoint from all residual lattices, unlike the prior 16^3 midpoint grid which coincides with some 33^3/65^3 nodes. Compare separately to interpolated source LUT and analytical source recipe. Higher precision need not improve analytical truth if source LUT already lost information. CI report residual-report.json. Pending V0.49 CI.

Payload sizes excluding JSON/header: 17^3 58956 bytes, 33^3 431244 bytes, 65^3 3295500 bytes. No real corpus/desktop claims.
