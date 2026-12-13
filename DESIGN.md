# `chem-protocol-dsl` Design & Architecture

`chem-protocol-dsl` is a pragmatic symbolic chemistry protocol grammar, deterministic safety/stoichiometry critic, and ACS/JACS Supporting Information (SI) compiler implemented in pure Rust with zero runtime dependencies outside `serde` and `serde_json`.

---

## 1. Core Philosophy: Probabilistic Extraction + Deterministic Verification

Large language models excel at reading messy wet-lab notes, multi-language drafts, and conversational transcripts, but fail reliably when asked to emit **final academic prose and chemical arithmetic directly in one unconstrained pass**:
- Omitted masses or contradictory equivalents go unnoticed.
- Dangerous operations (e.g., heating unsealed CH₂Cl₂ to 80 °C) sound fluent in prose.
- Non-native English chemists spend hours cleaning up bench shorthand (`o/n`, `rt`, `3x`, `until pH 2`) into consistent journal voice.

Rather than inventing an overly rigid academic ontology—or letting an LLM freestyle unverified prose—`chem-protocol-dsl` treats the problem as a **working compiler pipeline**:

> **Probabilistic model proposes compact tokens; deterministic Rust parses, type-checks physics/stoichiometry, flags hazards back to the model (up to 2 self-correction rounds), and compiles uniform SI prose.**

The grammar doesn't have to be theoretically complete to deliver immediate value: it captures the high-frequency wet-lab setups chemists actually run and guarantees every quantity, unit, and endpoint that reaches prose has passed deterministic checks.

---

## 2. Pipeline Architecture & Module Map

![chem-protocol-dsl Architecture](docs/figures/protocol-dsl-architecture.png)

| Module / Binary (`src/`) | Responsibility |
| --- | --- |
| `protocol_dsl/prompts.rs` | Houses the verbatim 767-line `DSL_SYSTEM_PROMPT_V55` (formal BNF, 31 core rules, 13 worked examples, 24-item self-check) and `CORRECTION_PROMPT` / `build_correction_prompt()` so any LLM can target the exact grammar directly. |
| `protocol_dsl/parser.rs` | Parses `REAGENTS:`, `SETUP_`, phased `REACTION_` (`+` simultaneous vs. `|` sequential), `WORKUP_`, and `PURIFICATION_` lines into `ParsedDsl`, and bridges to `ProtocolIr` via `compact_dsl_to_protocol_ir()`. |
| `protocol_dsl/validator.rs` | Structural + chemistry checks (`validate_dsl`, `validate_dsl_with_chemistry`): validates grammar tokens, catches duplicate `REAGENTS:` keys or `<= 0` amounts while staying flexible on optional formats, and invokes `validator.rs` physical checks. |
| `protocol_dsl/decoder.rs` & `phrases.rs` | Thesis/SI-calibrated compiler (`decode_dsl_with_table`, `rehydrate_prose`): merges phase-tagged additions, formats `[stock]_dropwise` T2 templates, preserves chemical prefix casing (`n-BuLi`, `tert-BuOK`), spaces endpoints (`until pH 2`), and emits clean Unicode subscripts/en-dashes/minus signs. |
| `protocol_dsl/encoder.rs` | Transport-agnostic LLM loop (`encode_protocol`, `quick_validate`, `auto_format_protocol`) supporting up to `MAX_CORRECTION_ATTEMPTS = 2` bounded repair passes before acceptance. |
| `ir.rs` & `units.rs` | Typed `ProtocolIr` schema, Draft 2020-12 JSON Schema (`protocol_ir_json_schema`), and physical newtypes (`MassMg`, `VolumeMl`, `MolesMmol`, `MolarMassGPerMol`, `DensityGPerMl`, `MolarityM`, `Equivalence`, `TemperatureC`, `Percent`). |
| `catalog.rs` | Offline catalog of 44 common lab solvents + atmospheric boiling points (`SOLVENT_CATALOG`), formula-to-MW parser (`parse_formula_mw`), and CAS Registry Number checksum validator (`validate_cas_checksum`). |
| `validator.rs` | Deterministic "semantic critic" (`validate_protocol`, `format_llm_feedback`) emitting typed error codes (`ValidationCode`) and structured remediation instructions for LLMs or humans. |
| `dsl.rs`, `si.rs`, `eval.rs` | Canonical `@version` `.dsl` roundtrip codec, `ProtocolIr → SI prose` renderer, and offline evaluation harness backing the `chem-protocol-dsl` and `chem-protocol-eval` binaries. |

