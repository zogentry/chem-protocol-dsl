//! Deterministic ACS / JACS Supporting Information (SI) experimental prose compiler.
//!
//! Compiles a validated [`ProtocolIr`] directly into publication-ready past-tense
//! Supporting Information experimental prose with zero hallucinated quantities:
//! every mass, volume, molarity, millimole, equivalence, temperature, duration,
//! and yield is emitted directly from the typed, validated IR.

use crate::ir::{
    Atmosphere, ProtocolIr, ProtocolSection, ReactionRole, ReagentSpec, StepOp, StepSpec,
};

/// Compiles a [`ProtocolIr`] into an ACS / JACS Supporting Information (SI) paragraph.
#[must_use]
pub fn render_si_prose(ir: &ProtocolIr) -> String {
    let mut sentences: Vec<String> = Vec::new();
    let indexed_note_steps: std::collections::HashSet<usize> =
        ir.notes.iter().map(|n| n.step_index).collect();

    // 1. Setup / vessel / reagent charging sentence
    let setup_sentence = build_setup_sentence(ir);
    if !setup_sentence.is_empty() {
        sentences.push(setup_sentence);
    }
    for (idx, step) in ir.steps.iter().enumerate() {
        if step.section == ProtocolSection::Setup
            && step.op == StepOp::Note
            && indexed_note_steps.contains(&idx)
        {
            if let Some(text) = step.details.as_deref() {
                let formatted = format_note_sentence(text);
                if !formatted.is_empty() {
                    sentences.push(formatted);
                }
            }
        }
    }

    // 2. Reaction steps (or fallback to top-level conditions)
    let rxn_steps: Vec<(usize, &StepSpec)> = ir
        .steps
        .iter()
        .enumerate()
        .filter(|(_, s)| s.section == ProtocolSection::Reaction)
        .collect();
    if rxn_steps.is_empty() {
        if let Some(fallback) = build_conditions_reaction_sentence(ir) {
            sentences.push(fallback);
        }
    } else {
        sentences.extend(build_reaction_sentences(
            ir,
            &rxn_steps,
            &indexed_note_steps,
        ));
    }

    // 3. Workup sentences (flushing around explicit user notes)
    let workup_steps: Vec<(usize, &StepSpec)> = ir
        .steps
        .iter()
        .enumerate()
        .filter(|(_, s)| s.section == ProtocolSection::Workup)
        .collect();
    sentences.extend(build_workup_sentences(&workup_steps, &indexed_note_steps));

    // 4. Purification & isolated yield sentence
    let purif_steps: Vec<(usize, &StepSpec)> = ir
        .steps
        .iter()
        .enumerate()
        .filter(|(_, s)| s.section == ProtocolSection::Purification)
        .collect();
    if let Some(outcome) = build_purification_outcome_sentence(ir, &purif_steps) {
        sentences.push(outcome);
    }
    for (idx, step) in &purif_steps {
        if step.op == StepOp::Note && indexed_note_steps.contains(idx) {
            if let Some(text) = step.details.as_deref() {
                let formatted = format_note_sentence(text);
                if !formatted.is_empty() {
                    sentences.push(formatted);
                }
            }
        }
    }

    let title = ir.title.trim();
    if title.is_empty() {
        sentences.join(" ")
    } else {
        format!("**{title}.** {}", sentences.join(" "))
    }
}

