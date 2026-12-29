use crate::catalog::{lookup_solvent_bp_c, parse_formula_mw, validate_cas_checksum};
use crate::ir::{Atmosphere, ProtocolIr, ReactionRole, ReagentSpec};
use crate::units::{format_compact_f64, TemperatureC};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationCode {
    EmptyTitle,
    MissingStartingMaterial,
    MultipleLimitingReagents,
    DuplicateReagentId,
    InvalidCasChecksum,
    NonFiniteOrNegativeQuantity,
    MassMmolMwMismatch,
    FormulaMwMismatch,
    EquivalenceMismatch,
    SolutionVolumeMolarityMismatch,
    UnknownReagentReference,
    YieldOutOfRange,
    YieldMassExceedsTheoretical,
    SolventBoilingPointExceeded,
    PressurizedSuperheatedMissingSafetyNote,
    PyrophoricMissingSafetyNote,
    IncompatibleHazardMissingSafetyNote,
    ToxicGasMissingSafetyNote,
    EmptyProtocolSteps,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub severity: ValidationSeverity,
    pub code: ValidationCode,
    pub path: String,
    pub message: String,
    pub suggestion: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidationReport {
    pub valid: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub limiting_reagent_id: Option<String>,
    pub issues: Vec<ValidationIssue>,
}

impl ValidationReport {
    pub fn has_code(&self, code: ValidationCode) -> bool {
        self.issues.iter().any(|issue| issue.code == code)
    }
}

/// Runs all deterministic stoichiometry, physical unit, reagent-reference, and thermodynamic
/// checks over a [`ProtocolIr`]. Acts as a verifiable critic ("semantic Zod") for structured
/// LLM extraction.
pub fn validate_protocol(ir: &ProtocolIr) -> ValidationReport {
    let mut issues = Vec::new();

    if ir.title.trim().is_empty() {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Error,
            code: ValidationCode::EmptyTitle,
            path: "title".into(),
            message: "Protocol title cannot be empty.".into(),
            suggestion: "Provide a descriptive reaction title.".into(),
        });
    }

    if ir.steps.is_empty() {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Error,
            code: ValidationCode::EmptyProtocolSteps,
            path: "steps".into(),
            message: "Protocol must contain at least one procedural step.".into(),
            suggestion: "Add structured Setup, Reaction, Workup, or Purification steps.".into(),
        });
    }

    // Condition numeric sanity & solvent boiling-point check
    if let Some(t) = ir.conditions.temperature_c {
        if !t.is_finite() || t < TemperatureC::ABSOLUTE_ZERO_C {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                code: ValidationCode::NonFiniteOrNegativeQuantity,
                path: "conditions.temperature_c".into(),
                message: format!("Invalid temperature {t} °C (must be >= -273.15 °C)."),
                suggestion: "Check Celsius vs Kelvin conversion.".into(),
            });
        } else if !ir.conditions.sealed && !ir.conditions.neat {
            if let Some(sol) = ir.conditions.solvent.as_deref() {
                if let Some(bp) = lookup_solvent_bp_c(sol) {
                    if t > f64::from(bp) + 5.0 {
                        issues.push(ValidationIssue {
                            severity: ValidationSeverity::Error,
                            code: ValidationCode::SolventBoilingPointExceeded,
                            path: "conditions.temperature_c".into(),
                            message: format!(
                                "Reaction temperature {} °C exceeds {} atmospheric boiling point ({bp} °C) without sealed=true.",
                                format_compact_f64(t),
                                sol
                            ),
                            suggestion: format!(
                                "Lower temperature to <= {bp} °C, switch solvent, or set sealed=true for pressurized vessel."
                            ),
                        });
                    }
                }
            }
        }
    }
    if let Some(d) = ir.conditions.duration_min {
        if !d.is_finite() || d < 0.0 {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                code: ValidationCode::NonFiniteOrNegativeQuantity,
                path: "conditions.duration_min".into(),
                message: format!("Duration must be non-negative (got {d} min)."),
                suggestion: "Supply a duration >= 0 min.".into(),
            });
        }
    }

    // Reagent table indexing + individual reagent checks
    let mut by_id: HashMap<&str, &ReagentSpec> = HashMap::new();
    let mut seen_ids = HashSet::new();
    let mut starting_count = 0usize;
    let mut limiting_ids = Vec::new();

    for (idx, r) in ir.reagents.iter().enumerate() {
        let base = format!("reagents[{idx}]");
        if !seen_ids.insert(r.id.as_str()) {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                code: ValidationCode::DuplicateReagentId,
                path: format!("{base}.id"),
                message: format!("Duplicate reagent id '{}'.", r.id),
                suggestion: "Assign a unique id to each reagent row.".into(),
            });
        } else {
            by_id.insert(r.id.as_str(), r);
        }

        if r.role == ReactionRole::Starting {
            starting_count += 1;
        }
        if r.limiting {
            limiting_ids.push((idx, r));
        }

        if let Some(cas) = r.cas.as_deref() {
            if !validate_cas_checksum(cas) {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Error,
                    code: ValidationCode::InvalidCasChecksum,
                    path: format!("{base}.cas"),
                    message: format!(
                        "CAS number '{cas}' for '{}' failed checksum validation.",
                        r.name
                    ),
                    suggestion: "Correct or remove the hallucinated/typoed CAS Registry Number."
                        .into(),
                });
            }
        }

        check_reagent_quantities(r, &base, &mut issues);

        if let (Some(formula), Some(claimed_mw)) = (r.formula.as_deref(), r.mw_g_mol) {
            if let Some(computed_mw) = parse_formula_mw(formula) {
                let rel = (computed_mw - claimed_mw).abs() / computed_mw.max(1e-6);
                if rel > 0.02 {
                    issues.push(ValidationIssue {
                        severity: ValidationSeverity::Error,
                        code: ValidationCode::FormulaMwMismatch,
                        path: format!("{base}.mw_g_mol"),
                        message: format!(
                            "Formula '{}' corresponds to MW {} g/mol, which disagrees with claimed mw_g_mol={}.",
                            formula,
                            format_compact_f64(computed_mw),
                            format_compact_f64(claimed_mw)
                        ),
                        suggestion: format!("Set mw_g_mol to {}.", format_compact_f64(computed_mw)),
                    });
                }
            }
        }
    }

    if starting_count == 0 {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Error,
            code: ValidationCode::MissingStartingMaterial,
            path: "reagents".into(),
            message: "At least one reagent must have role=starting.".into(),
            suggestion: "Mark the limiting substrate with role=starting.".into(),
        });
    }

    if limiting_ids.len() > 1 {
        let names: Vec<String> = limiting_ids.iter().map(|(_, r)| r.id.clone()).collect();
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Error,
            code: ValidationCode::MultipleLimitingReagents,
            path: format!("reagents[{}].limiting", limiting_ids[1].0),
            message: format!("Multiple limiting reagents marked: {}.", names.join(", ")),
            suggestion: "Set limiting=true on only the single limiting substrate.".into(),
        });
    }

    let limiting_reagent = limiting_ids.first().map(|(_, r)| *r).or_else(|| {
        ir.reagents
            .iter()
            .find(|r| r.role == ReactionRole::Starting)
    });

    if let Some(lim) = limiting_reagent {
        if let Some(eq) = lim.equivalents {
            if (eq - 1.0).abs() > 0.05 {
                if let Some(lim_idx) = ir.reagents.iter().position(|r| r.id == lim.id) {
                    issues.push(ValidationIssue {
                        severity: ValidationSeverity::Error,
                        code: ValidationCode::EquivalenceMismatch,
                        path: format!("reagents[{lim_idx}].equivalents"),
                        message: format!(
                            "Limiting reagent '{}' should have 1.0 equiv (found {}).",
                            lim.id,
                            format_compact_f64(eq)
                        ),
                        suggestion: "Set equivalents=1.0 on the limiting reactant.".into(),
                    });
                }
            }
        }
        if let Some(lim_mmol) = lim.mmol.filter(|&m| m > 0.0) {
            for (idx, r) in ir.reagents.iter().enumerate() {
                if r.id == lim.id
                    || r.role == ReactionRole::Solvent
                    || r.role == ReactionRole::Intermediate
                    || r.role == ReactionRole::Product
                {
                    continue;
                }
                if let (Some(eq), Some(mm)) = (r.equivalents, r.mmol) {
                    if eq.is_finite() && mm.is_finite() && eq >= 0.0 && mm >= 0.0 {
                        let actual_eq = mm / lim_mmol;
                        let rel = (actual_eq - eq).abs() / eq.max(actual_eq).max(1e-6);
                        if rel > 0.05 {
                            issues.push(ValidationIssue {
                                severity: ValidationSeverity::Error,
                                code: ValidationCode::EquivalenceMismatch,
                                path: format!("reagents[{idx}].equivalents"),
                                message: format!(
                                    "Reagent '{}' has {} mmol ({} equiv relative to {} mmol of '{}'), contradicting claimed equiv={}.",
                                    r.id,
                                    format_compact_f64(mm),
                                    format_compact_f64(actual_eq),
                                    format_compact_f64(lim_mmol),
                                    lim.id,
                                    format_compact_f64(eq)
                                ),
                                suggestion: format!(
                                    "Update equivalents to {} or mmol to {}.",
                                    format_compact_f64(actual_eq),
                                    format_compact_f64(eq * lim_mmol)
                                ),
                            });
                        }
                    }
                }
            }
        }
    }

    // Step references & per-step boiling point checks
    for (idx, step) in ir.steps.iter().enumerate() {
        for rref in &step.refs {
            if !by_id.contains_key(rref.as_str()) {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Error,
                    code: ValidationCode::UnknownReagentReference,
                    path: format!("steps[{idx}].refs"),
                    message: format!("Step {} references unknown reagent '@{rref}'.", idx + 1),
                    suggestion: format!("Declare '@reagent {rref} ...' or fix reference ID."),
                });
            }
        }
        if let Some(t) = step.temperature_c {
            if !t.is_finite() || t < TemperatureC::ABSOLUTE_ZERO_C {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Error,
                    code: ValidationCode::NonFiniteOrNegativeQuantity,
                    path: format!("steps[{idx}].temperature_c"),
                    message: format!("Step {} has impossible temperature {t} °C.", idx + 1),
                    suggestion: "Supply temperature >= -273.15 °C.".into(),
                });
            } else if !ir.conditions.sealed && !ir.conditions.neat {
                let effective_sol = step.solvent.as_deref().or(ir.conditions.solvent.as_deref());
                if let Some(sol) = effective_sol {
                    if let Some(bp) = lookup_solvent_bp_c(sol) {
                        if t > f64::from(bp) + 5.0 {
                            issues.push(ValidationIssue {
                                severity: ValidationSeverity::Error,
                                code: ValidationCode::SolventBoilingPointExceeded,
                                path: format!("steps[{idx}].temperature_c"),
                                message: format!(
                                    "Step {} heats {} to {} °C above atmospheric bp ({bp} °C) without sealed=true.",
                                    idx + 1,
                                    sol,
                                    format_compact_f64(t)
                                ),
                                suggestion: format!("Lower step temperature to <= {bp} °C or set sealed=true."),
                            });
                        }
                    }
                }
            }
        }
        if let Some(d) = step.duration_min {
            if !d.is_finite() || d < 0.0 {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Error,
                    code: ValidationCode::NonFiniteOrNegativeQuantity,
                    path: format!("steps[{idx}].duration_min"),
                    message: format!("Step {} duration must be >= 0 min (got {d}).", idx + 1),
                    suggestion: "Set duration_min >= 0.".into(),
                });
            }
        }
    }

    // Pressurized superheated safety-note check: valid chemistry, but prompt for an explicit
    // indexed `note-"SAFETY: ..."` whenever a sealed vessel heats a solvent above its atmospheric bp.
    if ir.conditions.sealed && !ir.conditions.neat && !has_safety_note(ir) {
        let mut superheated: Option<(&str, f64, i16, String)> = None;
        for (idx, step) in ir.steps.iter().enumerate() {
            if let Some(t) = step.temperature_c {
                let effective_sol = step.solvent.as_deref().or(ir.conditions.solvent.as_deref());
                if let Some(sol) = effective_sol {
                    if let Some(bp) = lookup_solvent_bp_c(sol) {
                        if t.is_finite() && t > f64::from(bp) + 5.0 {
                            superheated = Some((sol, t, bp, format!("steps[{idx}].temperature_c")));
                            break;
                        }
                    }
                }
            }
        }
        if superheated.is_none() {
            if let (Some(t), Some(sol)) = (
                ir.conditions.temperature_c,
                ir.conditions.solvent.as_deref(),
            ) {
                if let Some(bp) = lookup_solvent_bp_c(sol) {
                    if t.is_finite() && t > f64::from(bp) + 5.0 {
                        superheated = Some((sol, t, bp, "conditions.temperature_c".into()));
                    }
                }
            }
        }
        if let Some((sol, t, bp, path)) = superheated {
            let t_str = format_compact_f64(t);
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Warning,
                code: ValidationCode::PressurizedSuperheatedMissingSafetyNote,
                path,
                message: format!(
                    "Pressurized vessel heats {sol} to {t_str} °C (atmospheric bp {bp} °C) without an explicit safety note."
                ),
                suggestion: format!(
                    "Add an inline safety note such as note-\"SAFETY: {sol} heated to {t_str} °C (atmospheric bp {bp} °C) in pressurized vessel — pressure buildup hazard\"."
                ),
            });
        }
    }

    if !has_safety_note(ir) {
        check_chemical_hazard_safety_notes(ir, &mut issues);
    }

    // Yield validation
    if let Some(y) = &ir.isolated_yield {
        if let Some(pid) = y.product_id.as_deref() {
            if !by_id.contains_key(pid) {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Error,
                    code: ValidationCode::UnknownReagentReference,
                    path: "isolated_yield.product_id".into(),
                    message: format!("Yield references unknown product '{pid}'."),
                    suggestion: "Add product reagent entry or match its ID.".into(),
                });
            }
        }
        if let Some(pct) = y.isolated_pct {
            if !pct.is_finite() || !(0.0..=100.0).contains(&pct) {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Error,
                    code: ValidationCode::YieldOutOfRange,
                    path: "isolated_yield.isolated_pct".into(),
                    message: format!(
                        "Isolated yield {pct}% is physically invalid (must be 0..=100%)."
                    ),
                    suggestion: "Recalculate isolated mass divided by theoretical yield mass."
                        .into(),
                });
            }
        }
        if let Some(pur) = y.purity_pct {
            if !pur.is_finite() || !(0.0..=100.0).contains(&pur) {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Error,
                    code: ValidationCode::YieldOutOfRange,
                    path: "isolated_yield.purity_pct".into(),
                    message: format!("Purity {pur}% must be within 0..=100%."),
                    suggestion: "Verify purity percentage from assay/NMR.".into(),
                });
            }
        }
        if let Some(mg) = y.isolated_mg {
            if !mg.is_finite() || mg < 0.0 {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Error,
                    code: ValidationCode::NonFiniteOrNegativeQuantity,
                    path: "isolated_yield.isolated_mg".into(),
                    message: format!("Isolated mass must be >= 0 mg (got {mg})."),
                    suggestion: "Supply non-negative isolated mass in mg.".into(),
                });
            } else if let Some(lim_mmol) =
                limiting_reagent.and_then(|r| r.mmol).filter(|&m| m > 0.0)
            {
                let prod_mw = y
                    .product_id
                    .as_deref()
                    .and_then(|id| by_id.get(id).copied())
                    .or_else(|| ir.reagents.iter().find(|r| r.role == ReactionRole::Product))
                    .and_then(|p| p.mw_g_mol);
                if let Some(mw) = prod_mw.filter(|&w| w > 0.0) {
                    let theo_mg = lim_mmol * mw;
                    if mg > theo_mg * 1.02 {
                        issues.push(ValidationIssue {
                            severity: ValidationSeverity::Error,
                            code: ValidationCode::YieldMassExceedsTheoretical,
                            path: "isolated_yield.isolated_mg".into(),
                            message: format!(
                                "Isolated mass {} mg exceeds 100% theoretical yield ({} mg based on {} mmol limiting reagent and product MW {}).",
                                format_compact_f64(mg),
                                format_compact_f64(theo_mg),
                                format_compact_f64(lim_mmol),
                                format_compact_f64(mw)
                            ),
                            suggestion: format!(
                                "Check isolated mass (<= {} mg), solvent entrapment, or limiting mmol.",
                                format_compact_f64(theo_mg)
                            ),
                        });
                    } else if let Some(pct) = y.isolated_pct.filter(|p| p.is_finite()) {
                        let expected_pct = (mg / theo_mg) * 100.0;
                        if (expected_pct - pct).abs() > 5.0 {
                            issues.push(ValidationIssue {
                                severity: ValidationSeverity::Error,
                                code: ValidationCode::YieldOutOfRange,
                                path: "isolated_yield.isolated_pct".into(),
                                message: format!(
                                    "Isolated mass {} mg / {} mg theo gives {}% yield, contradicting isolated_pct={}%.",
                                    format_compact_f64(mg),
                                    format_compact_f64(theo_mg),
                                    format_compact_f64(expected_pct),
                                    format_compact_f64(pct)
                                ),
                                suggestion: format!("Set isolated_pct to {}%.", format_compact_f64(expected_pct)),
                            });
                        }
                    }
                }
            }
        }
    }

    let error_count = issues
        .iter()
        .filter(|i| i.severity == ValidationSeverity::Error)
        .count();
    let warning_count = issues.len() - error_count;

    ValidationReport {
        valid: error_count == 0,
        error_count,
        warning_count,
        limiting_reagent_id: limiting_reagent.map(|r| r.id.clone()),
        issues,
    }
}