Both library and binaries enforce `#![forbid(unsafe_code)]` and `#![deny(clippy::all)]`.

---

## 3. Dual Representation: Symbolic Bench Grammar ↔ Typed `ProtocolIr`

Most protocol schemas choose either human-writable shorthand or machine-validated JSON. `chem-protocol-dsl` pairs **both**:

1. **Symbolic Protocol DSL v5.5 (`REAGENTS:` / `SETUP_` / `REACTION_` / `WORKUP_` / `PURIFICATION_`):**
   Optimized for **low LLM/agent token cost (~3×–4.5× smaller than equivalent JSON)** and faithful wet-lab capture—encoding glassware and air-free manifold details (`~rbf-100ml_(n2)`, `long-quartz-tube`, `schlenk|fpt-3`, `(parr)|H2-50psi-80C`), microwave (`_microwave150_stir30`), concurrent photochemistry (`hv-400nm_sparge-O2_stir60`), stock solutions (`[R2-THF-2.0M]_dropwise15_stir30`), azeotropic distillation (`conc-azeotrope-toluene-40C-x3`), and buffered eluents (`[hex-0.5%NEt3]/EtOAc-10%`) in a few compact lines. Keeping the model output in terse DSL rather than JSON keeps agent inference and repair costs at roughly 1/3–1/4 while preserving richer bench detail.
2. **Typed `ProtocolIr` & Physical Newtypes (`units.rs`):**
   Generated **locally in Rust at zero token cost** (`compact_dsl_to_protocol_ir()`). Every validated physical measurement is lifted into strongly typed units (`MassMg`, `VolumeMl`, `MolesMmol`, `Equivalence`, `TemperatureC`, `Percent`) preventing unit confusion (`mg` vs. `mmol`, `°C` vs. K) and enabling deterministic arithmetic checks across limiting reagents, declared equivalents, and theoretical yields. JSON Schema output (`schema` / `decode`) remains available as a local bridge for downstream ELN tools, not as the default LLM emission target.

---

## 4. Pragmatic Input Flexibility vs. Physical Safety Checks

Bench notes come from noisy chat messages, Markdown tables, and partial laboratory scribbles—so the parser separates **input format leniency** from **physical plausibility**:

- **Lenient `REAGENTS:` Table & Header Parsing:** Accepts varied column/Markdown layouts, optional/missing masses (`R1 = anhydrous CeCl3`), concentration annotations (`2.5 M in hexanes`), and free-text notes without rejecting harmless punctuation differences.
- **Strict Structural & Physical Critic:** Fails fast and generates actionable diagnostics when something stops making chemical sense:
  - Duplicate reagent keys (`R1` declared twice) or non-positive amounts (`0 mg`, `-0.5 mmol`).
  - Unsealed reactions heated above the solvent's atmospheric boiling point across 44 cataloged solvents.
  - Yields `> 100%` or isolated mass exceeding theoretical yield calculated from limiting `mmol` × product MW.
  - Invalid CAS Registry Number check digits, unknown `@reagent` references, and contradictory reagent equivalents.

---

## 5. Deterministic SI Compilation & Bounded Self-Correction

1. **Prose Determinism:** Compiling validated DSL through `decode_dsl_with_table()` and `phrases.rs` eliminates LLM prose drift—guaranteeing repeatable tense, Oxford commas, Unicode symbols (`−78 °C`, `H₂O`, `CH₂Cl₂`, `3×`), lowercase prefix retention (`n-BuLi`, `sec-BuLi`, `tert-BuOK`), and spaced pH/endpoint clauses (`treat-2MHCl_until-"pH2"` → `treated with 2 M aq. HCl until pH 2`).
2. **Bounded Repair Loop (`encoder.rs`):** When `validate_dsl_with_chemistry()` catches errors, `build_correction_prompt()` formats numbered violations with fix hints so the calling transport can re-prompt the LLM (`<= 2` attempts). The library crate remains completely **transport-agnostic**—live HTTP calls live outside Rust in opt-in scripts.

---

## 6. Offline Testing & Evaluation

- **Zero API keys for CI & tests:** All `20` offline Rust tests (`9` `protocol_suite` + `11` `protocol_v55_suite`) and the `10/10` offline evaluation + adversarial fault/repair benchmarks (`cargo run --locked --bin chem-protocol-eval -- --verify-fixtures`) run 100% deterministically offline.
- **Opt-in live model evaluation:** `scripts/eval-live-llm.mjs --require-key` tests the untouched 767-line prompt, validator self-correction loop, and SI compiler against real LLM endpoints only when `XAI_API_KEY` is explicitly supplied.
