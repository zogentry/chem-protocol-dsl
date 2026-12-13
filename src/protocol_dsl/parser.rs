//! Protocol DSL v5.5 parser (`REAGENTS:`, `SETUP_`, `REACTION_`, `WORKUP_`, `PURIFICATION_`)
//! plus typed bridge to [`crate::ir::ProtocolIr`] for deterministic stoichiometry and
//! boiling-point verification.

use super::phrases::{lookup_atmosphere, lookup_vessel_phrase};
use crate::ir::{
    Atmosphere, ConditionSpec, ProtocolIr, ProtocolSection, ReactionRole, ReagentSpec, StepOp,
    StepSpec, YieldSpec, SCHEMA_VERSION,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Parsed reagent or solvent header line, e.g.
/// `R1 = benzaldehyde (1.0 g, 10.0 mmol, 1.00 equiv)` or `solv1 = THF (50 mL, 0.2 M)`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ParsedReagentEntry {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mmol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equiv: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concentration: Option<String>,
}

/// Section discriminator for ordered multi-step Protocol DSL v5.5 lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DslStepKind {
    Setup,
    Reaction,
    Workup,
    Purification,
}

/// One ordered DSL section line (supports multi-step / telescoped protocols).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DslStep {
    pub kind: DslStepKind,
    pub content: String,
}

/// Complete parsed Protocol DSL v5.5 document.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ParsedDsl {
    pub reagents: BTreeMap<String, ParsedReagentEntry>,
    pub product: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product_amount: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product_yield: Option<String>,
    pub steps: Vec<DslStep>,
}

/// Parsed `SETUP_` metadata (vessel descriptors, glassware, atmosphere, monitoring, pressure).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SetupInfo {
    pub vessel: String,
    pub descriptors: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vessel_size: Option<String>,
    pub dried: bool,
    pub sealed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atmosphere: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressure: Option<String>,
    pub extras: Vec<String>,
}

/// Parsed `PURIFICATION_` metadata.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PurificationInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loading: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eluent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<String>,
}

/// Returns `true` if `text` looks like a Protocol DSL v5.5 document.
#[must_use]
pub fn is_compact_dsl(text: &str) -> bool {
    text.lines().any(|line| {
        let t = line.trim();
        t == "REAGENTS:"
            || t.starts_with("SETUP_")
            || t.starts_with("REACTION_")
            || t.starts_with("WORKUP_")
            || t.starts_with("PURIFICATION_")
    })
}

/// Strip markdown code fences and surrounding LLM commentary from a raw DSL response.
#[must_use]
pub fn clean_dsl_response(content: &str) -> String {
    let mut text = content.trim().to_owned();
    if text.starts_with("```") {
        if let Some(first_nl) = text.find('\n') {
            text = text[first_nl + 1..].to_owned();
        }
        if let Some(end_fence) = text.rfind("```") {
            text.truncate(end_fence);
        }
        text = text.trim().to_owned();
    }
    if let Some(idx) = text.find("REAGENTS:") {
        text = text[idx..].trim().to_owned();
    } else if let Some(idx) = text.find("SETUP_") {
        text = text[idx..].trim().to_owned();
    }
    text
}

/// Parse parenthesized reagent header amounts like `(1.0 g, 10.0 mmol, 1.00 equiv)` or `(50 mL, 0.2 M)`.
#[must_use]
pub fn parse_amounts_from_header(amounts_str: &str) -> ParsedReagentEntry {
    let mut entry = ParsedReagentEntry::default();
    let inner = amounts_str
        .trim()
        .strip_prefix('(')
        .unwrap_or(amounts_str.trim());
    let inner = inner.strip_suffix(')').unwrap_or(inner);

    for part in inner.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if let Some((num, unit)) = split_num_and_rest(part) {
            let unit_lower = unit.to_ascii_lowercase();
            match unit_lower.as_str() {
                "mg" | "g" | "kg" | "\u{00B5}g" | "ug" => {
                    entry.amount = Some(part.to_owned());
                    continue;
                }
                "ml" | "l" | "\u{00B5}l" | "ul" => {
                    entry.volume = Some(part.to_owned());
                    continue;
                }
                "mmol" => {
                    entry.mmol = Some(num.to_owned());
                    continue;
                }
                "equiv" | "eq." | "eq" => {
                    entry.equiv = Some(num.to_owned());
                    continue;
                }
                "m" => {
                    entry.concentration = Some(format!("{num} M"));
                    continue;
                }
                _ => {}
            }
            if let Some(rest_in) = unit_lower.strip_prefix("m in ") {
                let offset = unit.len() - rest_in.len();
                let solv = unit[offset..].trim();
                entry.concentration = Some(format!("{num} M in {solv}"));
            }
        }
    }
    entry
}