fn check_reagent_quantities(r: &ReagentSpec, base: &str, issues: &mut Vec<ValidationIssue>) {
    let pairs: &[(&str, Option<f64>, bool)] = &[
        ("mass_mg", r.mass_mg, true),
        ("volume_ml", r.volume_ml, true),
        ("mmol", r.mmol, true),
        ("equivalents", r.equivalents, true),
        ("mw_g_mol", r.mw_g_mol, false),
        ("molarity_m", r.molarity_m, false),
        ("density_g_ml", r.density_g_ml, false),
    ];
    for &(field, opt, allow_zero) in pairs {
        if let Some(v) = opt {
            let ok = if allow_zero {
                v.is_finite() && v >= 0.0
            } else {
                v.is_finite() && v > 0.0
            };
            if !ok {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Error,
                    code: ValidationCode::NonFiniteOrNegativeQuantity,
                    path: format!("{base}.{field}"),
                    message: format!("Reagent '{}' has invalid {field}={v}.", r.id),
                    suggestion: format!("Supply valid finite value for {field}."),
                });
            }
        }
    }

    if let (Some(mass_mg), Some(mw), Some(mmol)) = (r.mass_mg, r.mw_g_mol, r.mmol) {
        if mass_mg.is_finite() && mw.is_finite() && mmol.is_finite() && mw > 0.0 && mmol > 0.0 {
            let expected_mmol = mass_mg / mw;
            let rel = (expected_mmol - mmol).abs() / mmol.max(expected_mmol).max(1e-6);
            if rel > 0.05 {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Error,
                    code: ValidationCode::MassMmolMwMismatch,
                    path: format!("{base}.mmol"),
                    message: format!(
                        "Reagent '{}' mass/MW ({} mg / {} g/mol = {} mmol) disagrees with claimed mmol={}.",
                        r.id,
                        format_compact_f64(mass_mg),
                        format_compact_f64(mw),
                        format_compact_f64(expected_mmol),
                        format_compact_f64(mmol)
                    ),
                    suggestion: format!(
                        "Set mmol to {} or mass_mg to {}.",
                        format_compact_f64(expected_mmol),
                        format_compact_f64(mmol * mw)
                    ),
                });
            }
        }
    }

    if let (Some(vol_ml), Some(molarity_m), Some(mmol)) = (r.volume_ml, r.molarity_m, r.mmol) {
        if vol_ml.is_finite()
            && molarity_m.is_finite()
            && mmol.is_finite()
            && vol_ml > 0.0
            && molarity_m > 0.0
            && mmol > 0.0
        {
            let expected_mmol = vol_ml * molarity_m;
            let rel = (expected_mmol - mmol).abs() / mmol.max(expected_mmol).max(1e-6);
            if rel > 0.05 {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Error,
                    code: ValidationCode::SolutionVolumeMolarityMismatch,
                    path: format!("{base}.volume_ml"),
                    message: format!(
                        "Solution '{}': {} mL * {} M = {} mmol disagrees with claimed mmol={}.",
                        r.id,
                        format_compact_f64(vol_ml),
                        format_compact_f64(molarity_m),
                        format_compact_f64(expected_mmol),
                        format_compact_f64(mmol)
                    ),
                    suggestion: format!(
                        "Adjust volume_ml to {} mL or mmol to {}.",
                        format_compact_f64(mmol / molarity_m),
                        format_compact_f64(expected_mmol)
                    ),
                });
            }
        }
    }
}

