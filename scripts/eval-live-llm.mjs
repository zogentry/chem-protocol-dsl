#!/usr/bin/env node
/**
 * Opt-in live LLM evaluation harness for chem-protocol-dsl:
 *
 * Modes:
 *   - Default (`--compact`): tests the full Protocol DSL v5.5 system prompt +
 *     deterministic Rust validator + self-correction loop (up to 2 passes) +
 *     v3.4 thesis/SI prose compiler against `fixtures/protocol_v55_bench_notes.json`.
 *   - `--json-ir`: tests Draft 2020-12 JSON Schema extraction + critic loop
 *     against `fixtures/procedures.json` (or `fixtures/messy_bench_notes.json` with `--messy`).
 *
 * Supports OpenAI-compatible endpoints including xAI (Grok) and OpenAI:
 *   - Set XAI_API_KEY (defaults to https://api.x.ai/v1 + grok-4.20-0309-non-reasoning)
 *   - Or set LLM_API_KEY / OPENAI_API_KEY (+ optional LLM_BASE_URL, LLM_MODEL)
 *   - Pass `--emit-si` to print the compiled SI prose for each passing protocol.
 *   - Exits 0 cleanly if no key is set unless `--require-key` is passed.
 */

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const explicitKey = process.env.LLM_API_KEY || "";
const xaiKey = process.env.XAI_API_KEY || "";
const openaiKey = process.env.OPENAI_API_KEY || "";
const apiKey = explicitKey || xaiKey || openaiKey;
const usingXaiDefault = !explicitKey && Boolean(xaiKey) && !process.env.LLM_BASE_URL;
const baseUrl = (
  process.env.LLM_BASE_URL ||
  (usingXaiDefault ? "https://api.x.ai/v1" : "https://api.openai.com/v1")
).replace(/\/+$/, "");
const model =
  process.env.LLM_MODEL ||
  (usingXaiDefault ? "grok-4.20-0309-non-reasoning" : "gpt-4o-mini");

const requireKey = process.argv.includes("--require-key");
const runJsonIr = process.argv.includes("--json-ir") || process.argv.includes("--messy");
const runMessy = process.argv.includes("--messy");
const emitSi = process.argv.includes("--emit-si");
const showDsl = process.argv.includes("--show-dsl");

if (!apiKey) {
  const msg =
    "Skipping live LLM evaluation: set XAI_API_KEY, LLM_API_KEY, or OPENAI_API_KEY to run.";
  if (requireKey) {
    console.error(msg);
    process.exit(1);
  }
  console.log(msg);
  process.exit(0);
}

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), "..");

// Build CLI once up front so per-item validate/si calls are instant
execFileSync("cargo", ["build", "--quiet", "--bin", "chem-protocol-dsl"], { cwd: root });
const binPath = path.join(root, "target", "debug", "chem-protocol-dsl");

function runCli(args) {
  return execFileSync(binPath, args, { cwd: root, encoding: "utf8" });
}

async function chat(messages, responseFormat) {
  const body = {
    model,
    temperature: 0,
    messages,
    ...(responseFormat ? { response_format: responseFormat } : {}),
  };
  const res = await fetch(`${baseUrl}/chat/completions`, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      Authorization: `Bearer ${apiKey}`,
    },
    body: JSON.stringify(body),
  });
  if (!res.ok) {
    throw new Error(`LLM HTTP ${res.status}: ${await res.text()}`);
  }
  const payload = await res.json();
  return payload.choices?.[0]?.message?.content || "";
}

function validateFile(content, ext) {
  const tmpFile = path.join(root, "target", `.live-eval-${process.pid}.${ext}`);
  fs.mkdirSync(path.dirname(tmpFile), { recursive: true });
  fs.writeFileSync(tmpFile, content);
  try {
    const out = runCli(["validate", tmpFile, "--json"]);
    return JSON.parse(out);
  } catch (err) {
    const stdout = err.stdout?.toString?.() || "";
    try {
      return JSON.parse(stdout);
    } catch {
      return { valid: false, issues: [{ severity: "error", message: err.message }] };
    }
  } finally {
    fs.rmSync(tmpFile, { force: true });
  }
}

function compileSiFile(content, ext) {
  const tmpFile = path.join(root, "target", `.live-eval-si-${process.pid}.${ext}`);
  fs.mkdirSync(path.dirname(tmpFile), { recursive: true });
  fs.writeFileSync(tmpFile, content);
  try {
    return runCli(["si", tmpFile]).trim();
  } finally {
    fs.rmSync(tmpFile, { force: true });
  }
}