/// Parse a Protocol DSL v5.5 string into a structured [`ParsedDsl`].
#[must_use]
pub fn parse_dsl(dsl: &str) -> ParsedDsl {
    let cleaned = clean_dsl_response(dsl);
    let mut parsed = ParsedDsl::default();
    let mut in_reagents = false;

    for raw_line in cleaned.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "REAGENTS:" {
            in_reagents = true;
            continue;
        }
        if line.starts_with("SETUP_") {
            in_reagents = false;
            parsed.steps.push(DslStep {
                kind: DslStepKind::Setup,
                content: line.to_owned(),
            });
            continue;
        }
        if line.starts_with("REACTION_") {
            in_reagents = false;
            parsed.steps.push(DslStep {
                kind: DslStepKind::Reaction,
                content: line.to_owned(),
            });
            continue;
        }
        if line.starts_with("WORKUP_") {
            in_reagents = false;
            parsed.steps.push(DslStep {
                kind: DslStepKind::Workup,
                content: line.to_owned(),
            });
            continue;
        }
        if line.starts_with("PURIFICATION_") {
            in_reagents = false;
            parsed.steps.push(DslStep {
                kind: DslStepKind::Purification,
                content: line.to_owned(),
            });
            continue;
        }
        if in_reagents {
            if let Some((lhs, rhs)) = line.split_once('=') {
                let key = lhs.trim();
                let val = rhs.trim();
                if is_reagent_header_key(key) && !val.is_empty() {
                    let (name, amounts_opt) = split_trailing_amounts(val);
                    if key == "PRODUCT" {
                        parsed.product = name.to_owned();
                        if let Some(amts) = amounts_opt {
                            let (prod_amt, prod_yield) = parse_product_amounts(amts);
                            parsed.product_amount = prod_amt;
                            parsed.product_yield = prod_yield;
                        }
                    } else {
                        let mut entry = amounts_opt
                            .map(parse_amounts_from_header)
                            .unwrap_or_default();
                        entry.name = name.to_owned();
                        parsed.reagents.insert(key.to_owned(), entry);
                    }
                }
            }
        }
    }

    parsed
}

/// Parse a `SETUP_...;` line into structured [`SetupInfo`].
#[must_use]
pub fn parse_setup(line: &str) -> SetupInfo {
    let mut body = line
        .trim()
        .strip_prefix("SETUP_")
        .unwrap_or(line.trim())
        .trim_end_matches(';')
        .to_owned();

    let mut setup = SetupInfo {
        vessel: "vessel".to_owned(),
        ..SetupInfo::default()
    };

    // Extract monitoring method (`|=TLC`, `|=LCMS`, ...)
    if let Some(pos) = body.find("|=") {
        let mon = body[pos + 2..].trim().to_owned();
        if !mon.is_empty() {
            setup.monitor = Some(mon);
        }
        body.truncate(pos);
    }

    let tokens: Vec<&str> = body
        .split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();

    if let Some((first, rest)) = tokens.split_first() {
        parse_vessel_token(first, &mut setup);
        for tok in rest {
            parse_setup_extra_token(tok, &mut setup);
        }
    }

    setup
}

