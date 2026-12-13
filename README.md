# chem-protocol-dsl

> **Part of a larger chemistry ELN project:** `chem-protocol-dsl` and its companion browser structure editor [`snapdraw`](https://github.com/zogentry/snapdraw) are two standalone open-source building blocks extracted from a larger chemistry ELN codebase. This `v1` release is intentionally scoped as a lightweight, hackable starting point—exposing the prompt, grammar, typed IR, deterministic validator, and SI compiler so any fresh LLM, agent, or developer can pick it up and build on it.

Unconstrained LLM extraction routinely emits syntactically valid JSON containing physically impossible chemistry—yields over 100%, mismatched masses vs. millimoles, contradictory equivalences, hallucinated CAS checksums, or unsealed reactions heated past their solvent's boiling point. `chem-protocol-dsl` pairs a strongly typed Intermediate Representation (`ProtocolIr`) and lossless canonical `.dsl` syntax with a deterministic stoichiometry/thermodynamics validator ("semantic Zod") and a deterministic ACS/JACS Supporting Information (SI) prose compiler.

## Use With Any Fresh LLM (Exposed Protocol DSL v5.5 Prompt)

Point any LLM or agent directly at **[`prompts/extract-protocol-dsl.md`](prompts/extract-protocol-dsl.md)** (or raw **[`prompts/protocol-dsl-v5.5.txt`](prompts/protocol-dsl-v5.5.txt)** via `cargo run --bin chem-protocol-dsl -- prompt`). It includes the complete **767-line Protocol DSL v5.5** specification:

- **Formal BNF grammar + 31 core rules + 13 worked examples + 24-item self-check checklist**
- **Photochemistry & specialized glassware:** `hv-blue`, `hv-green`, `hv-365nm`, `hv-400nm_sparge-O2_stir60` (concurrent singlet $\text{O}_2$ sparge), stackable descriptors (`long-quartz-tube`, `~rbf-250ml-/water/_(n2)`), freeze-pump-thaw (`fpt-3`), gas balloons (`H2-balloon`), Parr/bomb/autoclave high-pressure (`H2-50psi-80C`), and microwave (`_microwave150_stir30`)
- **Simultaneous (`+`) vs. sequential (`|`) phase algebra**, temperature inheritance (`cool-to--78` vs `_temp0`), stock solutions (`[R2-THF-2.0M]_dropwise15_stir30`), telescoped multi-step `REACTION_`/`WORKUP_` blocks, azeotropic drying (`conc-azeotrope-toluene-40C-x3`), eluent additives (`[hex-0.5%NEt3]/EtOAc-10%`), pH endpoints (`_until-"pH2"`), and vacuum distillation (`distill-vacuum-bp78-80`)
- **Validator self-correction prompt** ([`prompts/correction-prompt.txt`](prompts/correction-prompt.txt) / `chem-protocol-dsl correction-prompt`)

## Architecture

```text
  Free-form bench notes / literature prose / LLM output
         │
         ├──► prompts/protocol-dsl-v5.5.txt      (767-line Protocol DSL v5.5 LLM prompt)
         ├──► protocol_dsl::parse_dsl()          (REAGENTS: / SETUP_ / REACTION_ / WORKUP_ / PURIFICATION_)
         ├──► protocol_dsl::validate_dsl_with_chemistry()
         │      • Full v5.5 grammar, vessel, photochem, stock-solution, workup & purification checks
         │      • Bridges to ProtocolIr for 44-solvent boiling-point, yield & stoichiometry checks
         │
         ├──► FAIL ─► build_correction_prompt() ─► LLM self-correction loop (up to 2 passes)
         └──► PASS ─► protocol_dsl::decode_dsl_with_table() ─► Thesis/SI-calibrated ACS/JACS prose
                                                               (phase detection, T2 stock-solution merging,
                                                                Oxford comma, Unicode subscripts & minus signs)
```

*(The crate also includes the typed `ProtocolIr` Draft 2020-12 JSON Schema, `@version` canonical `.dsl`, 15 deterministic stoichiometry/CAS/thermodynamic checks, and offline eval harness.)*

## 30-Second Quickstart

All core tests, fixtures, and offline benchmarks run **100% offline with zero API keys**:

```bash
# Run all offline Rust unit, Protocol DSL v5.5, round-trip, and evaluation tests
cargo test --locked

# Print the full 767-line Protocol DSL v5.5 system prompt for any fresh LLM or agent
cargo run --locked --bin chem-protocol-dsl -- prompt

# Print the validator self-correction prompt
cargo run --locked --bin chem-protocol-dsl -- correction-prompt

# Validate a Protocol DSL v5.5 or canonical .dsl / JSON IR file (exits 0 on valid, 1 on errors)
cargo run --locked --bin chem-protocol-dsl -- validate fixtures/suzuki_coupling.dsl

# Run the semantic critic against an intentionally flawed procedure (exits 1)
cargo run --locked --bin chem-protocol-dsl -- validate fixtures/invalid_over_yield.dsl

# Compile a validated Protocol DSL v5.5 or ProtocolIr file into ACS/JACS SI prose
cargo run --locked --bin chem-protocol-dsl -- si fixtures/suzuki_coupling.dsl

# Run the offline comparison benchmark (Raw LLM vs. Structured JSON vs. DSL + Critic)
cargo run --locked --bin chem-protocol-eval -- --verify-fixtures

# Opt-in live LLM evaluation (Protocol DSL v5.5 + validator self-correction + SI compiler)
XAI_API_KEY=... node scripts/eval-live-llm.mjs --show-dsl --emit-si
```

## End-to-End Example: Photochemistry Bench Notes → Protocol DSL v5.5 → SI Prose

**1. Bench notes (`fixtures/protocol_v55_bench_notes.json`):**

> `Dissolved 2,3-dimethyl-2-butene (252 mg, 3.0 mmol, 1.00 equiv) and Rose Bengal (30 mg, 0.03 mmol, 0.01 equiv) in hexanes (15 mL, 0.2 M) inside a long quartz tube fitted with a rubber septum. Sparged with N2, cooled to -78 C, then irradiated with a 400 nm LED while sparging with O2 for 1 h (monitored by TLC). Loaded the crude reaction mixture directly onto a silica gel column and eluted with 10-25% Et2O/hexanes to give the allylic hydroperoxide (278 mg, 80%) as a white foam.`

**2. Validated Protocol DSL v5.5 (`validate`):**

```text
REAGENTS:
PRODUCT = allylic hydroperoxide (278 mg, 80%)
R1 = 2,3-dimethyl-2-butene (252 mg, 3.0 mmol, 1.00 equiv)
R2 = Rose Bengal (30 mg, 0.03 mmol, 0.01 equiv)
solv1 = hexanes (15 mL, 0.2 M)

SETUP_long-quartz-tube|rubber-septum|sparge-n2|=TLC;
REACTION_solv1+R1+R2_roomtemp | cool-to--78 | hv-400nm_sparge-O2_stir60;
WORKUP_none;
PURIFICATION_load-direct|Et2O/hex-10to25%|product-white-foam
```

**3. Compiled ACS / JACS Supporting Information (SI) Prose (`si` — 100% deterministic Rust compiler):**

> To a long quartz test tube equipped with a stir bar and a rubber septum was added 2,3-dimethyl-2-butene (252 mg, 3.00 mmol, 1.00 Eq.) followed by hexanes (15 mL, 0.2 M). Rose Bengal (30 mg, 0.03 mmol, 0.01 Eq.) was added at room temperature. The solution was sparged with N₂. The reaction mixture was cooled to −78 °C. The reaction mixture was irradiated with 400 nm light while sparging with O₂ for 1 h. The crude mixture was loaded directly onto a silica gel column and eluted with 10–25% Et₂O/hexanes affording allylic hydroperoxide (278 mg, 80% yield) as a white foam.

*(Run `decode` to bridge Protocol DSL v5.5 into typed `ProtocolIr` JSON, or `markdown` for a notebook stoichiometry table.)*

## Semantic Critic Output (`validate --json` / `format_llm_feedback`)

**Flawed input (`fixtures/invalid_over_yield.dsl` snippet):**

```dsl
@conditions temp=80C atmosphere=air solvent=dcm
@reagent R1 name="4-Bromoanisole" role=starting cas=104-92-9 mw=187.036 mass=187mg mmol=1 limiting=true
@reagent R2 name="Phenylboronic acid" role=reagent cas=98-80-6 mw=121.93 equiv=1.2 mass=243.9mg mmol=2
...
isolate @P1 @MISSING
@yield product=P1 mass=210mg pct=114
```

**Deterministic Validator Output:**

```text
INVALID (7 error(s), 0 warning(s)) — fix every issue below and re-emit ProtocolIr:
1. [SolventBoilingPointExceeded] conditions.temperature_c: Reaction temperature 80 °C exceeds dcm atmospheric boiling point (40 °C) without sealed=true. -> Fix: Lower temperature to <= 40 °C, switch solvent, or set sealed=true for pressurized vessel.
2. [InvalidCasChecksum] reagents[0].cas: CAS number '104-92-9' for '4-Bromoanisole' failed checksum validation. -> Fix: Correct or remove the hallucinated/typoed CAS Registry Number.
3. [EquivalenceMismatch] reagents[1].equivalents: Reagent 'R2' has 2 mmol (2 equiv relative to 1 mmol of 'R1'), contradicting claimed equiv=1.2. -> Fix: Update equivalents to 2 or mmol to 1.2.
4. [SolventBoilingPointExceeded] steps[0].temperature_c: Step 1 heats dcm to 80 °C above atmospheric bp (40 °C) without sealed=true. -> Fix: Lower step temperature to <= 40 °C or set sealed=true.
5. [UnknownReagentReference] steps[1].refs: Step 2 references unknown reagent '@MISSING'. -> Fix: Declare '@reagent MISSING ...' or fix reference ID.
6. [YieldOutOfRange] isolated_yield.isolated_pct: Isolated yield 114% is physically invalid (must be 0..=100%). -> Fix: Recalculate isolated mass divided by theoretical yield mass.
7. [YieldMassExceedsTheoretical] isolated_yield.isolated_mg: Isolated mass 210 mg exceeds 100% theoretical yield (184.238 mg based on 1 mmol limiting reagent and product MW 184.238). -> Fix: Check isolated mass (<= 184.238 mg), solvent entrapment, or limiting mmol.
```

## Benchmarks

### Offline Deterministic Corpus (`cargo run --bin chem-protocol-eval -- --verify-fixtures`)

| Pipeline | Schema Valid | Chemistry Valid | Round-Trip Lossless |
| --- | :---: | :---: | :---: |
| Raw unconstrained LLM prose (`fixtures/raw_llm_baseline.json`) | `2/10` (20%) | `2/10` (20%) | `2/10` |
| Structured JSON only (no chemistry critic) | `10/10` (100%) | `4/10` (40%) | `10/10` |
| **Canonical DSL + Deterministic Critic** | **`10/10` (100%)** | **`10/10` (100%)** | **`10/10`** |

- Adversarial hallucination detection (`fixtures/adversarial_llm_outputs.json`): **`10/10` (100%)**
- Critic-guided repair pass rate: **`10/10` (100%)**

### Live LLM Evaluation (`scripts/eval-live-llm.mjs`)

Adding a single deterministic Rust critic turn lets a fast non-reasoning model match frontier reasoning accuracy on both literature prose and messy bench shorthand—while deterministically catching impossible bench errors (such as unsealed DCM heated to 85 °C):

| Model / Mode | Clean Prose (`procedures.json`) | Messy Bench Notes (`messy_bench_notes.json`) | Impossible Error Caught |
| --- | :---: | :---: | :---: |
| `grok-4.20-0309-non-reasoning` (1-shot JSON Schema) | `8/10` (80%) | `2/4` (50%) | `1/1` |
| **`grok-4.20-0309-non-reasoning` + Rust Critic Loop (1 turn)** | **`10/10` (100%)** | **`4/4` (100%)** | **`1/1`** |
| `grok-4.7` (1-shot JSON Schema) | `10/10` (100%) | `4/4` (100%) | `1/1` |

## Evaluation Corpus & Optional Live LLM Eval

All public synthetic fixtures live under [`fixtures/`](fixtures):
- `fixtures/procedures.json`: 10 verified synthetic literature transformations.
- `fixtures/messy_bench_notes.json`: 4 messy bench-shorthand lab notes + 1 physically impossible bench error.
- `fixtures/adversarial_llm_outputs.json`: 10 curated LLM chemical hallucinations with paired critic repairs.
- `fixtures/raw_llm_baseline.json`: 10 paired unconstrained raw outputs and schema-only unvalidated JSON outputs.

To run the optional live LLM harness against xAI (Grok) or any OpenAI-compatible endpoint:

```bash
# xAI (auto-defaults to https://api.x.ai/v1 + grok-4.20-0309-non-reasoning)
XAI_API_KEY=... node scripts/eval-live-llm.mjs --require-key
XAI_API_KEY=... LLM_MODEL=grok-4.7 node scripts/eval-live-llm.mjs --messy --require-key

# OpenAI or custom compatible base URL
LLM_API_KEY=... LLM_BASE_URL=https://api.openai.com/v1 LLM_MODEL=gpt-4o-mini \
  node scripts/eval-live-llm.mjs --require-key
```

## License

[MIT](LICENSE)
