# V0.8 advanced recipe extensions

25 V0.7 recipes retained unchanged, plus 8 experimental variants. Optional piecewise linear master/RGB curves, circular hue bands with smooth weights, hue/saturation/lightness adjustment and a color-range skin protection heuristic. Skin protection blends toward original chroma with mapped luma shift; it is not skin segmentation, and wood, orange clothes and other colors can match. All calculations are display-referred sRGB, not scene-linear RAW processing. Existing recipes do not change when optional fields are absent. No proprietary algorithm is claimed.

75 previous LUTs passed generation; E2E failed before running browser because Playwright 1.51.1 does not support Ubuntu 26.04. Pin Ubuntu 24.04 and check HTTP startup. V0.8 CI aims for 33 x 3 = 99 LUTs and 33 x 4 x 3 = 396 real-photo numerical renders. No images or LUT payloads uploaded. Aesthetic review, native Rust recipe port, 16-bit Hald decoding and repository license remain open.