fn parse_vessel_token(raw: &str, setup: &mut SetupInfo) {
    let mut tok = raw.trim().to_owned();
    // Extract inert atmosphere suffix `_(n2)`, `_(ar)`, `_(o2)` (possibly inside parens)
    if let Some(start) = tok.find("_(") {
        if let Some(end_rel) = tok[start + 2..].find(')') {
            let gas = tok[start + 2..start + 2 + end_rel].to_ascii_lowercase();
            setup.atmosphere = Some(gas);
            tok.replace_range(start..start + 2 + end_rel + 1, "");
        }
    }

    if let Some(stripped) = tok.strip_prefix('~') {
        setup.dried = true;
        tok = stripped.to_owned();
    }

    if tok.starts_with('(') && tok.ends_with(')') && tok.len() >= 2 {
        setup.sealed = true;
        tok = tok[1..tok.len() - 1].to_owned();
    }

    // Condenser suffix `-/water/`, `-/air/`
    if let Some(pos) = tok.find("-/") {
        if let Some(end_rel) = tok[pos + 2..].find('/') {
            let cond = &tok[pos + 2..pos + 2 + end_rel];
            if cond.eq_ignore_ascii_case("water") {
                setup
                    .extras
                    .push("a water-cooled reflux condenser".to_owned());
            } else if cond.eq_ignore_ascii_case("air") {
                setup.extras.push("an air-cooled condenser".to_owned());
            }
            tok.replace_range(pos..pos + 2 + end_rel + 1, "");
        }
    }

    // Strip vessel descriptor prefixes (long-, quartz-, sealed-, septum-, etc.)
    const DESCRIPTORS: &[&str] = &[
        "rubber-septum-",
        "teflon-cap-",
        "screw-cap-",
        "sealed-",
        "septum-",
        "quartz-",
        "teflon-",
        "plastic-",
        "glass-",
        "narrow-",
        "thick-",
        "wide-",
        "thin-",
        "long-",
    ];
    loop {
        let mut matched = false;
        for desc in DESCRIPTORS {
            if let Some(rest) = tok.strip_prefix(desc) {
                let clean = desc.trim_end_matches('-');
                if clean == "sealed" {
                    setup.sealed = true;
                } else if clean == "septum" || clean == "rubber-septum" {
                    setup.extras.push("a rubber septum".to_owned());
                } else {
                    setup.descriptors.push(clean.to_owned());
                }
                tok = rest.to_owned();
                matched = true;
                break;
            }
        }
        if !matched {
            break;
        }
    }

    // Extract size suffix like `-250ml`, `-1L`, `-8dram`
    if let Some(dash_pos) = tok.rfind('-') {
        let candidate = &tok[dash_pos + 1..];
        if is_vessel_size_token(candidate) {
            setup.vessel_size = Some(candidate.to_owned());
            tok.truncate(dash_pos);
        }
    }

    if !tok.is_empty() {
        setup.vessel = tok;
    }
}

fn parse_setup_extra_token(tok: &str, setup: &mut SetupInfo) {
    let lower = tok.to_ascii_lowercase();
    if lower == "septum" || lower == "rubber-septum" {
        if !setup.extras.iter().any(|e| e.contains("septum")) {
            setup.extras.push("a rubber septum".to_owned());
        }
        return;
    }
    if lower == "teflon-septum" {
        setup.extras.push("a PTFE septum".to_owned());
        return;
    }
    if lower == "condenser" {
        if !setup.extras.iter().any(|e| e.contains("condenser")) {
            setup.extras.push("a reflux condenser".to_owned());
        }
        return;
    }
    if lower == "overhead-stir" {
        setup.extras.push("an overhead stirrer".to_owned());
        return;
    }
    if lower == "mechanical-stir" {
        setup.extras.push("a mechanical stirrer".to_owned());
        return;
    }
    if let Some(gas) = lower.strip_prefix("sparge-") {
        let gas_fmt = lookup_atmosphere(gas).unwrap_or(gas);
        setup.extras.push(format!("sparged with {gas_fmt}"));
        return;
    }
    if let Some(cycles) = lower.strip_prefix("fpt-") {
        setup
            .extras
            .push(format!("degassed by {cycles} freeze-pump-thaw cycles"));
        return;
    }
    if let Some(gas) = lower.strip_suffix("-balloon") {
        let gas_fmt = lookup_atmosphere(gas).unwrap_or(gas);
        setup.extras.push(format!("a {gas_fmt} balloon"));
        if setup.atmosphere.is_none() {
            setup.atmosphere = Some(gas.to_owned());
        }
        return;
    }
    // Pressure setup: H2-50psi, N2-3bar-80C, Ar-100psi
    if is_pressure_token(tok) {
        setup.sealed = true;
        setup.pressure = Some(tok.to_owned());
    }
}

