# V0.5 real-photo rendering and provenance

V0.4 accepted: 420/420 roundtrips, 417 unique numeric tables, three duplicate groups, 2,089 candidates, 1,342 classified. Results in indexes/v04-acceptance.json.

77 OpenStill original LUTs have matching pinned catalog, recipes, per-entry provenance and CC0 license declaration. The repository records proposed Chinese translations of all 77. This is evidence concordance, not a blanket upstream permission or maintainer's release approval. No redistribution approved yet. A LUT color look cannot create spatial blur, halation or grain merely because its name suggests it.

Four pinned photographs from scikit-image v0.25.2: NASA astronaut, Rachel Michetti coffee, Stefan van der Walt cat, SpaceX launch. Upstream attribution and individual declarations are in samples/registry.json; documentation: https://github.com/scikit-image/scikit-image/blob/e8a42ba85aaf5fd9322ef9ca51bc21063b22fcae/skimage/data/_fetchers.py . Each input is SHA256 checked. Embedded ICC profiles are transformed to sRGB; untagged inputs are assumed sRGB and labeled. No RAW or full color-managed pipeline claimed. Original recipes explicitly use display sRGB. Strength blending is in display RGB, not linear light.

Run `python -m pip install pillow==11.3.0 numpy==2.2.6`, then `python scripts/render_originals.py --write-previews` to generate local original and 30/70/100% PNG comparisons. CI intentionally uploads numeric metadata only until a human approves publication. Rendering covers 77 x 4 x 3 = 924 planned images, not 924 independent templates. CI acceptance required.
