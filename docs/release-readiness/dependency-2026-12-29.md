# Dependency update readiness (2026-12-29)

Issue: #41

## Updates

- `proc-macro2` 1.0.109 -> 1.0.113
- `syn` 3.0.10 -> 3.0.12
- `taiki-e/install-action` pinned release 2.91.10 -> 2.91.12 in the three CI workflows

No source migration is required for these compatible patch updates. `Cargo.lock` was regenerated with the updated manifest.

## Verification

`just check` passed on the dependency-update branch, including formatting, file-length checks, Clippy with warnings denied, AST lint, 96 workspace tests, and OpenSpec validation.