/// Split a `REACTION_...;` line into sequential phases (`|`-separated).
#[must_use]
pub fn parse_reaction_steps(line: &str) -> Vec<String> {
    let body = line
        .trim()
        .strip_prefix("REACTION_")
        .unwrap_or(line.trim())
        .trim_end_matches(';');
    body.split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('='))
        .map(str::to_owned)
        .collect()
}

/// Split a `WORKUP_...;` line into sequential workup tokens (`|`-separated).
#[must_use]
pub fn parse_workup_steps(line: &str) -> Vec<String> {
    let body = line
        .trim()
        .strip_prefix("WORKUP_")
        .unwrap_or(line.trim())
        .trim_end_matches(';');
    body.split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Parse a `PURIFICATION_...` line into [`PurificationInfo`].
#[must_use]
pub fn parse_purification(line: &str) -> PurificationInfo {
    let body = line
        .trim()
        .strip_prefix("PURIFICATION_")
        .unwrap_or(line.trim())
        .trim_end_matches(';');
    let mut info = PurificationInfo::default();

    for part in body.split('|').map(str::trim).filter(|s| !s.is_empty()) {
        if part.starts_with("flash-")
            || part.starts_with("recryst-")
            || part.starts_with("triturate-")
            || part.starts_with("distill")
            || part.starts_with("cc-")
            || part.starts_with("gravity-")
            || part.starts_with("ptlc-")
            || part.contains("HPLC")
        {
            info.method = Some(part.to_owned());
        } else if part.contains('/') && part.contains('%') {
            info.eluent = Some(part.to_owned());
        } else if part.starts_with("load-") {
            info.loading = Some(part.to_owned());
        } else if let Some(app) = part.strip_prefix("product-") {
            info.appearance = Some(app.to_owned());
        }
    }

    info
}

/// Convert a parsed Protocol DSL v5.5 document into a [`ProtocolIr`] so numeric
/// stoichiometry, yield, and solvent boiling-point checks can run on v5.5 DSL too.
#[must_use]
pub fn compact_dsl_to_protocol_ir(parsed: &ParsedDsl) -> ProtocolIr {
    let mut setup_info = SetupInfo::default();
    let mut has_setup = false;
    let mut steps = Vec::new();
    let mut max_temp_c: Option<f64> = None;
    let mut total_min: f64 = 0.0;
    let mut reflux = false;

    for step in &parsed.steps {
        match step.kind {
            DslStepKind::Setup => {
                setup_info = parse_setup(&step.content);
                has_setup = true;
                steps.push(StepSpec {
                    section: ProtocolSection::Setup,
                    op: StepOp::Note,
                    refs: Vec::new(),
                    solvent: None,
                    temperature_c: None,
                    duration_min: None,
                    details: Some(step.content.clone()),
                });
            }
            DslStepKind::Reaction => {
                for phase in parse_reaction_steps(&step.content) {
                    if phase.contains("_reflux") || phase.starts_with("reflux") {
                        reflux = true;
                    }
                    if let Some(t) = extract_phase_temp_c(&phase) {
                        max_temp_c = Some(max_temp_c.map_or(t, |cur| cur.max(t)));
                    }
                    if let Some(mins) = extract_phase_duration_min(&phase) {
                        total_min += mins;
                    }
                    steps.push(StepSpec {
                        section: ProtocolSection::Reaction,
                        op: StepOp::Stir,
                        refs: extract_reagent_refs_in_phase(&phase),
                        solvent: None,
                        temperature_c: extract_phase_temp_c(&phase),
                        duration_min: extract_phase_duration_min(&phase),
                        details: Some(phase),
                    });
                }
            }
            DslStepKind::Workup => {
                for tok in parse_workup_steps(&step.content) {
                    if tok == "none" {
                        continue;
                    }
                    let op = if tok.starts_with("quench-") {
                        StepOp::Quench
                    } else if tok.starts_with("extract-") {
                        StepOp::Extract
                    } else if tok.starts_with("wash-") {
                        StepOp::Wash
                    } else if tok.starts_with("dry") {
                        StepOp::Dry
                    } else if tok.starts_with("filter") {
                        StepOp::Filter
                    } else if tok.starts_with("conc") {
                        StepOp::Concentrate
                    } else {
                        StepOp::Note
                    };
                    steps.push(StepSpec {
                        section: ProtocolSection::Workup,
                        op,
                        refs: Vec::new(),
                        solvent: None,
                        temperature_c: None,
                        duration_min: None,
                        details: Some(tok),
                    });
                }
            }
            DslStepKind::Purification => {
                steps.push(StepSpec {
                    section: ProtocolSection::Purification,
                    op: StepOp::Purify,
                    refs: Vec::new(),
                    solvent: None,
                    temperature_c: None,
                    duration_min: None,
                    details: Some(step.content.clone()),
                });
            }
        }
    }

    let mut reagents = Vec::new();
    let mut primary_solvent: Option<String> = None;

    let limiting_key = parsed
        .reagents
        .iter()
        .find(|(key, entry)| {
            !key.starts_with("solv")
                && entry
                    .equiv
                    .as_deref()
                    .and_then(|s| s.parse::<f64>().ok())
                    .is_some_and(|e| (e - 1.0).abs() < 1e-6)
        })
        .or_else(|| {
            parsed
                .reagents
                .iter()
                .find(|(key, _)| !key.starts_with("solv"))
        })
        .map(|(key, _)| key.clone());

    for (key, entry) in &parsed.reagents {
        let is_solvent = key.starts_with("solv");
        if is_solvent && primary_solvent.is_none() {
            primary_solvent = Some(entry.name.clone());
        }
        let equiv = entry.equiv.as_deref().and_then(|s| s.parse::<f64>().ok());
        let mmol = entry.mmol.as_deref().and_then(|s| s.parse::<f64>().ok());
        let mass_mg = entry.amount.as_deref().and_then(parse_mass_mg);
        let volume_ml = entry.volume.as_deref().and_then(parse_volume_ml);
        let molarity_m = entry.concentration.as_deref().and_then(parse_molarity_m);

        let is_limiting = limiting_key.as_deref() == Some(key.as_str());
        let role = if is_solvent {
            ReactionRole::Solvent
        } else if is_limiting {
            ReactionRole::Starting
        } else {
            ReactionRole::Reagent
        };
        reagents.push(ReagentSpec {
            id: key.clone(),
            name: entry.name.clone(),
            role,
            formula: None,
            cas: None,
            mw_g_mol: None,
            density_g_ml: None,
            equivalents: equiv,
            mass_mg,
            volume_ml,
            mmol,
            molarity_m,
            limiting: is_limiting,
        });
    }

    if !parsed.product.is_empty() {
        reagents.push(ReagentSpec {
            id: "PRODUCT".to_owned(),
            name: parsed.product.clone(),
            role: ReactionRole::Product,
            formula: None,
            cas: None,
            mw_g_mol: None,
            density_g_ml: None,
            equivalents: None,
            mass_mg: parsed.product_amount.as_deref().and_then(parse_mass_mg),
            volume_ml: None,
            mmol: None,
            molarity_m: None,
            limiting: false,
        });
    }

    let atmosphere = match setup_info.atmosphere.as_deref() {
        Some("n2") => Atmosphere::Nitrogen,
        Some("ar") => Atmosphere::Argon,
        Some("o2") => Atmosphere::Oxygen,
        Some("h2") => Atmosphere::Hydrogen,
        _ => Atmosphere::Air,
    };

    let vessel_desc = if has_setup {
        let base = lookup_vessel_phrase(&setup_info.vessel).unwrap_or(&setup_info.vessel);
        Some(base.to_owned())
    } else {
        None
    };

    let isolated_yield = if parsed.product_amount.is_some() || parsed.product_yield.is_some() {
        Some(YieldSpec {
            product_id: (!parsed.product.is_empty()).then(|| "PRODUCT".to_owned()),
            isolated_mg: parsed.product_amount.as_deref().and_then(parse_mass_mg),
            isolated_pct: parsed
                .product_yield
                .as_deref()
                .and_then(|s| s.trim_end_matches('%').trim().parse::<f64>().ok()),
            purity_pct: None,
        })
    } else {
        None
    };

    ProtocolIr {
        schema_version: SCHEMA_VERSION.to_owned(),
        title: if parsed.product.is_empty() {
            "Protocol DSL v5.5 Protocol".to_owned()
        } else {
            format!("Synthesis of {}", parsed.product)
        },
        vessel: vessel_desc,
        conditions: ConditionSpec {
            temperature_c: max_temp_c.or(Some(23.0)),
            duration_min: (total_min > 0.0).then_some(total_min),
            atmosphere: Some(atmosphere),
            solvent: primary_solvent,
            reflux,
            sealed: setup_info.sealed
                || matches!(
                    setup_info.vessel.to_ascii_lowercase().as_str(),
                    "bomb" | "parr" | "autoclave"
                ),
        },
        reagents,
        steps,
        isolated_yield,
    }
}

pub(super) fn is_reagent_header_key(key: &str) -> bool {
    if key == "PRODUCT" || key == "solv" {
        return true;
    }
    if let Some(rest) = key.strip_prefix('R') {
        return !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit());
    }
    if let Some(rest) = key.strip_prefix("solv") {
        return !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit());
    }
    false
}

