# Orbital Rebellion — Agent Guide

## Rendering research
Use Gemini Carbon through `agy` for rendering and gameplay improvements. Select the Carbon model explicitly when using Gemini Assist. Verify recommendations against primary sources and in-engine captures.

## Verification Commands
- Run unit and integration tests with `cargo nextest run --workspace` (alias: `cargo nt`). Run `cargo test --workspace --doc` when verifying doctests.
- Run lints with `cargo clippy --workspace --all-targets -- -D warnings`.
- Smoke-test GPU initialization and WGSL compilation with `cargo run -p orbital-rebellion-game -- --smoke-test-frames 5`.

## Architecture Guardrails
- Keep `crates/engine` headless: zero windowing, GPU, or audio dependencies belong in `crates/engine/Cargo.toml`.
- Keep the disk-safe `[profile.dev]` settings in `Cargo.toml` (`debug = "line-tables-only"`, dependency `debug = 0`).

## Where to Look
- Naming identifiers, UI copy, or comments -> read `GLOSSARY.md`.
- Changing crate dependencies, physics/rendering architecture, or glTF asset tags -> read `docs/adr/0001-zero-framework-rust-engine.md` and `docs/TECHNICAL_BLUEPRINT.md`.
