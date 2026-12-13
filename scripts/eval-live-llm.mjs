#!/usr/bin/env node
/**
 * Opt-in live LLM evaluation harness comparing:
 *   (A) structured JSON Schema extraction (single shot)
 *   (B) structured JSON Schema + deterministic Rust critic repair loop
 *
 * Supports OpenAI-compatible endpoints including xAI (Grok) and OpenAI:
 *   - Set XAI_API_KEY (defaults to https://api.x.ai/v1 + grok-4.20-0309-non-reasoning)
 *   - Or set LLM_API_KEY / OPENAI_API_KEY (+ optional LLM_BASE_URL, LLM_MODEL)
 *   - Pass --messy to run against fixtures/messy_bench_notes.json
 *   - Exits 0 cleanly if no key is set unless --require-key is passed.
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
const runMessy = process.argv.includes("--messy");
const emitSi = process.argv.includes("--emit-si");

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
const fixtureName = runMessy ? "messy_bench_notes.json" : "procedures.json";
const items = JSON.parse(
  fs.readFileSync(path.join(root, "fixtures", fixtureName), "utf8"),
);
const schema = JSON.parse(
  execFileSync("cargo", ["run", "--quiet", "--bin", "chem-protocol-dsl", "--", "schema"], {
    cwd: root,
    encoding: "utf8",
  }),
);

async function chatJson(messages, useStrictSchema) {
  const body = {
    model,
    temperature: 0,
    messages,
    ...(useStrictSchema
      ? {
          response_format: {
            type: "json_schema",
            json_schema: { name: "protocol_ir", strict: false, schema },
          },
        }
      : {}),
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

function validateJsonIr(irObj) {
  const tmpFile = path.join(root, "target", `.live-eval-${process.pid}.json`);
  fs.mkdirSync(path.dirname(tmpFile), { recursive: true });
  fs.writeFileSync(tmpFile, JSON.stringify(irObj, null, 2));
  try {
    const out = execFileSync(
      "cargo",
      ["run", "--quiet", "--bin", "chem-protocol-dsl", "--", "validate", tmpFile, "--json"],
      { cwd: root, encoding: "utf8" },
    );
    return JSON.parse(out);
  } catch (err) {
    const stdout = err.stdout?.toString?.() || "";
    try {
      return JSON.parse(stdout);
    } catch {
      return { valid: false, error_count: 1, issues: [{ message: err.message }] };
    }
  } finally {
    fs.rmSync(tmpFile, { force: true });
  }
}

function compileSi(irObj) {
  const tmpFile = path.join(root, "target", `.live-eval-si-${process.pid}.json`);
  fs.mkdirSync(path.dirname(tmpFile), { recursive: true });
  fs.writeFileSync(tmpFile, JSON.stringify(irObj, null, 2));
  try {
    return execFileSync(
      "cargo",
      ["run", "--quiet", "--bin", "chem-protocol-dsl", "--", "si", tmpFile],
      { cwd: root, encoding: "utf8" },
    ).trim();
  } finally {
    fs.rmSync(tmpFile, { force: true });
  }
}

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
  const raw = await chatJson(
    [
      { role: "system", content: sys },
      { role: "user", content: inputText },
    ],
    true,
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

  let report = validateJsonIr(ir);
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
    if (emitSi) console.log(`  SI: ${compileSi(ir)}`);
    continue;
  }

  const repairedRaw = await chatJson(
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
    true,
  );
  try {
    const repaired = JSON.parse(repairedRaw);
    report = validateJsonIr(repaired);
    if (report.valid) {
      criticLoopPass += 1;
      console.log(`[PASS w/ critic] ${item.id}`);
      if (emitSi) console.log(`  SI: ${compileSi(repaired)}`);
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
