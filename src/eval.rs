use crate::dsl::{parse_dsl, validate_canonical_roundtrip};
use crate::ir::ProtocolIr;
use crate::validator::{validate_protocol, ValidationCode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize)]
pub struct ProcedureCorpusFixture {
    pub id: String,
    pub category: String,
    pub title: String,
    pub freeform_text: String,
    pub canonical_dsl: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AdversarialFixture {
    pub id: String,
    pub description: String,
    pub expected_code: ValidationCode,
    pub candidate_ir: ProtocolIr,
    #[serde(default)]
    pub repaired_ir: Option<ProtocolIr>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawBaselineFixture {
    pub fixture_id: String,
    pub raw_output: String,
    #[serde(default)]
    pub structured_unvalidated_ir: Option<ProtocolIr>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvalModeSummary {
    pub total: usize,
    pub schema_valid: usize,
    pub semantically_valid: usize,
    pub roundtrip_clean: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvalCaseResult {
    pub id: String,
    pub category: String,
    pub dsl_parse_ok: bool,
    pub roundtrip_ok: bool,
    pub validator_ok: bool,
    pub adversarial_caught: bool,
    pub error_codes: Vec<ValidationCode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvalReport {
    pub raw_baseline: EvalModeSummary,
    pub structured_unvalidated: EvalModeSummary,
    pub dsl_plus_validator_critic: EvalModeSummary,
    pub adversarial_detection_rate_pct: f64,
    pub adversarial_caught: usize,
    pub adversarial_total: usize,
    pub critic_repair_pass_rate_pct: f64,
    pub critic_repair_passed: usize,
    pub critic_repair_total: usize,
    pub code_histogram: BTreeMap<String, usize>,
    pub cases: Vec<EvalCaseResult>,
}

pub fn evaluate_offline_corpus(
    procedures_json: &str,
    adversarial_json: &str,
    raw_baseline_json: &str,
) -> Result<EvalReport, String> {
    let procedures: Vec<ProcedureCorpusFixture> =
        serde_json::from_str(procedures_json).map_err(|e| format!("procedures json: {e}"))?;
    let adversarial: Vec<AdversarialFixture> =
        serde_json::from_str(adversarial_json).map_err(|e| format!("adversarial json: {e}"))?;
    let baselines: Vec<RawBaselineFixture> =
        serde_json::from_str(raw_baseline_json).map_err(|e| format!("raw baseline json: {e}"))?;

    let mut cases = Vec::new();
    let mut dsl_summary = EvalModeSummary {
        total: procedures.len(),
        schema_valid: 0,
        semantically_valid: 0,
        roundtrip_clean: 0,
    };

    for p in &procedures {
        let parsed = parse_dsl(&p.canonical_dsl);
        let (dsl_ok, rt_ok, val_ok, codes) = match parsed {
            Ok(ir) => {
                let rt = validate_canonical_roundtrip(&ir).unwrap_or(false);
                let report = validate_protocol(&ir);
                let codes = report.issues.iter().map(|i| i.code).collect();
                (true, rt, report.valid, codes)
            }
            Err(_) => (false, false, false, Vec::new()),
        };
        if dsl_ok {
            dsl_summary.schema_valid += 1;
        }
        if rt_ok {
            dsl_summary.roundtrip_clean += 1;
        }
        if val_ok {
            dsl_summary.semantically_valid += 1;
        }
        cases.push(EvalCaseResult {
            id: p.id.clone(),
            category: p.category.clone(),
            dsl_parse_ok: dsl_ok,
            roundtrip_ok: rt_ok,
            validator_ok: val_ok,
            adversarial_caught: true,
            error_codes: codes,
        });
    }

    let mut raw_summary = EvalModeSummary {
        total: baselines.len(),
        schema_valid: 0,
        semantically_valid: 0,
        roundtrip_clean: 0,
    };
    let mut structured_summary = EvalModeSummary {
        total: baselines.len(),
        schema_valid: 0,
        semantically_valid: 0,
        roundtrip_clean: 0,
    };

    for b in &baselines {
        if let Ok(ir) = serde_json::from_str::<ProtocolIr>(&b.raw_output) {
            raw_summary.schema_valid += 1;
            if validate_protocol(&ir).valid {
                raw_summary.semantically_valid += 1;
            }
            if validate_canonical_roundtrip(&ir).unwrap_or(false) {
                raw_summary.roundtrip_clean += 1;
            }
        }
        if let Some(ir) = &b.structured_unvalidated_ir {
            structured_summary.schema_valid += 1;
            if validate_protocol(ir).valid {
                structured_summary.semantically_valid += 1;
            }
            if validate_canonical_roundtrip(ir).unwrap_or(false) {
                structured_summary.roundtrip_clean += 1;
            }
        }
    }

    let mut code_histogram: BTreeMap<String, usize> = BTreeMap::new();
    let mut adv_caught = 0usize;
    let mut repair_total = 0usize;
    let mut repair_passed = 0usize;

    for adv in &adversarial {
        let rep = validate_protocol(&adv.candidate_ir);
        let caught = !rep.valid && rep.has_code(adv.expected_code);
        if caught {
            adv_caught += 1;
        }
        let key = format!("{:?}", adv.expected_code);
        *code_histogram.entry(key).or_insert(0) += 1;

        if let Some(repaired) = &adv.repaired_ir {
            repair_total += 1;
            if validate_protocol(repaired).valid {
                repair_passed += 1;
            }
        }
    }

    let adv_total = adversarial.len().max(1);
    Ok(EvalReport {
        raw_baseline: raw_summary,
        structured_unvalidated: structured_summary,
        dsl_plus_validator_critic: dsl_summary,
        adversarial_detection_rate_pct: (adv_caught as f64 / adv_total as f64) * 100.0,
        adversarial_caught: adv_caught,
        adversarial_total: adversarial.len(),
        critic_repair_pass_rate_pct: if repair_total == 0 {
            0.0
        } else {
            (repair_passed as f64 / repair_total as f64) * 100.0
        },
        critic_repair_passed: repair_passed,
        critic_repair_total: repair_total,
        code_histogram,
        cases,
    })
}

pub fn render_eval_markdown(report: &EvalReport) -> String {
    let pct = |num: usize, den: usize| -> f64 {
        if den == 0 {
            0.0
        } else {
            (num as f64 / den as f64) * 100.0
        }
    };
    let mut md = String::new();
    md.push_str("# Chemistry Protocol DSL — Offline Evaluation Report\n\n");
    md.push_str("| Extraction Mode | Schema / Parse Pass | Chemically Valid Pass | Canonical Round-Trip |\n");
    md.push_str("| --- | ---: | ---: | ---: |\n");
    md.push_str(&format!(
        "| Raw unconstrained LLM text | {}/{} ({:.0}%) | {}/{} ({:.0}%) | {}/{} |\n",
        report.raw_baseline.schema_valid,
        report.raw_baseline.total,
        pct(report.raw_baseline.schema_valid, report.raw_baseline.total),
        report.raw_baseline.semantically_valid,
        report.raw_baseline.total,
        pct(
            report.raw_baseline.semantically_valid,
            report.raw_baseline.total
        ),
        report.raw_baseline.roundtrip_clean,
        report.raw_baseline.total,
    ));
    md.push_str(&format!(
        "| Structured JSON (no chemistry critic) | {}/{} ({:.0}%) | {}/{} ({:.0}%) | {}/{} |\n",
        report.structured_unvalidated.schema_valid,
        report.structured_unvalidated.total,
        pct(
            report.structured_unvalidated.schema_valid,
            report.structured_unvalidated.total
        ),
        report.structured_unvalidated.semantically_valid,
        report.structured_unvalidated.total,
        pct(
            report.structured_unvalidated.semantically_valid,
            report.structured_unvalidated.total
        ),
        report.structured_unvalidated.roundtrip_clean,
        report.structured_unvalidated.total,
    ));
    md.push_str(&format!(
        "| Canonical DSL + Deterministic Critic | {}/{} ({:.0}%) | {}/{} ({:.0}%) | {}/{} |\n",
        report.dsl_plus_validator_critic.schema_valid,
        report.dsl_plus_validator_critic.total,
        pct(
            report.dsl_plus_validator_critic.schema_valid,
            report.dsl_plus_validator_critic.total
        ),
        report.dsl_plus_validator_critic.semantically_valid,
        report.dsl_plus_validator_critic.total,
        pct(
            report.dsl_plus_validator_critic.semantically_valid,
            report.dsl_plus_validator_critic.total
        ),
        report.dsl_plus_validator_critic.roundtrip_clean,
        report.dsl_plus_validator_critic.total,
    ));
    md.push_str(&format!(
        "\n- **Adversarial fault detection:** {}/{} ({:.1}%)\n",
        report.adversarial_caught, report.adversarial_total, report.adversarial_detection_rate_pct
    ));
    md.push_str(&format!(
        "- **Critic-guided repair pass rate:** {}/{} ({:.1}%)\n",
        report.critic_repair_passed, report.critic_repair_total, report.critic_repair_pass_rate_pct
    ));
    md
}