pub(super) fn split_trailing_amounts(val: &str) -> (&str, Option<&str>) {
    let trimmed = val.trim();
    if !trimmed.ends_with(')') {
        return (trimmed, None);
    }
    let Some(open) = trimmed.rfind('(') else {
        return (trimmed, None);
    };
    let inside = &trimmed[open + 1..trimmed.len() - 1];
    // Only treat trailing parentheses as amounts if they contain a numeric quantity/unit or %
    let looks_like_amounts = inside.split(',').any(|p| {
        let p = p.trim();
        let lower = p.to_ascii_lowercase();
        lower.ends_with("mg")
            || lower.ends_with(" g")
            || lower.ends_with("kg")
            || lower.ends_with("ml")
            || lower.ends_with(" l")
            || lower.ends_with("mmol")
            || lower.ends_with("equiv")
            || lower.ends_with("eq.")
            || lower.ends_with(" m")
            || lower.ends_with('%')
            || lower.contains(" m in ")
    });
    if looks_like_amounts && open > 0 {
        (trimmed[..open].trim(), Some(&trimmed[open..]))
    } else {
        (trimmed, None)
    }
}

fn parse_product_amounts(amounts_raw: &str) -> (Option<String>, Option<String>) {
    let inner = amounts_raw
        .trim()
        .strip_prefix('(')
        .unwrap_or(amounts_raw.trim());
    let inner = inner.strip_suffix(')').unwrap_or(inner);
    let mut amount = None;
    let mut yield_pct = None;

    for part in inner.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if let Some(pct) = part.strip_suffix('%') {
            let num = pct.trim();
            if num.parse::<f64>().is_ok() {
                yield_pct = Some(format!("{num}%"));
                continue;
            }
        }
        if let Some((_, unit)) = split_num_and_rest(part) {
            let u = unit.to_ascii_lowercase();
            if matches!(u.as_str(), "mg" | "g" | "kg" | "\u{00B5}g" | "ml" | "l") {
                amount = Some(part.to_owned());
            }
        }
    }
    (amount, yield_pct)
}