fn has_safety_note(ir: &ProtocolIr) -> bool {
    const SAFETY_KEYWORDS: &[&str] = &[
        "safety",
        "caution",
        "warning",
        "hazard",
        "pressure",
        "boiling",
        "superheat",
        "shield",
        "blast",
        "pyrophoric",
        "explosive",
        "toxic",
        "fume hood",
        "fume-hood",
        "vent",
        "runaway",
        "exotherm",
        "hcn",
        "h2s",
        "hn3",
        "phosgene",
    ];
    ir.notes.iter().any(|n| {
        let lower = n.text.to_ascii_lowercase();
        SAFETY_KEYWORDS.iter().any(|kw| lower.contains(kw))
    })
}

fn contains_chem_token(haystack_lower: &str, token: &str) -> bool {
    let bytes = haystack_lower.as_bytes();
    let t_len = token.len();
    let mut start = 0;
    while let Some(pos) = haystack_lower[start..].find(token) {
        let abs = start + pos;
        let left_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphanumeric();
        let right_idx = abs + t_len;
        let right_ok = right_idx == bytes.len() || !bytes[right_idx].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

fn contains_any_token(haystack_lower: &str, tokens: &[&str]) -> bool {
    tokens
        .iter()
        .any(|&tok| contains_chem_token(haystack_lower, tok))
}

fn check_chemical_hazard_safety_notes(ir: &ProtocolIr, issues: &mut Vec<ValidationIssue>) {
    const EXTREME_PYROPHORICS: &[&str] = &[
        "t-buli",
        "tert-buli",
        "tert-butyllithium",
        "et2zn",
        "diethylzinc",
        "me3al",
        "alme3",
        "trimethylaluminum",
        "trimethylaluminium",
    ];
    const INERT_REQUIRED_PYROPHORICS: &[&str] = &[
        "n-buli",
        "s-buli",
        "sec-buli",
        "butyllithium",
        "meli",
        "methyllithium",
        "phli",
        "phenyllithium",
        "lialh4",
        "lah",
        "lithium aluminum hydride",
        "lithium aluminium hydride",
        "nah",
        "sodium hydride",
        "kh",
        "potassium hydride",
        "dibal",
        "dibal-h",
        "diisobutylaluminum hydride",
        "bh3",
        "borane",
    ];
    const AZIDE_TOKENS: &[&str] = &[
        "nan3",
        "kn3",
        "tmsn3",
        "hn3",
        "sodium azide",
        "potassium azide",
        "hydrazoic acid",
    ];
    const CHLORINATED_SOLVENTS: &[&str] = &[
        "dcm",
        "ch2cl2",
        "dichloromethane",
        "methylene chloride",
        "chcl3",
        "chloroform",
        "ccl4",
        "carbon tetrachloride",
    ];
    const ACID_TOKENS: &[&str] = &[
        "hcl",
        "h2so4",
        "hno3",
        "tfa",
        "acoh",
        "h3po4",
        "hydrochloric acid",
        "sulfuric acid",
        "nitric acid",
        "trifluoroacetic acid",
        "acetic acid",
    ];
    const PEROXIDE_TOKENS: &[&str] = &[
        "mcpba",
        "h2o2",
        "hydrogen peroxide",
        "t-buooh",
        "tbhp",
        "benzoyl peroxide",
        "peracetic acid",
        "meta-chloroperoxybenzoic acid",
        "m-chloroperoxybenzoic acid",
    ];
    const CYANIDE_TOKENS: &[&str] = &[
        "nacn",
        "kcn",
        "tmscn",
        "hcn",
        "sodium cyanide",
        "potassium cyanide",
    ];
    const SULFIDE_TOKENS: &[&str] = &[
        "na2s",
        "k2s",
        "nahs",
        "sodium sulfide",
        "potassium sulfide",
        "sodium hydrosulfide",
    ];
    const PHOSGENE_TOKENS: &[&str] = &["phosgene", "triphosgene", "diphosgene", "cocl2"];

    let mut reagent_blobs: Vec<(usize, &str, String)> = Vec::new();
    for (idx, r) in ir.reagents.iter().enumerate() {
        if r.role == ReactionRole::Product {
            continue;
        }
        let combined = match r.formula.as_deref() {
            Some(f) if !f.is_empty() => format!("{} {}", r.name, f).to_ascii_lowercase(),
            _ => r.name.to_ascii_lowercase(),
        };
        reagent_blobs.push((idx, r.name.as_str(), combined));
    }

    let step_text_lower: String = ir
        .steps
        .iter()
        .filter_map(|s| s.details.as_deref())
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let cond_solv_lower = ir
        .conditions
        .solvent
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();

    let max_temp_c: Option<f64> = ir
        .steps
        .iter()
        .filter_map(|s| s.temperature_c)
        .chain(ir.conditions.temperature_c)
        .filter(|t| t.is_finite())
        .reduce(f64::max);

    // 1) Pyrophoric / violently moisture-reactive reagent check
    let has_inert_atm = matches!(
        ir.conditions.atmosphere,
        Some(Atmosphere::Nitrogen | Atmosphere::Argon)
    );
    for (idx, rname, blob) in &reagent_blobs {
        if contains_any_token(blob, EXTREME_PYROPHORICS) {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Warning,
                code: ValidationCode::PyrophoricMissingSafetyNote,
                path: format!("reagents[{idx}].name"),
                message: format!(
                    "Extreme pyrophoric reagent '{rname}' used without an explicit safety note."
                ),
                suggestion: format!(
                    "Add an inline safety note such as note-\"SAFETY: {rname} is highly pyrophoric — handle strictly air-free under dry N2/Ar with cannula transfer and quench carefully\"."
                ),
            });
            break;
        }
        if !has_inert_atm && contains_any_token(blob, INERT_REQUIRED_PYROPHORICS) {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Warning,
                code: ValidationCode::PyrophoricMissingSafetyNote,
                path: format!("reagents[{idx}].name"),
                message: format!(
                    "Moisture-sensitive/pyrophoric reagent '{rname}' used without inert atmosphere (N2/Ar) or an explicit safety note."
                ),
                suggestion: format!(
                    "Specify inert atmosphere _(n2)/_(ar) in SETUP_ or add note-\"SAFETY: {rname} is moisture-sensitive/pyrophoric — maintain dry inert atmosphere and control exotherm\"."
                ),
            });
            break;
        }
    }

    // 2) Incompatible / thermal-runaway hazard checks (at most one warning per protocol)
    let has_azide = reagent_blobs
        .iter()
        .find(|(_, _, b)| contains_any_token(b, AZIDE_TOKENS))
        .map(|(i, n, _)| (*i, *n));
    let has_chlorinated_solvent = contains_any_token(&cond_solv_lower, CHLORINATED_SOLVENTS)
        || reagent_blobs
            .iter()
            .any(|(_, _, b)| contains_any_token(b, CHLORINATED_SOLVENTS));
    let has_acid = reagent_blobs
        .iter()
        .any(|(_, _, b)| contains_any_token(b, ACID_TOKENS))
        || contains_any_token(&step_text_lower, ACID_TOKENS);

    let mut incompat_warning: Option<(String, String, String)> = None;
    if let Some((idx, azide_name)) = has_azide {
        if has_chlorinated_solvent {
            incompat_warning = Some((
                format!("reagents[{idx}].name"),
                format!(
                    "Azide reagent '{azide_name}' combined with chlorinated solvent (risk of explosive diazidomethane/polyazide formation) without an explicit safety note."
                ),
                format!(
                    "Add note-\"SAFETY: {azide_name} with chlorinated solvent can form shock-sensitive polyazides — avoid concentration/heating or substitute non-chlorinated solvent\"."
                ),
            ));
        } else if has_acid {
            incompat_warning = Some((
                format!("reagents[{idx}].name"),
                format!(
                    "Azide reagent '{azide_name}' used with acid (toxic/explosive HN3 generation hazard) without an explicit safety note."
                ),
                format!(
                    "Add note-\"SAFETY: {azide_name} + acid can generate toxic/explosive HN3 gas — handle behind blast shield in fume hood\"."
                ),
            ));
        }
    }
    if incompat_warning.is_none() {
        if let Some(t) = max_temp_c {
            if t > 10.0 {
                let has_diazonium = reagent_blobs
                    .iter()
                    .any(|(_, _, b)| b.contains("diazonium"))
                    || step_text_lower.contains("diazonium")
                    || (has_acid
                        && reagent_blobs.iter().any(|(_, _, b)| {
                            contains_any_token(b, &["nano2", "sodium nitrite", "t-buono"])
                        }));
                if has_diazonium {
                    let t_str = format_compact_f64(t);
                    incompat_warning = Some((
                        "conditions.temperature_c".into(),
                        format!(
                            "Diazonium / diazotization chemistry heated to {t_str} °C (> 10 °C thermal decomposition hazard) without an explicit safety note."
                        ),
                        format!(
                            "Add note-\"SAFETY: diazonium intermediate above 10 °C ({t_str} °C) — thermal decomposition/gas evolution hazard; use blast shield\"."
                        ),
                    ));
                }
            }
            if incompat_warning.is_none() && t > 40.0 {
                if let Some((idx, perox_name, _)) = reagent_blobs
                    .iter()
                    .find(|(_, _, b)| contains_any_token(b, PEROXIDE_TOKENS))
                {
                    let t_str = format_compact_f64(t);
                    incompat_warning = Some((
                        format!("reagents[{idx}].name"),
                        format!(
                            "Peroxide/peracid reagent '{perox_name}' heated to {t_str} °C (> 40 °C thermal runaway hazard) without an explicit safety note."
                        ),
                        format!(
                            "Add note-\"SAFETY: {perox_name} heated to {t_str} °C — peroxide thermal runaway hazard; use blast shield and quench residual peroxides before concentration\"."
                        ),
                    ));
                }
            }
        }
    }
    if let Some((path, message, suggestion)) = incompat_warning {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Warning,
            code: ValidationCode::IncompatibleHazardMissingSafetyNote,
            path,
            message,
            suggestion,
        });
    }

    // 3) Acute toxic-gas evolution hazard checks (HCN, H2S, phosgene)
    let mut toxic_gas_warning: Option<(String, String, String)> = None;
    if let Some((idx, cn_name, _)) = reagent_blobs
        .iter()
        .find(|(_, _, b)| contains_any_token(b, CYANIDE_TOKENS))
    {
        if has_acid {
            toxic_gas_warning = Some((
                format!("reagents[{idx}].name"),
                format!(
                    "Cyanide reagent '{cn_name}' used with acid (lethal HCN gas evolution hazard) without an explicit safety note."
                ),
                format!(
                    "Add note-\"SAFETY: {cn_name} + acid evolves lethal HCN gas — maintain basic pH during workup and operate in vented fume hood\"."
                ),
            ));
        }
    }
    if toxic_gas_warning.is_none() {
        if let Some((idx, s_name, _)) = reagent_blobs
            .iter()
            .find(|(_, _, b)| contains_any_token(b, SULFIDE_TOKENS))
        {
            if has_acid {
                toxic_gas_warning = Some((
                    format!("reagents[{idx}].name"),
                    format!(
                        "Sulfide reagent '{s_name}' used with acid (toxic H2S gas evolution hazard) without an explicit safety note."
                    ),
                    format!(
                        "Add note-\"SAFETY: {s_name} + acid evolves toxic H2S gas — operate in fume hood with bleach scrubber\"."
                    ),
                ));
            }
        }
    }
    if toxic_gas_warning.is_none() {
        if let Some((idx, phos_name, _)) = reagent_blobs
            .iter()
            .find(|(_, _, b)| contains_any_token(b, PHOSGENE_TOKENS) && !b.contains("(cocl)2"))
        {
            toxic_gas_warning = Some((
                format!("reagents[{idx}].name"),
                format!(
                    "Acute toxic gas reagent '{phos_name}' used without an explicit safety note."
                ),
                format!(
                    "Add note-\"SAFETY: {phos_name} releases highly toxic phosgene gas — handle strictly in fume hood with alkaline scrubber\"."
                ),
            ));
        }
    }
    if let Some((path, message, suggestion)) = toxic_gas_warning {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Warning,
            code: ValidationCode::ToxicGasMissingSafetyNote,
            path,
            message,
            suggestion,
        });
    }
}

/// Formats structured validation feedback as a prompt suffix so an LLM critic loop can repair
/// schema-valid yet chemically inconsistent JSON/DSL outputs.
pub fn format_llm_feedback(report: &ValidationReport) -> String {
    if report.valid {
        return "VALID: all stoichiometry, unit, reference, and thermal checks passed.".to_string();
    }
    let mut out = format!(
        "INVALID ({} error(s), {} warning(s)) — fix every issue below and re-emit ProtocolIr:\n",
        report.error_count, report.warning_count
    );
    for (idx, issue) in report.issues.iter().enumerate() {
        out.push_str(&format!(
            "{}. [{:?}] {}: {} -> Fix: {}\n",
            idx + 1,
            issue.code,
            issue.path,
            issue.message,
            issue.suggestion
        ));
    }
    out
}
