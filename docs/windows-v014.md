# V0.14 Windows CLI and configurable RAW

V0.13 all five CI passed, Nikon Z6 6064 x 4040, two RGBA16 tagged renders. V0.14 Windows x64 review artifact is built on windows-2025; no GitHub Release, no signing, no bundled external LibRaw. Windows smoke tests list, CUBE, tagged PNG16 and no overwrite. Repository license still requires maintainer decision; artifact intended for technical review, not an approved distribution. Cargo dependencies remain upstream version-resolved, not a reproducible lockfile build.

RAW backend options: camera/auto/daylight WB; LibRaw brightness multiplier 0.25..4 (not guaranteed scene exposure EV); highlight mode 0..9, quality 0..3, full/half; trilinear/tetrahedral LUT sampling. Existing raw-apply defaults remain. Arguments use no shell, executable supplied by user. LibRaw may choose algorithm by sensor type; highlight reconstruction cannot recover saturated sensor data. Five pinned sample files across Nikon Z6, P1000, Canon 5D IV, Sony a7 III, Fujifilm X-T4. CI validates two full-size renders per sample plus Z6 half-size auto-WB render. Actual compatibility depends on CI; no raw/derived photos redistributed.

Windows example:
photo-cli.exe raw-apply-options korean-cream-v2 0.7 "D:\Tool\LibRaw\dcraw_emu.exe" input.NEF output.png camera 1.0 2 3 full tetrahedral

The RAW development engine is external LibRaw, not a fully native Rust camera decoder. Windows RAW processing with a user-provided backend has not been tested by Windows CI. No desktop GUI yet.