pub(super) fn split_num_and_rest(s: &str) -> Option<(&str, &str)> {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut seen_digit = false;
    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
        if bytes[i].is_ascii_digit() {
            seen_digit = true;
        }
        i += 1;
    }
    if !seen_digit {
        return None;
    }
    let num = &s[..i];
    let rest = s[i..].trim();
    if rest.is_empty() {
        return None;
    }
    Some((num, rest))
}

fn is_vessel_size_token(tok: &str) -> bool {
    let lower = tok.to_ascii_lowercase();
    for suffix in ["ml", "dram", "l"] {
        if let Some(num) = lower.strip_suffix(suffix) {
            return !num.is_empty() && num.parse::<f64>().is_ok();
        }
    }
    false
}

pub(crate) fn is_pressure_token(tok: &str) -> bool {
    let lower = tok.to_ascii_lowercase();
    let Some((gas, rest)) = lower.split_once('-') else {
        return false;
    };
    if !matches!(gas, "h2" | "n2" | "o2" | "ar" | "co") {
        return false;
    }
    let (press_part, temp_part) = match rest.split_once('-') {
        Some((p, t)) => (p, Some(t)),
        None => (rest, None),
    };
    let valid_press = ["psi", "bar", "atm"].iter().any(|u| {
        press_part
            .strip_suffix(u)
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    });
    if !valid_press {
        return false;
    }
    match temp_part {
        None => true,
        Some(t) => t
            .strip_suffix('c')
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())),
    }
}

