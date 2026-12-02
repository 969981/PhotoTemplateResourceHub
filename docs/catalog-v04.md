# V0.4 numerical validation and unified catalog

V0.3 baseline: 439/439 passed (420 pack entries, 19 file samples); G'MIC web scan yielded 755 candidates, not 1100+. See indexes/validation-baseline.json for run references. OpenStill catalog declares {"CC0-1.0":127,"CC-BY-SA-4.0":293}; these are claims, not approvals.

The build performs full CUBE text roundtrip for each packed entry, hashes normalized six-decimal tables with size and assumed unit domain, and samples a synthetic 9^3 RGB grid. Numeric matches do not establish color-managed visual equivalence. No LUT or derived image is published. Metadata SQLite and JSON artifacts combine the five pinned Git inventories with a fresh G'MIC scan, retaining URLs, original names and candidate categories. Unknown translations remain null. All assets remain blocked from redistribution; file hashes only cover sampled actual files. CI has to pass before accepting results.
