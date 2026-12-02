# V0.2 upstream inventory

1334 candidate entries from five pinned Git repositories. OpenStill packed entries use offsets and lengths, not standalone CUBE files. HaldCLUT candidates are path-based, not pixel-validated. No asset payloads copied. Git blob SHA is not a SHA256 file digest. License evidence paths and catalog claims are unverified. Rule matches are candidate categories only; unmatched items remain unclassified rather than guessed. G'MIC, FreshLUTs and spektrafilm remain unresolved.

Run `node scripts/scan-upstream.mjs` to regenerate a candidate snapshot with the current default branch heads. Use GITHUB_TOKEN if available. Scheduled CI emits a reviewable artifact, never pushes or publishes assets automatically.
