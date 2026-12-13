# Contributing to `chem-protocol-dsl`

**All chemists, lab researchers, students, and engineers are welcome to open issues or pull requests.**

Synthetic chemistry is vast, and no single author runs every reaction class. If you encounter **unsupported chemistry**, missing bench tokens, awkward SI phrasing, or a safety/stoichiometry check that should exist (or fired falsely on a real procedure), we want to hear from you and welcome PRs.

## High-Value Contributions

- **Unsupported wet-lab operations & glassware**: Schlenk/glovebox manipulations, flow chemistry, electrochemistry, mechanochemistry, solid-phase synthesis, bioconjugation, specialized distillations, lyophilization, or custom workups/purifications.
- **Better SI phrasing & terminology**: improvements to [`src/protocol_dsl/phrases.rs`](src/protocol_dsl/phrases.rs) and [`src/protocol_dsl/decoder.rs`](src/protocol_dsl/decoder.rs) so compiled prose reads like real ACS/JACS Supporting Information.
- **Solvent catalog & safety/critic rules**: additional lab solvents and boiling points in [`src/catalog.rs`](src/catalog.rs), or deterministic hazard/stoichiometry checks in [`src/validator.rs`](src/validator.rs) and [`src/protocol_dsl/validator.rs`](src/protocol_dsl/validator.rs).
- **Public synthetic fixtures**: anonymized or literature-derived procedures in [`fixtures/`](fixtures) demonstrating tricky real-world bench notes (never commit proprietary lab notes, personal data, or unreleased compounds).
- **Prompt & token-efficiency improvements**: keeping the Protocol DSL v5.5 grammar terse so LLM and agent calls stay ~3–4× cheaper than verbose JSON extraction.

## How to Submit a PR

1. Read [DESIGN.md](DESIGN.md) and [AGENTS.md](AGENTS.md) for architecture invariants and PR conventions.
2. Branch off `main` (`feat/...`, `fix/...`, `docs/...`), keeping refactors separate from behavior changes.
3. Add or update an offline Rust test in [`tests/protocol_suite.rs`](tests/protocol_suite.rs) or [`tests/protocol_v55_suite.rs`](tests/protocol_v55_suite.rs) proving the new token, phrase, or critic rule works without network access.
4. Run the full offline verification suite before pushing (zero API keys required):

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --locked
cargo run --locked --bin chem-protocol-eval -- --verify-fixtures
```

5. Optional: enable the local pre-commit check with `git config core.hooksPath .githooks`.

Not sure how to implement a Rust parser or decoder change? Open an issue with your raw bench note and the SI prose you would expect—even a single real-world example is super valuable.
