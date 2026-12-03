# V0.13 explicit LibRaw development backend

V0.12 repaired Cargo dependency resolution and Hald regression passed, but ICC identity assertion failed and rawloader could not decode the pinned Nikon Z 6 14bit mode. Preserve both failure records. Do not silently substitute a preview JPEG. The color-core repair uses a strict serialized profile comparison (only creation date and optional profile ID ignored) to bypass redundant conversion; unrelated profiles still use LittleCMS. Exact identity test now required.

Retain rawloader as a separate sensor diagnostic; introduce explicit external LibRaw dcraw_emu backend for actual development. Uses camera WB, AHD, output sRGB, sRGB encoding, 16-bit and disabled automatic brightness. Backend applies its own camera color transforms and orientation; no independent matrix recovery or exact Adobe matching. Strict P6 RGB16 parser validates dimensions and raster length, bounded stdout; executable is supplied explicitly. No shell. CI installs Ubuntu security-updated libraw-bin, logs package version, decodes pinned NEF, applies korean-cream-v2 at 0 and 70%, writes tagged RGBA16 PNG, checks file headers and distinct thumbnail pixel hashes. No raw or derived images uploaded. Windows users provide trusted dcraw_emu.exe path separately. No guarantee across camera models or LibRaw versions, no visual acceptance yet.

Usage: photo-cli raw-apply korean-cream-v2 0.7 /path/to/dcraw_emu input.NEF output.png
See https://www.libraw.org/docs/Samples-LibRaw.html and https://www.libraw.org/docs/API-datastruct-eng.html .
