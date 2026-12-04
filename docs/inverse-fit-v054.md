# V0.54 RGBTable creative profile research

V0.53 CI 47288240945: 100/100 XMP conversions, 16/16 XMP tests and 10/10 recipe tests. 98/100 improved both independent RGB RMSE and mean Delta E00. From eight-decimal log rows: direct vs selected RMSE 0.0545402066 / 0.0266233156, mean Delta E00 5.1079477690 / 2.5773104491. Windows CI 47288240643 succeeded. The worst selected mean Delta E00 was effects-mono 9.25775646. This is internal interpreter evidence, not Lightroom validation.

References:
- Adobe Profiles SDK: https://www.adobe.com/support/downloads/dng/dng_sdk.html
- DNG SDK source mirror: https://github.com/greateggsgreg/dng_sdk/blob/main/dng_big_table.h and dng_big_table.cpp
- Public format research: https://github.com/MariuzM/learning-archive/blob/main/lut-to-lightroom-camera-profile/docs/XMP_RGBTABLE_FORMAT.md
- Cross-check: https://github.com/pyrocat101/Fujifilm-LUTs and https://github.com/mvimercati/xmp2cube

Experimental narrow subset: type/version 1/1, 3D, 2..32 grid, encoded sRGB primaries/gamma, clipped gamut, amount range 0..2. 16-bit modular deltas, B-fast wire order vs R-fast project LUT, little endian, zlib plus declared decoded length, custom LSB-first Base85, MD5 referenced table ID. Profile XML emits a Look, not a Develop preset. MD5 is format identity, not authentication. Only one flat referenced table supported; other spaces, extra flags, other layouts and profile settings are intentionally unsupported. Extraction is not complete look rendering. No automatic log conversion, camera profile cancellation, arbitrary flags, third-party sample, or Adobe import evidence yet. The independently generated Python identity fixture is synthetic, not an Adobe-generated reference.

Benchmark bakes the edited PTRFIT transform at 32^3 with full residual; encode/extract, check node quantization, audit tetrahedral sampling on the independent 11^3 offset grid. Reports mean/P95/max Delta E00 and RGB RMSE against edited transform, not Adobe. 100 authored looks planned, CI pending. Avoid combining full baked profile with the same fitted adjustment preset: that would double-apply the grade. Desktop integration after codec verification.