fn extract_phase_temp_c(phase: &str) -> Option<f64> {
    if let Some(rest) = phase
        .strip_prefix("warm-to-")
        .or_else(|| phase.strip_prefix("cool-to-"))
    {
        let head = rest.split('_').next().unwrap_or("");
        let cleaned = head.strip_prefix("--").map_or(head, |r| r);
        if head.starts_with("--") {
            return cleaned.parse::<f64>().ok().map(|v| -v);
        }
        return cleaned.parse::<f64>().ok();
    }
    for seg in phase.split('_') {
        if let Some(t) = seg.strip_prefix("temp") {
            if let Some(r) = t.strip_prefix("--") {
                return r.parse::<f64>().ok().map(|v| -v);
            }
            return t.parse::<f64>().ok();
        }
        if let Some(t) = seg.strip_prefix("microwave") {
            return t.parse::<f64>().ok();
        }
    }
    None
}

fn extract_phase_duration_min(phase: &str) -> Option<f64> {
    for seg in phase.split('_') {
        if seg == "overnight" {
            return Some(720.0);
        }
        if let Some(rest) = seg.strip_prefix("stir") {
            if let Some(h) = rest.strip_suffix("hr") {
                return h.parse::<f64>().ok().map(|v| v * 60.0);
            }
            if let Some(d) = rest.strip_suffix("days") {
                return d.parse::<f64>().ok().map(|v| v * 1440.0);
            }
            let m = rest.strip_suffix("min").unwrap_or(rest);
            return m.parse::<f64>().ok();
        }
    }
    None
}

fn extract_reagent_refs_in_phase(phase: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in phase.split('+') {
        let trimmed = part.trim().trim_start_matches('~');
        if let Some(inner) = trimmed.strip_prefix('[') {
            if let Some(first) = inner.split('-').next() {
                if first.starts_with('R') && first[1..].chars().all(|c| c.is_ascii_digit()) {
                    out.push(first.to_owned());
                }
            }
        } else {
            let base = trimmed.split('_').next().unwrap_or("");
            if base.starts_with('R')
                && base.len() > 1
                && base[1..].chars().all(|c| c.is_ascii_digit())
            {
                out.push(base.to_owned());
            }
        }
    }
    out
}

fn parse_mass_mg(s: &str) -> Option<f64> {
    let (num, unit) = split_num_and_rest(s.trim())?;
    let v = num.parse::<f64>().ok()?;
    match unit.to_ascii_lowercase().as_str() {
        "mg" => Some(v),
        "g" => Some(v * 1000.0),
        "kg" => Some(v * 1_000_000.0),
        "\u{00B5}g" | "ug" => Some(v * 0.001),
        _ => None,
    }
}

fn parse_volume_ml(s: &str) -> Option<f64> {
    let (num, unit) = split_num_and_rest(s.trim())?;
    let v = num.parse::<f64>().ok()?;
    match unit.to_ascii_lowercase().as_str() {
        "ml" => Some(v),
        "l" => Some(v * 1000.0),
        "\u{00B5}l" | "ul" => Some(v * 0.001),
        _ => None,
    }
}

fn parse_molarity_m(s: &str) -> Option<f64> {
    let (num, unit) = split_num_and_rest(s.trim())?;
    if unit.eq_ignore_ascii_case("m") || unit.to_ascii_lowercase().starts_with("m ") {
        return num.parse::<f64>().ok();
    }
    None
}
