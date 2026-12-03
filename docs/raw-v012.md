# V0.12 RAW diagnostics

V0.11 all four CI runs failed before compilation because lcms2 6.2.0 was yanked. Pin 6.3.0 (published version documented at https://docs.rs/crate/lcms2/6.3.0), rerun all CI. Existing ICC acceptance not claimed.

RawCore uses rawloader 0.37.1 (https://docs.rs/rawloader/0.37.1/rawloader/struct.RawImage.html) for actual file decode and metadata; no independent proprietary NEF decoder claimed. Integer 2x2 RGB Bayer only: validate active crop and CFA phase; per-channel black subtraction, white-level normalization, green-normalized camera WB, simple 3x3 same-color interpolation. Retain values over one; do not label camera-linear output as display sRGB. Camera color matrix and orientation are reported but not applied; no highlight recovery, noise reduction, tone mapping, RAW-to-LUT output or DCP matching yet.

The Nikon Z6 test file is pinned by release SHA256 and size in samples/raw-registry.json; download transiently, upload metadata/stats only. Mirror states CC0, original per-file license not independently audited for redistribution. Synthetic Bayer tests cover four phases, odd crops and above-one highlights. Real NEF acceptance depends on CI. Use photo-cli raw-info FILE.NEF or raw-linear-stats FILE.NEF.
