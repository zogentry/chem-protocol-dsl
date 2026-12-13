---
name: testing-guidance
description: Offline Rust parser, semantic critic, SI compiler, and CLI integration test standards for chem-protocol-dsl (zero API keys, mutation-killing assertions).
---
# `chem-protocol-dsl` Testing Guidance

All tests in the default suite must run **100% offline with zero API keys or network calls**.

## Where to Put Tests

1. **Protocol DSL v5.5 parsing, validation & SI prose -> [tests/protocol_v55_suite.rs](../../tests/protocol_v55_suite.rs):**
   - Exercise real public entrypoints (`parse_dsl`, `validate_dsl_with_chemistry`, `decode_dsl_with_table`, `encode_protocol` with deterministic mock closures, `build_correction_prompt`) on synthetic bench notes and exotic setups (photochemistry, gas sparges, Parr hydrogenation, telescoped steps, stock solutions).
2. **Canonical `@version` DSL, JSON Schema, physical units & offline eval -> [tests/protocol_suite.rs](../../tests/protocol_suite.rs):**
   - Test typed newtypes (`MassMg`, `VolumeMl`, `MolesMmol`, `Equivalence`, `TemperatureC`, `Percent`), `SOLVENT_CATALOG` boiling-point checks, CAS checksum validation, roundtrip `.dsl` codecs, and adversarial repair corpus.

## Assertion Strength Rules

- **Mutation check:** Every test should catch a real bug if production behavior regresses (e.g., `capitalize()` uppercasing `n-BuLi`, missing space in `until pH 2`, accepting `0 mg` or duplicate `R1`, or dropping an error diagnostic).
- **Exact specification assertions:** Assert exact rendered SI sentences, structured `ValidationCode` variants, and exit codes rather than loose non-empty checks.
- **No synthetic shortcuts:** Use only public, non-proprietary chemical reactions in `fixtures/`, and verify both `cargo test --locked` and `cargo run --locked --bin chem-protocol-eval -- --verify-fixtures` pass offline.