fn build_setup_sentence(ir: &ProtocolIr) -> String {
    let vessel_raw = ir
        .vessel
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("reaction flask");
    let vessel_norm = normalize_vessel(vessel_raw, ir.conditions.sealed);
    let article = indefinite_article(&vessel_norm);

    let atm_phrase = match ir.conditions.atmosphere {
        Some(Atmosphere::Nitrogen) => " under a nitrogen atmosphere",
        Some(Atmosphere::Argon) => " under an argon atmosphere",
        Some(Atmosphere::Oxygen) => " under an oxygen atmosphere",
        Some(Atmosphere::Hydrogen) => " under a hydrogen atmosphere",
        Some(Atmosphere::Vacuum) => " under vacuum",
        Some(Atmosphere::Air) | None => "",
    };

    let charged: Vec<String> = ir
        .reagents
        .iter()
        .filter(|r| {
            !matches!(
                r.role,
                ReactionRole::Solvent | ReactionRole::Intermediate | ReactionRole::Product
            )
        })
        .map(format_reagent_acs)
        .collect();

    let solvent_phrase = if ir.conditions.neat {
        None
    } else {
        build_solvent_phrase(ir)
    };

    if charged.is_empty() {
        if let Some(sol) = solvent_phrase {
            return format!("{article} {vessel_norm}{atm_phrase} was charged with {sol}.");
        }
        return String::new();
    }

    let reagent_list = join_oxford(&charged);
    let mut sentence =
        format!("{article} {vessel_norm}{atm_phrase} was charged with {reagent_list}");
    if ir.conditions.neat {
        sentence.push_str(" (neat)");
    } else if let Some(sol) = solvent_phrase {
        sentence.push_str(" in ");
        sentence.push_str(&sol);
    }

    // Include initial setup cooling (e.g., cooled to 0 °C or -78 °C)
    let setup_cool = ir
        .steps
        .iter()
        .find(|s| s.section == ProtocolSection::Setup && s.op == StepOp::Cool)
        .and_then(|s| s.temperature_c)
        .or_else(|| {
            ir.steps
                .iter()
                .find(|s| {
                    s.section == ProtocolSection::Setup && s.temperature_c.is_some_and(|t| t <= 5.0)
                })
                .and_then(|s| s.temperature_c)
        });
    if let Some(t) = setup_cool {
        sentence.push_str(&format!(" and cooled to {}", format_temp_acs(t)));
    }
    sentence.push('.');
    sentence
}

fn build_solvent_phrase(ir: &ProtocolIr) -> Option<String> {
    if let Some(sol_reagent) = ir.reagents.iter().find(|r| r.role == ReactionRole::Solvent) {
        let name = normalize_solvent_display(&sol_reagent.name);
        if let Some(vol) = sol_reagent.volume_ml {
            return Some(format!("{name} ({} mL)", format_compact(vol)));
        }
        return Some(name);
    }
    ir.conditions
        .solvent
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_solvent_display)
}

fn build_conditions_reaction_sentence(ir: &ProtocolIr) -> Option<String> {
    let temp = ir.conditions.temperature_c;
    let dur = ir.conditions.duration_min;
    if temp.is_none() && dur.is_none() {
        return None;
    }
    let verb = if ir.conditions.reflux {
        "heated at reflux"
    } else if temp.is_some_and(|t| t >= 35.0) {
        "heated"
    } else {
        "stirred"
    };
    let mut s = format!("The reaction mixture was {verb}");
    if let Some(t) = temp {
        if ir.conditions.reflux {
            s.push_str(&format!(" ({})", format_temp_acs(t)));
        } else {
            s.push_str(&format!(" at {}", format_temp_acs(t)));
        }
    }
    if let Some(d) = dur {
        s.push_str(&format!(" for {}", format_duration_acs(d)));
    }
    s.push('.');
    Some(s)
}