if (!runJsonIr) {
  // =========================================================================
  // PROTOCOL DSL v5.5 MODE (verbatim 767-line prompt + validator self-correction + v3.4 SI compiler)
  // =========================================================================
  const systemPrompt = runCli(["prompt"]);
  const correctionTpl = runCli(["correction-prompt"]);
  const fixtureName = "protocol_v55_bench_notes.json";
  const items = JSON.parse(
    fs.readFileSync(path.join(root, "fixtures", fixtureName), "utf8"),
  );

  let passedFirst = 0;
  let passedLoop = 0;

  for (const item of items) {
    let dsl = await chat([
      { role: "system", content: systemPrompt },
      { role: "user", content: item.notes },
    ]);

    let report = validateFile(dsl, "dsl");
    let attempts = 0;

    while (!report.valid && attempts < 2) {
      attempts += 1;
      const issueLines = (report.issues || [])
        .map((i) => `- [${i.section || "DSL"}] ${(i.severity || "ERROR").toUpperCase()}: ${i.message}${i.detail ? ` (${i.detail})` : ""}`)
        .join("\n");
      const corrMsg = correctionTpl
        .replace("{protocol}", item.notes)
        .replace("{dsl}", dsl)
        .replace("{issues}", issueLines);
      dsl = await chat([
        { role: "system", content: systemPrompt },
        { role: "user", content: corrMsg },
      ]);
      report = validateFile(dsl, "dsl");
    }

    if (report.valid) {
      if (attempts === 0) passedFirst += 1;
      passedLoop += 1;
      const warnCount = (report.issues || []).filter((i) => i.severity === "warning").length;
      console.log(
        `[PASS ${attempts === 0 ? "1-shot" : `corrected in ${attempts}`}${warnCount ? `, ${warnCount} warn` : ""}] ${item.id}`,
      );
      if (showDsl) {
        console.log("--- DSL ---\n" + dsl.trim());
      }
      if (emitSi) {
        console.log("--- SI ---\n" + compileSiFile(dsl, "dsl") + "\n");
      }
    } else {
      console.log(`[FAIL] ${item.id}`);
      console.log(JSON.stringify(report.issues, null, 2));
    }
  }

  console.log(
    `\nLive Protocol DSL v5.5 Summary (${model}, ${fixtureName}): 1-shot ${passedFirst}/${items.length}, with self-correction ${passedLoop}/${items.length}`,
  );
  if (passedLoop < items.length) {
    process.exit(1);
  }
  process.exit(0);
}

// ===========================================================================
// PROTOCOL IR JSON SCHEMA MODE (--json-ir / --messy)
// ===========================================================================
const fixtureName = runMessy ? "messy_bench_notes.json" : "procedures.json";
const items = JSON.parse(
  fs.readFileSync(path.join(root, "fixtures", fixtureName), "utf8"),
);
const schema = JSON.parse(runCli(["schema"]));
const schemaFormat = {
  type: "json_schema",
  json_schema: { name: "protocol_ir", strict: false, schema },
};

const sys = runMessy
  ? "Extract a ProtocolIr JSON faithfully matching the schema from messy chemistry bench notes. Convert units to mg/mL/mmol/C/min, expand shorthand (EA=etoac, BnOH=benzyl alcohol, PhCHO=benzaldehyde, o/n=720min, rt=23C), and faithfully preserve reported values even if chemically suspicious (do NOT fabricate numbers to hide errors)."
  : "Extract a chemically consistent ProtocolIr JSON matching the schema.";

let validItems = 0;
let singleShotPass = 0;
let criticLoopPass = 0;
let invalidItems = 0;
let invalidCaught = 0;

for (const item of items) {
  const expectValid = item.expect_valid !== false;
  const inputText = item.notes || item.freeform_text;
  const raw = await chat(
    [
      { role: "system", content: sys },
      { role: "user", content: inputText },
    ],
    schemaFormat,
  );

  let ir;
  try {
    ir = JSON.parse(raw);
  } catch {
    console.log(`[FAIL parse] ${item.id}`);
    if (expectValid) validItems += 1;
    else invalidItems += 1;
    continue;
  }

  let report = validateFile(JSON.stringify(ir, null, 2), "json");
  if (!expectValid) {
    invalidItems += 1;
    if (!report.valid) {
      invalidCaught += 1;
      console.log(
        `[PASS caught invalid] ${item.id}: ${report.issues.map((i) => i.code).join(", ")}`,
      );
    } else {
      console.log(`[FAIL missed invalid] ${item.id}`);
    }
    continue;
  }

  validItems += 1;
  if (report.valid) {
    singleShotPass += 1;
    criticLoopPass += 1;
    console.log(`[PASS 1-shot] ${item.id}`);
    if (emitSi) console.log(`  SI: ${compileSiFile(JSON.stringify(ir, null, 2), "json")}`);
    continue;
  }

  const repairedRaw = await chat(
    [
      { role: "system", content: sys },
      { role: "user", content: inputText },
      { role: "assistant", content: raw },
      {
        role: "user",
        content:
          "Fix every deterministic chemistry validation issue below while staying faithful to the input, and return corrected JSON only:\n" +
          JSON.stringify(report.issues, null, 2),
      },
    ],
    schemaFormat,
  );
  try {
    const repaired = JSON.parse(repairedRaw);
    report = validateFile(JSON.stringify(repaired, null, 2), "json");
    if (report.valid) {
      criticLoopPass += 1;
      console.log(`[PASS w/ critic] ${item.id}`);
      if (emitSi) console.log(`  SI: ${compileSiFile(JSON.stringify(repaired, null, 2), "json")}`);
    } else {
      console.log(`[FAIL w/ critic] ${item.id}: ${report.issues.map((i) => i.code).join(", ")}`);
    }
  } catch {
    console.log(`[FAIL repair parse] ${item.id}`);
  }
}

const invalidSummary =
  invalidItems > 0 ? `, invalid bench errors caught ${invalidCaught}/${invalidItems}` : "";
console.log(
  `\nLive Summary (${model}, ${fixtureName}): structured single-shot ${singleShotPass}/${validItems}, critic-loop ${criticLoopPass}/${validItems}${invalidSummary}`,
);
