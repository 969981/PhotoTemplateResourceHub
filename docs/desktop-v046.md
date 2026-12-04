# V0.46 LUTInverseFitCore (pending CI)

The Rust recipe-core inverse_fit module approximates bounded unit-domain display RGB CUBE/Hald LUTs (after existing decoding). It does not identify the original editor, camera, color profile, exposure or raw-processing pipeline. Non-unit domains and out-of-range LUTs are rejected.

- Deterministic staged coordinate descent: exposure, contrast, saturation, lift, RGB gain; shared monotone 5-point curve; six fixed-center HSL bands (28 scalar coordinates total). Weak neutral regularization. Existing recipe-core Parameters is the editable output; channel curves, shadows, highlights, skin protection and other parameters are not inferred in this version.
- Training: 9^3 endpoint lattice (729 RGB vectors, 2187 channels). Validation: disjoint 16^3 cell-center lattice (4096 RGB vectors, 12288 channels). Metrics: normalized RGB channel RMSE, MAE, P95, max. Not a global bound or perceptual Delta E.
- Signed residual grid at 17/33/65: R(x) = target(x) - recipe(x). Reconstruct by clamp(recipe(x) + strength * R(x)), indexed by original input x. This is not an ordinary composable output LUT and must not be exported as one. After editing parameters it is a fixed optional correction, not a guarantee of original target fidelity.
- Tests: identity, cross-channel residual improvement and lattice reconstruction, invalid inputs. Pending actual CI; no real corpus performance claims.
- Next: independent corpus audit against generated recipes and licensed real LUTs, color-space metadata, per-channel curves, model selection, serialization and desktop integration. Do not label inferred parameters native XMP/NP3 equivalents.
