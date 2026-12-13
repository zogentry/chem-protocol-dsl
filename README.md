# chem-protocol-dsl

> **Part of a larger chemistry ELN project:** `chem-protocol-dsl` and its companion browser structure editor [`snapdraw`](https://github.com/zogentry/snapdraw) are two standalone open-source building blocks extracted from a larger chemistry ELN codebase. This `v1` release is intentionally scoped as a lightweight, hackable starting point—exposing the prompt, grammar, typed IR, deterministic validator, and SI compiler so any fresh LLM, agent, or developer can pick it up and build on it.

Unconstrained LLM extraction routinely emits syntactically valid JSON containing physically impossible chemistry—yields over 100%, mismatched masses vs. millimoles, contradictory equivalences, hallucinated CAS checksums, or unsealed reactions heated past their solvent's boiling point. `chem-protocol-dsl` pairs a strongly typed Intermediate Representation (`ProtocolIr`) and lossless canonical `.dsl` syntax with a deterministic stoichiometry/thermodynamics validator ("semantic Zod") and a deterministic ACS/JACS Supporting Information (SI) prose compiler.

## Use With Any Fresh LLM (Exposed Prompt)

Point any LLM or agent directly at **[`prompts/extract-protocol-dsl.md`](prompts/extract-protocol-dsl.md)** (or run `cargo run --bin chem-protocol-dsl -- prompt`). It gives the model the exact `.dsl` grammar, unit normalization rules, and faithfulness constraints so it emits machine-checkable chemistry procedures you can immediately `validate` and compile to SI prose (`si`).

## Architecture

```text
  Free-form bench notes / literature prose / LLM output
         │
         ├──► prompts/extract-protocol-dsl.md  (reusable LLM prompt + grammar)
         ├──► decode_freeform() / parse_dsl() / serde_json (Draft 2020-12 schema)
         ▼
    [ ProtocolIr ]  ──► Typed units (MassMg, VolumeMl, MolesMmol, TemperatureC, Percent)
         │
         ├──► validate_protocol() ──► 15 deterministic chemistry checks:
         │      • Mass / MW / mmol & volume × molarity reconciliation (<= 5% tol)
         │      • Relative equivalences against limiting substrate
         │      • Yield % in [0, 100] & isolated mass <= theoretical yield
         │      • CAS Registry Number modulo-10 checksum + formula MW audit
         │      • 44-solvent atmospheric boiling-point guard & @reagent ref integrity
         │
         ├──► FAIL ─► format_llm_feedback() ─► Critic repair loop (JSONPath + fix hint)
         └──► PASS ─► encode_dsl() / render_si_prose() / render_markdown() ─► SI prose & ELN table
```

## 30-Second Quickstart

All core tests, fixtures, and offline benchmarks run **100% offline with zero API keys**:

```bash
# Run offline unit, round-trip, and evaluation tests
cargo test --locked

# Print the reusable LLM prompt + DSL grammar guide for any fresh model/agent
cargo run --locked --bin chem-protocol-dsl -- prompt

# Run the offline comparison benchmark (Raw LLM vs. Structured JSON vs. DSL + Critic)
cargo run --locked --bin chem-protocol-eval -- --verify-fixtures

# Validate a canonical procedure DSL file (exits 0)
cargo run --locked --bin chem-protocol-dsl -- validate fixtures/suzuki_coupling.dsl

# Run the semantic critic against an intentionally flawed procedure (exits 1)
cargo run --locked --bin chem-protocol-dsl -- validate fixtures/invalid_over_yield.dsl

# Compile a validated .dsl or JSON IR into ACS/JACS Supporting Information (SI) prose
cargo run --locked --bin chem-protocol-dsl -- si fixtures/suzuki_coupling.dsl

# Decode prose or .dsl -> typed ProtocolIr JSON, encode JSON -> .dsl, or render Markdown
cargo run --locked --bin chem-protocol-dsl -- decode fixtures/suzuki_coupling.dsl
cargo run --locked --bin chem-protocol-dsl -- markdown fixtures/suzuki_coupling.dsl

# Export the Draft 2020-12 JSON Schema for structured LLM decoding
cargo run --locked --bin chem-protocol-dsl -- schema
```

## End-to-End Example: Messy Bench Notes → Canonical `.dsl` → SI Prose

**1. Messy bench-shorthand input (`fixtures/messy_bench_notes.json`):**

> `25mL rbf under N2: 4-Br-anisole 187mg (1mmol) + PhB(OH)2 146mg (1.2eq) + K2CO3 346mg (2.5eq) + 5mol% Pd(PPh3)4 (58mg) in 5mL dioxane. 80C 2h -> TLC done. cooled, aq NH4Cl, ext EA x3, Na2SO4, rotovap, flash col -> 166mg white solid (90%)`

**2. Validated Canonical `.dsl` (`encode`):**

```dsl
# Suzuki coupling of 4-bromoanisole with phenylboronic acid
@version 1.0.0
@vessel "25mL rbf"
@conditions temp=80C duration=120min atmosphere=nitrogen solvent=dioxane

@reagent Br-anisole name=4-bromoanisole role=starting equiv=1 mass=187mg mmol=1 limiting=true
@reagent PhB_OH_2 name="phenylboronic acid" role=reagent equiv=1.2 mass=146mg mmol=1.2
@reagent K2CO3 name="potassium carbonate" role=reagent equiv=2.5 mass=346mg mmol=2.5
@reagent Pd_PPh3_4 name=Pd(PPh3)4 role=catalyst equiv=0.05 mass=58mg mmol=0.05
@reagent dioxane name=dioxane role=solvent volume=5mL

[Setup]
charge :: "25mL rbf under N2"

[Reaction]
stir temp=80C duration=120min :: "TLC done"

[Workup]
cool temp=23C
quench :: "aq NH4Cl"
extract solvent=EA :: "EA x3"
dry :: "Na2SO4"
concentrate :: "rotovap"

[Purification]
purify :: "flash col"
isolate :: "166mg white solid (90%)"

@yield mass=166mg pct=90
```

**3. Compiled ACS / JACS Supporting Information (SI) Prose (`si` — 100% deterministic from validated IR):**

> **Suzuki coupling of 4-bromoanisole with phenylboronic acid.** A 25 mL round-bottom flask under a nitrogen atmosphere was charged with 4-bromoanisole (187 mg, 1 mmol, 1 equiv), phenylboronic acid (146 mg, 1.2 mmol, 1.2 equiv), potassium carbonate (346 mg, 2.5 mmol, 2.5 equiv), and Pd(PPh3)4 (58 mg, 0.05 mmol, 0.05 equiv) in 1,4-dioxane (5 mL). The resulting mixture was heated at 80 °C for 2 h until TLC indicated complete consumption of starting material. After cooling to room temperature, the reaction mixture was quenched with saturated aqueous NH4Cl, extracted with EtOAc (3×), dried over anhydrous Na2SO4, and concentrated under reduced pressure. Purification by flash column chromatography on silica gel afforded the title compound (166 mg, 90% yield) as a white solid.

*(Run `markdown` instead if you want a notebook stoichiometry table + numbered `Setup` / `Reaction` / `Workup` / `Purification` checklist.)*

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