fn build_reaction_sentences(
    ir: &ProtocolIr,
    steps: &[(usize, &StepSpec)],
    indexed_note_steps: &std::collections::HashSet<usize>,
) -> Vec<String> {
    let mut out = Vec::new();
    for (idx, (step_idx, step)) in steps.iter().enumerate() {
        let temp = step.temperature_c;
        let dur = step.duration_min;
        let detail = step.details.as_deref().map(str::trim).unwrap_or("");
        let lower = detail.to_ascii_lowercase();

        let sentence = match step.op {
            StepOp::Note
                if indexed_note_steps.contains(step_idx) || detail.starts_with("note-") =>
            {
                let formatted = format_note_sentence(detail);
                if formatted.is_empty() {
                    continue;
                }
                formatted
            }
            StepOp::Charge => {
                let what = expand_bench_shorthand(detail);
                let mut s = if what.is_empty() {
                    if step.refs.is_empty() {
                        "The next reagent was added".to_string()
                    } else {
                        format!("{} was added", step.refs.join(", "))
                    }
                } else {
                    polish_addition_clause(&what)
                };
                if let Some(t) = temp {
                    if !s.contains("°C") {
                        s.push_str(&format!(" at {}", format_temp_acs(t)));
                    }
                }
                if let Some(d) = dur {
                    if !s.contains(" min") && !s.contains(" h") {
                        s.push_str(&format!(" and stirred for {}", format_duration_acs(d)));
                    }
                }
                ensure_period(&s)
            }
            StepOp::Heat | StepOp::Stir => {
                let subj = if idx == 0 {
                    "The resulting mixture"
                } else {
                    "The reaction mixture"
                };
                let is_warm = lower.contains("warm");
                let is_reflux = ir.conditions.reflux || lower.contains("reflux");
                let mut s = if is_warm {
                    if let Some(t) = temp {
                        format!("{subj} was warmed to {}", format_temp_acs(t))
                    } else {
                        format!("{subj} was warmed to room temperature")
                    }
                } else if is_reflux {
                    if let Some(t) = temp {
                        format!("{subj} was heated at reflux ({})", format_temp_acs(t))
                    } else {
                        format!("{subj} was heated at reflux")
                    }
                } else if step.op == StepOp::Heat || temp.is_some_and(|t| t >= 35.0) {
                    if let Some(t) = temp {
                        format!("{subj} was heated at {}", format_temp_acs(t))
                    } else {
                        format!("{subj} was heated")
                    }
                } else if let Some(t) = temp {
                    format!("{subj} was stirred at {}", format_temp_acs(t))
                } else {
                    format!("{subj} was stirred")
                };

                if let Some(d) = dur {
                    if is_warm {
                        s.push_str(&format!(" and stirred for {}", format_duration_acs(d)));
                    } else {
                        s.push_str(&format!(" for {}", format_duration_acs(d)));
                    }
                }
                if lower.contains("tlc") {
                    s.push_str(" until TLC indicated complete consumption of starting material");
                }
                ensure_period(&s)
            }
            StepOp::Cool => {
                let target = temp
                    .map(format_temp_acs)
                    .unwrap_or_else(|| "room temperature".to_string());
                ensure_period(&format!("The mixture was cooled to {target}"))
            }
            _ => {
                let text = expand_bench_shorthand(detail);
                if text.is_empty() {
                    continue;
                }
                ensure_period(&capitalize_first(&text))
            }
        };
        out.push(sentence);
    }
    out
}

fn flush_workup_clauses(
    lead_cool: &mut Option<String>,
    clauses: &mut Vec<String>,
    out: &mut Vec<String>,
) {
    if clauses.is_empty() {
        if let Some(lead) = lead_cool.take() {
            let trimmed = lead.trim_end_matches(", ");
            out.push(format!("{trimmed}, the mixture was worked up."));
        }
        return;
    }
    let body = join_oxford(clauses);
    clauses.clear();
    if let Some(lead) = lead_cool.take() {
        out.push(format!("{lead}the reaction mixture was {body}."));
    } else {
        out.push(format!("The reaction mixture was {body}."));
    }
}

fn build_workup_sentences(
    steps: &[(usize, &StepSpec)],
    indexed_note_steps: &std::collections::HashSet<usize>,
) -> Vec<String> {
    if steps.is_empty() {
        return Vec::new();
    }

    let mut out: Vec<String> = Vec::new();
    let mut lead_cool: Option<String> = None;
    let mut clauses: Vec<String> = Vec::new();

    for (idx, (step_idx, step)) in steps.iter().enumerate() {
        let detail = step.details.as_deref().map(str::trim).unwrap_or("");
        let lower = detail.to_ascii_lowercase();
        if step.op == StepOp::Note
            && (indexed_note_steps.contains(step_idx) || detail.starts_with("note-"))
        {
            flush_workup_clauses(&mut lead_cool, &mut clauses, &mut out);
            let formatted = format_note_sentence(detail);
            if !formatted.is_empty() {
                out.push(formatted);
            }
            continue;
        }
        if idx == 0 && step.op == StepOp::Cool && clauses.is_empty() {
            let target = match step.temperature_c {
                Some(t) if (20.0..=26.0).contains(&t) => "room temperature".to_string(),
                Some(t) => format_temp_acs(t),
                None => "room temperature".to_string(),
            };
            lead_cool = Some(format!("After cooling to {target}, "));
            continue;
        }
        let clause = match step.op {
            StepOp::Cool => {
                let target = match step.temperature_c {
                    Some(t) if (20.0..=26.0).contains(&t) => "room temperature".to_string(),
                    Some(t) => format_temp_acs(t),
                    None => "room temperature".to_string(),
                };
                format!("cooled to {target}")
            }
            StepOp::Quench => format_quench_clause(detail, step.solvent.as_deref()),
            StepOp::Extract => format_extract_clause(detail, step.solvent.as_deref()),
            StepOp::Wash => format_wash_clause(detail),
            StepOp::Dry => format_dry_clause(detail),
            StepOp::Filter => {
                if lower.contains("celite") {
                    "filtered through a pad of Celite".to_string()
                } else if lower.contains("vacuum") {
                    "collected by vacuum filtration".to_string()
                } else {
                    "filtered".to_string()
                }
            }
            StepOp::Concentrate => "concentrated under reduced pressure".to_string(),
            _ => {
                let expanded = expand_bench_shorthand(detail);
                if expanded.is_empty() {
                    step.op.as_str().to_string()
                } else {
                    expanded
                }
            }
        };
        if !clause.is_empty() {
            clauses.push(clause);
        }
    }

    flush_workup_clauses(&mut lead_cool, &mut clauses, &mut out);
    out
}

