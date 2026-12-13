![behavior-neutral](https://img.shields.io/badge/PR-behavior--neutral-2ea043?style=flat-square)
<!-- Keep ONLY the applicable badge(s) and follow .agents/skills/pr-template/SKILL.md (<= 500 visible words):
![behavior-changing](https://img.shields.io/badge/PR-behavior--changing-d29922?style=flat-square)
![scientific-correctness](https://img.shields.io/badge/PR-scientific--correctness-1f6feb?style=flat-square)
-->

> [!NOTE]
> **Ready for review: <headline summary, <= 20 words>.**
> - **Key outcome:** <one-line win or invariant, <= 22 words>.
> - **Scope / safety:** <compatibility or trade-off note, <= 22 words>.

## Changes
<1-2 sentence plain-English summary of what problem this solves.>

1. **<Change title>** (`<module-or-area>`, `<N>f`, `<behavior-neutral|behavior-changing>`):
   <2-3 short sentences explaining what was happening before and why.>
   - *Fix / Change:* <1 concise sentence describing what changes and what invariant stays guarded.>

<!-- Commit PNG proof in docs/figures/<name>.png and pin with the full 40-char commit SHA:
<img src="https://github.com/zogentry/chem-protocol-dsl/blob/<full-40-char-sha>/docs/figures/<name>.png?raw=true" width="760" alt="<description>" />
-->

## Hypothesis
- **Claim:** <falsifiable statement of what changes and what stays unchanged>.
- **Pass / falsification criterion:** <offline cargo test, eval fixture, and CI gates that confirm it>.

## How this was tested
- **Expectation:** <bit-identical | expected behavior change, <= 18 words>.

| Arm | Target (`sha`) | Run | Result |
|---|---|---|---|
| Baseline | `<base-sha>` (`main`) | Prior `CI` | <baseline behavior> |
| Treatment | `<head-sha>` (`<branch>`) | Local + `CI` | <verified outcome> |

<details>
<summary>Stats & checks</summary>

- **Checks:** `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --locked`, `cargo run --locked --bin chem-protocol-eval -- --verify-fixtures`.

</details>

## Scope & safety
- **Touch footprint:** <M> files (`+X/-Y`). <Why these edits belong in one PR.>
- **Why tests prove safety:** <How offline tests, adversarial eval fixtures, and CI confirm behavior.>
