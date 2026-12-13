---
name: pr-template
description: PR classification (behavior-neutral, behavior-changing, scientific-correctness), compact <= 500 visible word template with plain-English ## Changes, PNG visual proof rules, and GitHub Actions CI table.
---
# PR Template & Classification Guide

Categorize every PR before writing code or pushing:

1. **`behavior-neutral`**: refactors, formatting, documentation, or test additions that preserve parser, validator, and SI output.
2. **`behavior-changing`**: grammar extensions, parser/decoder fixes, or evaluation changes; keep each behavior change scoped so CI proves its effect independently.
3. **`scientific-correctness`**: optional co-label with (1) or (2) when tightening chemical plausibility, CAS/equivalent checks, or safety diagnostics even if baseline pass counts shift.

## Template (`.github/PULL_REQUEST_TEMPLATE.md`)

Keep total visible prose **`<= 500` words** (outside HTML comments, `<details>`, fenced code blocks, image tags, and URLs; hard CI cap `600`).

```markdown
![behavior-neutral](https://img.shields.io/badge/PR-behavior--neutral-2ea043?style=flat-square)
<!-- Keep ONLY the applicable badge(s):
![behavior-changing](https://img.shields.io/badge/PR-behavior--changing-d29922?style=flat-square)
![scientific-correctness](https://img.shields.io/badge/PR-scientific--correctness-1f6feb?style=flat-square)
-->

> [!NOTE]
> **Ready for review: <single headline claim, <= 20 words>.**
> - **Primary outcome:** <concrete improvement or invariant, <= 22 words>.
> - **Compatibility / scope:** <trade-off or parity line, <= 22 words>.

## Changes
<1-2 sentence plain-English overview of the problem and solution.>

1. **<Plain-English change title>** (`<module-or-area>`, `<N>f`, `<behavior-neutral|behavior-changing>`):
   <2-3 short everyday-language sentences explaining what happened before and why.>
   - *Fix / Change:* <1 concise sentence naming what now happens and what invariant is guarded.>

<img src="https://github.com/zogentry/chem-protocol-dsl/blob/<full-40-char-sha>/docs/figures/<figure>.png?raw=true" width="760" alt="<concise figure description>" />

## Hypothesis
- **Claim:** <falsifiable prediction of what changes and what stays invariant, <= 25 words>.
- **Pass / falsification criterion:** <observable offline test, eval fixture check, or CI gate, <= 25 words>.

## How this was tested
- **Expectation:** <bit-identical | expected change summary, <= 18 words>.

| Arm | Target (`sha`) | Run | Result |
|---|---|---|---|
| Baseline | `<base-sha>` (`main`) | Previous `CI` | <prior baseline state> |
| Treatment | `<head-sha>` (`<branch>`) | Local + GitHub `CI` | <observed pass summary> |

<details>
<summary>Stats & checks</summary>

- **Checks:** `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --locked`, `cargo run --locked --bin chem-protocol-eval -- --verify-fixtures`.

</details>

## Scope & safety
- **Touch footprint:** <M> files (`+X/-Y` from `git diff --numstat main..HEAD`). <Why scoped together.>
- **Why tests prove safety:** <How offline Rust tests, adversarial eval fixtures, and CI confirm zero regressions.>
```

## Guardrails Enforced by `.github/workflows/pr-check.yml`

- Exactly 1+ classification tag outside HTML comments (`behavior-neutral`, `behavior-changing`, or `scientific-correctness`).
- Required sections: `## Changes`, `## Hypothesis`, `## How this was tested`, `## Scope & safety`.
- Visible word budget `<= 600` words.
- **PNG only** under `docs/figures/<name>.png` — never embed `.svg` images or local filesystem paths, and pin image `src` to the full 40-character commit SHA.
