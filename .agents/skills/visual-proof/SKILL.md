---
name: visual-proof
description: Visual proof rules for chem-protocol-dsl benchmark plots and architecture diagrams (PNG-only under docs/figures/, high contrast, mandatory visual inspection).
---
# Visual Proof Guide

Every PR touching evaluation benchmarks, protocol parsing/compilation behavior, or architecture docs should include a PNG figure committed on the branch.

## Format & Location

- Save charts or diagrams as **`.png`** (never `.svg`) under `docs/figures/<concise-name>.png`.
- Embed in the PR description using the full 40-character commit SHA so images resolve reliably after merge or branch deletion:

  ```markdown
  <img src="https://github.com/zogentry/chem-protocol-dsl/blob/<full-40-char-sha>/docs/figures/<name>.png?raw=true" width="760" alt="<description>" />
  ```

## Visual Quality Rules

1. **Always visually inspect every generated `.png`** before committing or opening the PR. Fix clipped labels, overlapping legends, or crossed arrows immediately.
2. **High contrast & clean framing:** Dark ink (`#111827`–`#181818`) on clean light backgrounds (`#FFFFFF` / `#F8FAFC`); remove top/right spines on bar/line charts, clearly label units/sample sizes (`n`), and clearly distinguish sample series.
3. **Zero baked-in clutter:** Keep local filesystem paths, API keys, and raw commit hashes out of figure images — document fixture filenames, commands, and SHAs in surrounding PR markdown.
4. **Architecture & plot figures (`300 dpi`):** Leave generous box padding, route orthogonal arrows cleanly around unrelated boxes, and export with `bbox_inches="tight"`.