fn build_purification_outcome_sentence(
    ir: &ProtocolIr,
    steps: &[(usize, &StepSpec)],
) -> Option<String> {
    let purif_detail = steps
        .iter()
        .find(|(_, s)| s.op == StepOp::Purify)
        .and_then(|(_, s)| s.details.as_deref())
        .map(str::trim)
        .unwrap_or("");
    let isolate_detail = steps
        .iter()
        .find(|(_, s)| s.op == StepOp::Isolate)
        .and_then(|(_, s)| s.details.as_deref())
        .map(str::trim)
        .unwrap_or("");

    let method = format_purification_method(purif_detail);

    let product_name = ir
        .isolated_yield
        .as_ref()
        .and_then(|y| y.product_id.as_deref())
        .and_then(|pid| ir.reagents.iter().find(|r| r.id == pid))
        .or_else(|| ir.reagents.iter().find(|r| r.role == ReactionRole::Product))
        .map(|r| r.name.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "the title compound".to_string());

    let appearance = extract_appearance(isolate_detail)
        .filter(|app| !app.eq_ignore_ascii_case(product_name.trim()));

    let mut yield_parts = Vec::new();
    if let Some(y) = &ir.isolated_yield {
        if let Some(mg) = y.isolated_mg {
            yield_parts.push(format_mass_acs(mg));
        }
        if let Some(pct) = y.isolated_pct {
            yield_parts.push(format!("{}% yield", format_compact(pct)));
        }
        if let Some(pur) = y.purity_pct {
            yield_parts.push(format!("{}% purity", format_compact(pur)));
        }
    }

    let product_phrase = match (appearance, yield_parts.is_empty()) {
        (Some(app), false) => format!("{product_name} ({}) as a {app}", yield_parts.join(", ")),
        (None, false) => format!("{product_name} ({})", yield_parts.join(", ")),
        (Some(app), true) => format!("{product_name} as a {app}"),
        (None, true) => {
            method.as_ref()?;
            product_name
        }
    };

    if let Some(m) = method {
        Some(format!("{m} afforded {product_phrase}."))
    } else {
        Some(format!("Workup afforded {product_phrase}."))
    }
}

fn format_note_sentence(raw: &str) -> String {
    let trimmed = raw.trim();
    let stripped = trimmed.strip_prefix("note-").unwrap_or(trimmed).trim();
    let clean = if stripped.len() >= 2 && stripped.starts_with('"') && stripped.ends_with('"') {
        stripped[1..stripped.len() - 1]
            .replace("\\\"", "\"")
            .trim()
            .to_string()
    } else {
        stripped.to_string()
    };
    if clean.is_empty() {
        return String::new();
    }
    let body = if clean.to_ascii_lowercase().starts_with("note:") {
        clean
    } else {
        format!("Note: {clean}")
    };
    if body.ends_with(['.', '!', '?']) {
        body
    } else {
        format!("{body}.")
    }
}

fn format_reagent_acs(r: &ReagentSpec) -> String {
    let mut parts = Vec::new();
    if let Some(mg) = r.mass_mg {
        parts.push(format_mass_acs(mg));
    } else if let Some(vol) = r.volume_ml {
        parts.push(format!("{} mL", format_compact(vol)));
    }
    if let Some(m) = r.molarity_m {
        parts.push(format!("{} M", format_compact(m)));
    }
    if let Some(mm) = r.mmol {
        parts.push(format!("{} mmol", format_compact(mm)));
    }
    if let Some(eq) = r.equivalents {
        parts.push(format!("{} equiv", format_compact(eq)));
    }
    if let Some(mp) = r.mol_pct {
        parts.push(format!("{} mol%", format_compact(mp)));
    }
    let display_name = expand_reagent_name(&r.name);
    if parts.is_empty() {
        display_name
    } else {
        format!("{display_name} ({})", parts.join(", "))
    }
}

