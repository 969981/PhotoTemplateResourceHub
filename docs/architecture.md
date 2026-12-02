# Architecture

Registry -> pinned inventory -> license gate -> format validation -> canonical catalog -> previews -> release. Keep style identity separate from file variants; do not assume cross-engine equivalence. IDs immutable, display names editable, aliases explicit. Color space is unknown until evidenced. Each variant owns its own license, source revision, hash and capability. Rust modules: taxonomy-core, template-core; later lut-core, hald-core, render-core. Distribute large approved assets via versioned Release packages; keep indexes in Git.
