# `chem-protocol-dsl` Agent & Contributor Guide

`chem-protocol-dsl` pairs a pragmatic wet-lab symbolic grammar (Protocol DSL v5.5) with a typed, physical-unit intermediate representation (`ProtocolIr`), deterministic stoichiometry/safety critic, and ACS/JACS Supporting Information (SI) compiler.

Start with [DESIGN.md](DESIGN.md) before modifying grammar tokens, validation rules, or SI prose formatting. For consuming the CLI or Rust crate from an external agent or ELN, see the [Agent & Library API Reference](README.md#agent--library-api-reference). Community PRs for unsupported chemistry or phrasing improvements are always welcome ([CONTRIBUTING.md](CONTRIBUTING.md)).

## Architecture Invariants

- **Low-Cost Symbolic DSL First, Local JSON Second:** Keep LLM/agent outputs in compact Protocol DSL v5.5 (~3–4.5× fewer tokens than JSON) and lift to typed `ProtocolIr` / JSON locally in Rust at zero token cost via `compact_dsl_to_protocol_ir()`.
- **Dual-IR + Semantic Critic Pipeline:** Keep the lenient bench-note parser (`REAGENTS:`, `SETUP_`, phased `REACTION_`, `WORKUP_`, `PURIFICATION_`) decoupled from deterministic chemistry checks (`ProtocolIr`, physical newtypes in [`src/units.rs`](src/units.rs), 44-solvent boiling-point/CAS catalog in [`src/catalog.rs`](src/catalog.rs), and [`src/validator.rs`](src/validator.rs)).
- **Lenient Input Format, Strict Physical Checks:** Tolerate harmless punctuation/layout variations in `REAGENTS:` tables while failing loudly on duplicate reagent keys, `<= 0` amounts, unsealed boiling-point violations, `> 100%` yields, invalid CAS checksums, and equivalent mismatches.
- **Transport-Agnostic Offline Core:** The Rust crate compiles and passes `100%` offline with zero network calls or API keys (`serde` + `serde_json` only). Live LLM HTTP loops belong strictly outside Rust in opt-in scripts gated by explicit flags/env vars.
- **Strict Rust Safety:** Both library and binaries enforce `#![forbid(unsafe_code)]` and `#![deny(clippy::all)]`.

## Agile Workflow & Git Discipline

- Work on short-lived, focused branches off `main` (`feat/...`, `fix/...`, `docs/...`), separating `behavior-neutral` refactors from `behavior-changing` PRs.
- Use Conventional Commits with raw diff stats from `git diff --cached --numstat`:

  ```text
  <type>(scope): <intent within the broader change>

  Files:
  - `path/to/file.rs` (+X/-Y): <what changed and why>.
  ```

- Commit **PNG** figures only under `docs/figures/<name>.png` (never commit SVGs) and embed them in PR descriptions with commit-pinned blob URLs (`?raw=true`).
- Before opening PRs, authoring tests, or creating figures, read the matching repo skill under `.agents/skills/`:
  - **PR taxonomy, format, and `<= 500`-word cap:** `.agents/skills/pr-template/SKILL.md`
  - **Diagrams, benchmark plots, and PNG hygiene:** `.agents/skills/visual-proof/SKILL.md`
  - **Offline Rust integration & critic test standards:** `.agents/skills/testing-guidance/SKILL.md`

## Local Verification & Optional Git Hooks

Run the full offline verification suite before pushing any change (zero API keys required):

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cargo run --locked --bin chem-protocol-eval -- --verify-fixtures
cargo run --locked --bin chem-protocol-dsl -- validate fixtures/suzuki_coupling.dsl
```

Optional local pre-commit guard (`cargo fmt --check`, `cargo clippy`, blocks `.svg` files in `docs/figures/`):

```bash
git config core.hooksPath .githooks
```