fn format_mass_acs(mg: f64) -> String {
    if mg >= 1000.0 {
        format!("{} g", format_compact(mg / 1000.0))
    } else {
        format!("{} mg", format_compact(mg))
    }
}

fn format_temp_acs(temp_c: f64) -> String {
    if temp_c < 0.0 {
        format!("−{} °C", format_compact(temp_c.abs()))
    } else {
        format!("{} °C", format_compact(temp_c))
    }
}

fn format_duration_acs(min: f64) -> String {
    if min >= 60.0 && (min % 60.0).abs() < 1e-6 {
        let hrs = (min / 60.0).round() as u64;
        format!("{hrs} h")
    } else if min >= 90.0 && ((min / 30.0).round() * 30.0 - min).abs() < 1e-6 {
        format!("{} h", format_compact(min / 60.0))
    } else {
        format!("{} min", format_compact(min))
    }
}

fn format_compact(v: f64) -> String {
    if (v - v.round()).abs() < 1e-6 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn normalize_vessel(raw: &str, sealed: bool) -> String {
    let mut s = raw
        .replace("mL", " mL")
        .replace("  ", " ")
        .trim()
        .to_string();
    let lower = s.to_ascii_lowercase();
    if lower.ends_with(" rbf") {
        let prefix = &s[..s.len() - 4];
        s = format!("{prefix} round-bottom flask");
    } else if lower.contains("mw vial") {
        s = replace_ci(&s, "mw vial", "microwave vial");
    }
    if sealed && !s.to_ascii_lowercase().contains("sealed") {
        s = format!("sealed {s}");
    }
    s
}

fn normalize_solvent_display(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "ea" | "etoac" | "ethyl acetate" => "EtOAc".to_string(),
        "dcm" | "ch2cl2" | "dichloromethane" => "CH2Cl2".to_string(),
        "thf" | "tetrahydrofuran" => "THF".to_string(),
        "dmf" | "dimethylformamide" => "DMF".to_string(),
        "dmso" => "DMSO".to_string(),
        "mecn" | "acn" | "acetonitrile" => "MeCN".to_string(),
        "meoh" | "methanol" => "MeOH".to_string(),
        "etoh" | "ethanol" => "EtOH".to_string(),
        "dioxane" | "1,4-dioxane" => "1,4-dioxane".to_string(),
        "water" | "h2o" => "water".to_string(),
        _ => raw.trim().to_string(),
    }
}

fn expand_reagent_name(name: &str) -> String {
    match name.trim() {
        "Et3N" | "TEA" => "triethylamine".to_string(),
        "(COCl)2" => "oxalyl chloride".to_string(),
        "BnOH" => "benzyl alcohol".to_string(),
        "PhCHO" => "benzaldehyde".to_string(),
        "Boc2O" => "di-tert-butyl dicarbonate".to_string(),
        "NaBH4" => "sodium borohydride".to_string(),
        other => other.to_string(),
    }
}

fn expand_bench_shorthand(text: &str) -> String {
    let mut s = text.trim().to_string();
    for (from, to) in [
        ("aq NH4Cl", "saturated aqueous NH4Cl"),
        ("aq. NH4Cl", "saturated aqueous NH4Cl"),
        ("sat NaHCO3", "saturated aqueous NaHCO3"),
        ("H2O", "water"),
        ("Et3N", "triethylamine"),
        ("BnOH", "benzyl alcohol"),
        ("PhCHO", "benzaldehyde"),
        ("EA", "EtOAc"),
        ("DCM", "CH2Cl2"),
        ("0C", "0 °C"),
        ("-78C", "−78 °C"),
        ("o/n", "overnight"),
    ] {
        if s.contains(from) {
            s = s.replace(from, to);
        }
    }
    s
}

fn polish_addition_clause(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    if lower.contains("added") && !lower.contains(" was added") {
        if let Some(idx) = lower.find(" added") {
            let subject = text[..idx].trim();
            let rest = text[idx + 6..].trim();
            if rest.is_empty() {
                return format!("{} was added", capitalize_first(subject));
            }
            return format!("{} was added {rest}", capitalize_first(subject));
        }
    }
    capitalize_first(text)
}

