# chem-protocol-dsl

> **Part of a larger chemistry ELN project:** `chem-protocol-dsl` (`v1.0.0`) and its companion browser structure editor [`snapdraw`](https://github.com/zogentry/snapdraw) are standalone open-source building blocks extracted from a larger chemistry ELN codebase.
>
> **PRs & chemistry suggestions welcome:** Synthetic chemistry is huge—if you hit any **unsupported chemistry** (e.g., flow, electrochemistry, glovebox/Schlenk setups, bioconjugation, specialized purifications), missing solvent/hazard checks, or have phrasing recommendations, please open an issue or PR! See [CONTRIBUTING.md](CONTRIBUTING.md).

## Why `chem-protocol-dsl`?

- **~3×–4.5× lower LLM & agent token cost than JSON:** Asking an agent or LLM to emit verbose nested JSON for every step burns 3–4× more output tokens and drives up latency and repair costs. Across the worked examples below, compact Protocol DSL v5.5 uses **`1,522 B` vs. `4,538 B` minified (`2.98×`) / `6,859 B` pretty (`4.51×`) `ProtocolIr` JSON**—so models emit terse symbolic tokens cheaply, and Rust lifts validated protocols into typed `ProtocolIr` or JSON *locally at zero token cost* only when downstream code needs it.
- **A pragmatic working bridge—it doesn't have to be perfect to work:** Asking an LLM to write academic prose directly from messy chat transcripts or half-remembered lab scribbles leads to dropped quantities, inconsistent tense, and missed hazards. Compiling through a compact working grammar forces missing parameters into the open and generates deterministic, uniform prose every time.
- **Save hours formatting hasty lab notes:** Bench notes written mid-experiment are full of fragments (`rbf`, `rt`, `o/n`, `pH 2`, `3x`), mixed units, and implicit temperatures. Encoding notes into DSL tokens turns them straight into consistent ACS/JACS Supporting Information (SI) prose without repetitive manual editing.
- **Level the playing field for non-native English chemists:** By capturing wet-lab operations in terse symbolic tokens rather than asking an LLM to freestyle academic prose, authors writing in any first language get idiomatic English SI paragraphs with exact numerical fidelity.
- **Tokenize fine wet-lab setup details:** Standard JSON schemas drop practical bench details. Protocol DSL v5.5 explicitly tokenizes glassware and air-free setup (`~rbf-100ml_(n2)`, `long-quartz-tube`, `schlenk|fpt-3`, `(parr)|H2-50psi-80C`), simultaneous (`+`) vs. sequential (`|`) phase algebra, stock-solution additions (`[R2-THF-2.0M]_dropwise15_stir30`), photochem and gas endpoints (`hv-400nm_sparge-O2_stir60`, `sparge-O3_until-"persistent blue color"`), pH/azeotrope workups (`treat-2MHCl_until-"pH2"`, `conc-azeotrope-toluene-40C-x3`), and buffered eluents (`[hex-0.5%NEt3]/EtOAc-10%`, `[MeCN-0.1%TFA]/[H2O-0.1%TFA]-10to90%`).
- **Flag nonsensical and unsafe chemistry ("semantic critic"):** Unconstrained LLMs happily emit syntactically valid text with dangerous or impossible instructions—boiling CH₂Cl₂ at 80 °C unsealed, >100% yields, contradictory equivalents, duplicate reagent keys, or zero/negative additions. Deterministic checks catch bad stoichiometry, unit mistakes, and physical hazards so an LLM can question or repair the procedure before execution.

## Use With Any Fresh LLM (Exposed Protocol DSL v5.5 Prompt)

Point any LLM or agent directly at **[`prompts/extract-protocol-dsl.md`](prompts/extract-protocol-dsl.md)** (or raw **[`prompts/protocol-dsl-v5.5.txt`](prompts/protocol-dsl-v5.5.txt)** via `cargo run --bin chem-protocol-dsl -- prompt`). It includes the complete **767-line Protocol DSL v5.5** specification:

- **Formal BNF grammar + 31 core rules + 13 worked examples + 24-item self-check checklist**
- **Photochemistry & specialized glassware:** `hv-blue`, `hv-green`, `hv-365nm`, `hv-400nm_sparge-O2_stir60` (concurrent singlet $\text{O}_2$ sparge), stackable descriptors (`long-quartz-tube`, `~rbf-250ml-/water/_(n2)`), freeze-pump-thaw (`fpt-3`), gas balloons (`H2-balloon`), Parr/bomb/autoclave high-pressure (`H2-50psi-80C`), and microwave (`_microwave150_stir30`)
- **Simultaneous (`+`) vs. sequential (`|`) phase algebra**, temperature inheritance (`cool-to--78` vs `_temp0`), stock solutions (`[R2-THF-2.0M]_dropwise15_stir30`), telescoped multi-step `REACTION_`/`WORKUP_` blocks, azeotropic drying (`conc-azeotrope-toluene-40C-x3`), eluent additives (`[hex-0.5%NEt3]/EtOAc-10%`), pH endpoints (`_until-"pH2"`), and vacuum distillation (`distill-vacuum-bp78-80`)
- **Validator self-correction prompt** ([`prompts/correction-prompt.txt`](prompts/correction-prompt.txt) / `chem-protocol-dsl correction-prompt`)

## Architecture

See [DESIGN.md](DESIGN.md) for the compiler pipeline, dual-IR design, and semantic-critic philosophy.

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
XAI_API_KEY=... node scripts/eval-live-llm.mjs --show-dsl --emit-si --require-key
```

## Examples: Hasty Wet-Lab Notes → Tokenized DSL → Publication SI Prose

### 1. Cryogenic Photochemistry with Concurrent $\text{O}_2$ Sparge (`photochem_singlet_o2`)

**Hasty bench note (`fixtures/protocol_v55_bench_notes.json`):**

> `Dissolved 2,3-dimethyl-2-butene (252 mg, 3.00 mmol, 1.00 equiv) and Rose Bengal (30 mg, 0.03 mmol, 0.01 equiv) in hexanes (15 mL, 0.2 M) inside a long quartz tube fitted with a rubber septum. Sparged with N2, cooled to -78 C, then irradiated with a 400 nm LED while sparging with O2 for 1 h (monitored by TLC). Loaded the crude reaction mixture directly onto a silica gel column and eluted with 10-25% Et2O/hexanes to give the allylic hydroperoxide (278 mg, 80%) as a white foam.`

**Tokenized Protocol DSL v5.5 (1-shot live LLM output, validated):**

```text
REAGENTS:
PRODUCT = allylic hydroperoxide
R1 = 2,3-dimethyl-2-butene (252 mg, 3.00 mmol, 1.00 equiv)
R2 = Rose Bengal (30 mg, 0.03 mmol, 0.01 equiv)
solv1 = hexanes (15 mL, 0.2 M)

SETUP_long-quartz-tube|rubber-septum|sparge-n2|=TLC;
REACTION_solv1+R1+R2_roomtemp | cool-to--78 | hv-400nm_sparge-O2_stir60;
WORKUP_none;
PURIFICATION_load-direct|Et2O/hex-10to25%|product-white-foam
```

**Compiled ACS / JACS SI Prose (`si`):**

> To a long quartz test tube equipped with a stir bar and a rubber septum was added 2,3-dimethyl-2-butene (252 mg, 3.00 mmol, 1.00 Eq.) followed by hexanes (15 mL, 0.2 M). Rose Bengal (30 mg, 0.03 mmol, 0.01 Eq.) was added at room temperature. The solution was sparged with N₂. The reaction mixture was cooled to −78 °C. The reaction mixture was irradiated with 400 nm light while sparging with O₂ for 1 h. The crude mixture was loaded directly onto a silica gel column and eluted with 10–25% Et₂O/hexanes affording allylic hydroperoxide as a white foam.

### 2. Low-Temperature Ozonolysis with Endpoint Token & Azeotrope (`ozonolysis_thiourea_azeotrope`)

**Hasty bench note (`fixtures/protocol_v55_bench_notes.json`):**

> `1-Decene (1.40 g, 10.0 mmol, 1.00 equiv) in 4:1 DCM/MeOH (50 mL, 0.2 M) was cooled to -78 C and sparged with O3 until a persistent blue color appeared (monitored by TLC), then sparged with N2 to purge excess ozone. Treated with thiourea (913 mg, 12.0 mmol, 1.20 equiv) and sonicated for 15 min, filtered, then concentrated and azeotroped with toluene at 40 C (3x). Flash silica chromatography (5-15% EtOAc/hexanes) afforded nonanal (1.15 g, 81%) as a colorless oil.`

**Tokenized Protocol DSL v5.5 (1-shot live LLM output, validated):**

```text
REAGENTS:
PRODUCT = nonanal
R1 = 1-Decene (1.40 g, 10.0 mmol, 1.00 equiv)
R2 = thiourea (913 mg, 12.0 mmol, 1.20 equiv)
solv1 = DCM
solv2 = MeOH

SETUP_vessel|sparge-O3|=TLC;
REACTION_solv1/solv2+R1_cool-to--78 | sparge-O3_until-"persistent blue color" | sparge-n2 | R2 | treat-thiourea_sonicate15;
WORKUP_filter|conc-azeotrope-toluene-40C-x3;
PURIFICATION_flash-normal|EtOAc/hex-5to15%|product-colorless-oil
```

**Compiled ACS / JACS SI Prose (`si`):**

> To a flask equipped with a stir bar was added 1-Decene (1.40 g, 10.00 mmol, 1.00 Eq.) followed by CH₂Cl₂/MeOH. The solution was sparged with O₃. The reaction mixture was sparged with O₃ until persistent blue color. The reaction mixture was sparged with N₂. Thiourea (913 mg, 12.00 mmol, 1.20 Eq.) was added. The mixture was treated with thiourea and sonicated for 15 min. The mixture was filtered. The mixture was concentrated and azeotroped with toluene at 40 °C (3×). Purification was accomplished by silica gel flash column chromatography (5–15% EtOAc/hexanes) affording nonanal as a colorless oil.

### 3. Telescoped Two-Step Suzuki + Hydrolysis with pH Endpoint (`telescoped_suzuki_hydrolysis`)

**Hasty bench note (`fixtures/protocol_v55_bench_notes.json`):**

> `Step 1: Ethyl 4-bromobenzoate (2.29 g, 10.0 mmol, 1.00 equiv), phenylboronic acid (1.46 g, 12.0 mmol, 1.20 equiv), Pd(dppf)Cl2 (366 mg, 0.50 mmol, 0.05 equiv), and K2CO3 (2.76 g, 20.0 mmol, 2.00 equiv) in 4:1 dioxane/H2O (50 mL, 0.2 M) under N2 were degassed by 3 freeze-pump-thaw cycles and heated at 80 C overnight (TLC). Diluted with water, extracted with EtOAc (3x), washed with brine, dried over Na2SO4, filtered, and concentrated. Step 2: Dissolved the crude material in THF (40 mL) at rt, added LiOH.H2O (1.26 g, 30.0 mmol, 3.00 equiv), stirred 4 h, cooled to 0 C, acidified with 2 M HCl until pH 2, extracted with EtOAc (3x), washed with brine, dried over Na2SO4, filtered, and concentrated. Reverse-phase flash chromatography (10-90% MeCN with 0.1% TFA / H2O with 0.1% TFA) afforded [1,1'-biphenyl]-4-carboxylic acid (1.74 g, 88%) as a white solid.`

**Tokenized Protocol DSL v5.5 (1-shot live LLM output, validated):**

```text
REAGENTS:
PRODUCT = [1,1'-biphenyl]-4-carboxylic acid
R1 = Ethyl 4-bromobenzoate (2.29 g, 10.0 mmol, 1.00 equiv)
R2 = phenylboronic acid (1.46 g, 12.0 mmol, 1.20 equiv)
R3 = Pd(dppf)Cl2 (366 mg, 0.50 mmol, 0.05 equiv)
R4 = K2CO3 (2.76 g, 20.0 mmol, 2.00 equiv)
R5 = LiOH.H2O (1.26 g, 30.0 mmol, 3.00 equiv)
solv1 = 4:1 dioxane/H2O (50 mL, 0.2 M)
solv2 = THF (40 mL)

SETUP_schlenk|fpt-3|=TLC;
REACTION_solv1+R1+R2+R3+R4_temp80_overnight;
WORKUP_dilute-water|extract-EtOAc-x3|wash-brine|dry-Na2SO4|filter|conc;
REACTION_crude+solv2_roomtemp | R5_stir4hr | cool-to-0 | treat-2MHCl_until-"pH2";
WORKUP_extract-EtOAc-x3|wash-brine|dry-Na2SO4|filter|conc;
PURIFICATION_flash-reverse|[MeCN-0.1%TFA]/[H2O-0.1%TFA]-10to90%|product-white-solid
```

**Compiled ACS / JACS SI Prose (`si`):**

> To a Schlenk flask equipped with a stir bar was added Ethyl 4-bromobenzoate (2.29 g, 10.00 mmol, 1.00 Eq.) followed by 4:1 dioxane/H2O (50 mL, 0.2 M). Phenylboronic acid (1.46 g, 12.00 mmol, 1.20 Eq.), Pd(dppf)Cl2 (366 mg, 0.50 mmol, 0.05 Eq.), and K2CO3 (2.76 g, 20.00 mmol, 2.00 Eq.) were added at 80 °C. The solution was degassed by 3 freeze-pump-thaw cycles. The reaction mixture was stirred overnight. The mixture was diluted with H₂O. The reaction mixture was extracted with EtOAc (3×). The mixture was washed with brine. The combined organic layers were dried over Na₂SO₄, filtered, and concentrated.
>
> The crude material was dissolved in THF (40 mL) at room temperature. LiOH.H2O (1.26 g, 30.00 mmol, 3.00 Eq.) was added. The reaction mixture was stirred for 4 h. The reaction mixture was cooled to 0 °C. The mixture was treated with 2 M aq. HCl until pH 2. The reaction mixture was extracted with EtOAc (3×). The mixture was washed with brine. The combined organic layers were dried over Na₂SO₄, filtered, and concentrated. Purification was accomplished by reverse-phase flash chromatography (10–90% MeCN with 0.1% TFA/H₂O with 0.1% TFA) affording [1,1'-biphenyl]-4-carboxylic acid as a white solid.

*(Run `decode` to bridge Protocol DSL v5.5 into typed `ProtocolIr` JSON, or `markdown` for a notebook stoichiometry table.)*

### Flexible Reagent Input & Safety Checks

The `REAGENTS:` block and reagent-table encoder (`ReagentTableEntry`) are intentionally **lenient on formatting** so messy chat tables, CSV/Markdown columns, omitted masses/equivalents (`R1 = anhydrous CeCl3`), or mixed concentration annotations (`2.5 M in hexanes`, `1.2 eq.`) compile without fighting punctuation—while the deterministic validator still fails fast on structural and physical nonsense:

- **Table & header sanity:** catches duplicate reagent keys (`R1` declared twice) and zero or negative quantities (`0 mg`, `-0.5 mmol`).
- **Chemical & thermal safety:** flags unsealed reactions heated above atmospheric solvent boiling points (44 common lab solvents), >100% yields, yield mass exceeding limiting reagent theoretical yield, invalid CAS checksums, and declared-equivalent mismatches so an LLM can warn or repair unsafe steps automatically.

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

Adding a single deterministic Rust critic turn lets a fast non-reasoning model match frontier reasoning accuracy on messy bench shorthand, exotic wet-lab tokenization, and impossible-condition rejection:

| Model / Mode | Exotic Wet-Lab Bench (`protocol_v55_bench_notes.json`) | Clean Prose (`procedures.json`) | Messy Bench (`messy_bench_notes.json`) |
| --- | :---: | :---: | :---: |
| **`grok-4.20-0309-non-reasoning` + Protocol DSL v5.5 Prompt & SI Compiler** | **`7/7` 1-shot (`100%`)** | — | — |
| `grok-4.20-0309-non-reasoning` (1-shot JSON Schema) | — | `8/10` (80%) | `2/4` (50%) |
| **`grok-4.20-0309-non-reasoning` + Rust Critic Loop (1 turn)** | — | **`10/10` (100%)** | **`4/4` (100%)** |
| `grok-4.7` (1-shot JSON Schema) | — | `10/10` (100%) | `4/4` (100%) |

## Evaluation Corpus & Optional Live LLM Eval

All public synthetic fixtures live under [`fixtures/`](fixtures):
- `fixtures/protocol_v55_bench_notes.json`: 7 exotic wet-lab bench procedures (cryogenic photochemistry, ozonolysis + thiourea sonication, quench/azeotrope, Parr hydrogenation, telescoped Suzuki/hydrolysis, microwave coupling, NaH + vacuum distillation).
- `fixtures/procedures.json`: 10 verified synthetic literature transformations.
- `fixtures/messy_bench_notes.json`: 4 messy bench-shorthand lab notes + 1 physically impossible bench error.
- `fixtures/adversarial_llm_outputs.json`: 10 curated LLM chemical hallucinations with paired critic repairs.
- `fixtures/raw_llm_baseline.json`: 10 paired unconstrained raw outputs and schema-only unvalidated JSON outputs.

To run the optional live LLM harness against xAI (Grok) or any OpenAI-compatible endpoint:

```bash
# Protocol DSL v5.5 + validator self-correction + SI compiler (default mode; defaults to xAI)
XAI_API_KEY=... node scripts/eval-live-llm.mjs --show-dsl --emit-si --require-key

# ProtocolIr JSON Schema mode (clean literature prose or --messy bench shorthand)
XAI_API_KEY=... node scripts/eval-live-llm.mjs --json-ir --require-key
XAI_API_KEY=... LLM_MODEL=grok-4.7 node scripts/eval-live-llm.mjs --json-ir --messy --require-key

# OpenAI or custom compatible base URL
LLM_API_KEY=... LLM_BASE_URL=https://api.openai.com/v1 LLM_MODEL=gpt-4o-mini \
  node scripts/eval-live-llm.mjs --show-dsl --emit-si --require-key
```

## Agent & Library API Reference

Agents and downstream tools should keep LLM outputs in **compact Protocol DSL v5.5** (not JSON) to cut output token cost by ~3–4.5×, then call the deterministic CLI or Rust library locally for validation, repair prompts, SI prose compilation, or local JSON IR conversion.

### CLI Subcommands (`chem-protocol-dsl`)

| Subcommand | Input / Flags | Output & Exit Code |
| --- | --- | --- |
| `prompt` | — | Prints the verbatim 767-line Protocol DSL v5.5 system prompt (`stdout`, exit `0`). |
| `correction-prompt` | — | Prints the validator self-correction prompt (`stdout`, exit `0`). |
| `validate <file>` | `.dsl` or `.json`, optional `--json` | Runs grammar + chemistry critic; exits `0` when valid, `1` with fix hints when invalid (`2` on usage error). |
| `si <file>` | Protocol DSL v5.5, canonical `.dsl`, or `ProtocolIr` `.json` | Compiles deterministic ACS/JACS SI prose (`stdout`, exit `0`). |
| `decode <file>` | Protocol DSL v5.5, `.dsl`, or raw prose `.txt` | Lifts locally into typed `ProtocolIr` JSON at zero token cost (`stdout`, exit `0`). |
| `markdown <file>` | `.dsl` or `.json` | Renders notebook-ready Markdown stoichiometry table & steps (`stdout`, exit `0`). |
| `encode <ir.json>` | `ProtocolIr` JSON | Encodes typed JSON IR to canonical `@version` `.dsl` (`stdout`, exit `0`). |
| `schema` | — | Emits the Draft 2020-12 JSON Schema for `ProtocolIr` (`stdout`, exit `0`). |

### Minimal Rust Crate Integration (`chem_protocol_dsl`)

```rust
use chem_protocol_dsl::{
    build_correction_prompt, clean_dsl_response, decode_dsl_with_table,
    validate_dsl_with_chemistry, DecoderOptions, DSL_SYSTEM_PROMPT_V55,
};

// 1. Send DSL_SYSTEM_PROMPT_V55 + raw bench notes to your LLM (compact DSL output, not JSON).
let dsl = clean_dsl_response(raw_llm_output);

// 2. Validate grammar, reagent headers, boiling points, stoichiometry, and yield bounds offline.
let report = validate_dsl_with_chemistry(&dsl)?;
if !report.valid {
    // Feed structured fix hints back to the LLM (bounded <= 2 repair turns).
    let repair_prompt = build_correction_prompt(&dsl, &report.issues);
    // ...call transport with repair_prompt...
}

// 3. Deterministically compile validated DSL into publication-grade SI prose.
let si_prose = decode_dsl_with_table(&dsl, &[], &DecoderOptions::default())?;
```

*(For transport-agnostic orchestration with built-in retry bounds, see `encode_protocol()` and `auto_format_protocol()` in [`src/protocol_dsl/encoder.rs`](src/protocol_dsl/encoder.rs); for local JSON/IR conversion, call `compact_dsl_to_protocol_ir(&parse_compact_dsl(&dsl))`.)*

## Contributing

**All are welcome to open issues or pull requests!** If you run into **unsupported chemistry** (new glassware, air-free setups, flow/electrochemistry, bioconjugation, specialized purifications), missing solvent boiling points, new hazard checks, or phrasing improvements, see [CONTRIBUTING.md](CONTRIBUTING.md).

Contributors and coding agents should also read [AGENTS.md](AGENTS.md) and [DESIGN.md](DESIGN.md) for architecture invariants, PR conventions ([`.agents/skills/`](.agents/skills)), and offline verification steps (`git config core.hooksPath .githooks` enables the optional local pre-commit check).

## License

[MIT](LICENSE)

