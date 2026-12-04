# V0.52 inverse editor

Core CI 47285648042: 10/10 Rust tests, 300/300 PTRFIT02 packages with roundtrip, source-match and corruption checks; 300 perceptual reports. Log-derived per-recipe averages, 17/33/65:
- mean Delta E00 to LUT: 0.0718332728 / 0.0280503166 / 0.0095238648.
- mean per-recipe P95: 0.2858959439 / 0.1423893915 / 0.0534874935.
- mean Delta E00 to analytical recipe: 0.0766103589 / 0.0309161457 / 0.0304432173.
Assumed encoded sRGB D65 only; not a pooled P95 or guarantee for other LUTs.

Windows CI 47285648112 passed node syntax, failed Tauri build script due to missing icons/icon.ico. Reuse existing desktop/make_icon.py with Pillow before cargo check. Subsequent Windows verification pending.

Four graphical SVG curves show and edit interior ordinates, fixed abscissas and endpoints; numeric fields retained. Pointer drag records one edit step; immutable 50-step history includes parameters and residual strength, reset on source change. Undo/redo and branch invalidation unit tests added. Preview uses the existing 33^3 baked LUT path; stale parameter revisions rejected. Actual WebView interactions and real photo rendering not yet verified. PTRFIT02 stores parameters and full residual, not current strength or history. No XMP export, HSL wheel or installer yet.