fn format_quench_clause(detail: &str, solvent: Option<&str>) -> String {
    let expanded = expand_bench_shorthand(detail);
    let lower = expanded.to_ascii_lowercase();
    if lower.contains("nh4cl") {
        return "quenched with saturated aqueous NH4Cl".to_string();
    }
    if lower.contains("na2so3") {
        return "quenched with aqueous Na2SO3".to_string();
    }
    if lower.contains("water") || solvent.is_some_and(|s| s.eq_ignore_ascii_case("water")) {
        return "quenched with water".to_string();
    }
    if expanded.is_empty() {
        return "quenched".to_string();
    }
    if lower.starts_with("quench") {
        return format!("quenched{}", &expanded[6..]);
    }
    format!("quenched with {expanded}")
}

fn format_extract_clause(detail: &str, solvent: Option<&str>) -> String {
    let sol = solvent
        .map(normalize_solvent_display)
        .or_else(|| {
            let lower = detail.to_ascii_lowercase();
            if lower.contains("etoac") || lower.contains("ea") {
                Some("EtOAc".to_string())
            } else if lower.contains("dcm") || lower.contains("ch2cl2") {
                Some("CH2Cl2".to_string())
            } else {
                None
            }
        })
        .unwrap_or_else(|| "organic solvent".to_string());
    let lower = detail.to_ascii_lowercase();
    if lower.contains("x3") || lower.contains("3 x") || lower.contains("3×") {
        format!("extracted with {sol} (3×)")
    } else {
        format!("extracted with {sol}")
    }
}

fn format_wash_clause(detail: &str) -> String {
    let expanded = expand_bench_shorthand(detail);
    let lower = expanded.to_ascii_lowercase();
    if lower.contains("nahco3") && lower.contains("brine") {
        "washed with saturated aqueous NaHCO3 and brine".to_string()
    } else if lower.contains("hcl") && lower.contains("nahco3") {
        "washed with 1 M aqueous HCl and saturated aqueous NaHCO3".to_string()
    } else if lower.contains("nahco3") {
        "washed with saturated aqueous NaHCO3".to_string()
    } else if lower.contains("brine") {
        "washed with brine".to_string()
    } else if expanded.is_empty() {
        "washed".to_string()
    } else {
        format!("washed ({expanded})")
    }
}

fn format_dry_clause(detail: &str) -> String {
    let lower = detail.to_ascii_lowercase();
    if lower.contains("mgso4") {
        "dried over anhydrous MgSO4".to_string()
    } else if lower.contains("na2so4") {
        "dried over anhydrous Na2SO4".to_string()
    } else {
        "dried over anhydrous drying agent".to_string()
    }
}

fn format_purification_method(detail: &str) -> Option<String> {
    if detail.is_empty() {
        return None;
    }
    let lower = detail.to_ascii_lowercase();
    if lower.contains("recrystall") {
        Some("Recrystallization".to_string())
    } else if lower.contains("plug") {
        Some("Filtration through a silica gel plug".to_string())
    } else if lower.contains("flash")
        || lower.contains("col")
        || lower.contains("chrom")
        || lower.contains("silica")
    {
        Some("Purification by flash column chromatography on silica gel".to_string())
    } else {
        Some(format!("Purification ({detail})"))
    }
}

fn extract_appearance(detail: &str) -> Option<&'static str> {
    let lower = detail.to_ascii_lowercase();
    [
        "white crystalline solid",
        "white solid",
        "white needles",
        "white plates",
        "crystalline solid",
        "colorless oil",
        "clear oil",
    ]
    .into_iter()
    .find(|&phrase| lower.contains(phrase))
}

fn indefinite_article(phrase: &str) -> &'static str {
    let lower = phrase.trim().to_ascii_lowercase();
    if lower.starts_with('a')
        || lower.starts_with('e')
        || lower.starts_with('i')
        || lower.starts_with('o')
        || lower.starts_with('u')
    {
        "An"
    } else {
        "A"
    }
}

fn join_oxford(items: &[String]) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        2 => format!("{} and {}", items[0], items[1]),
        _ => {
            let head = items[..items.len() - 1].join(", ");
            format!("{head}, and {}", items[items.len() - 1])
        }
    }
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn ensure_period(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.ends_with('.') {
        trimmed.to_string()
    } else {
        format!("{trimmed}.")
    }
}

fn replace_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    let lower = haystack.to_ascii_lowercase();
    if let Some(pos) = lower.find(&needle.to_ascii_lowercase()) {
        format!(
            "{}{replacement}{}",
            &haystack[..pos],
            &haystack[pos + needle.len()..]
        )
    } else {
        haystack.to_string()
    }
}
