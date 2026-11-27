## Summary

<!-- The smallest view that shows the change: a short paragraph, plus pseudocode, a call tree or a `diff` if it helps. -->

## Evidence

<!-- A before and an after. For a version or status change: the failing test, then the passing one. For an interface change: a screenshot or a short recording. Paste the output of `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` and `cargo build --release`. -->

## Merge Danger

- **Door**: one-way or two-way? One-way means a revert needs more than a plain revert, for example a changed `--json` field, manifest field or exit code that scripts already read, or a change to the `updates.jsonl` record.
- **Blast radius**: what breaks if this is wrong, and who sees it? For example, a tool reported as current when it is behind, a held tool that runs its update, or a script that stops parsing `status --json`.
