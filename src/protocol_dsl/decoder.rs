//! Thesis/SI-quality Protocol DSL v5.5 -> prose compiler.

use super::parser::{
    is_intermediate_key, is_r_ref, is_solv_ref, parse_dsl, phase_is_inline_monitor, AzeotropeSpec,
    ConcentrateSpec, DistillSpec, DslStepTokens, DurationSpec, ElectrolysisMode, LightSpec,
    ParsedReagentEntry, PurificationInfo, PurificationLoading, PurificationMethod,
    ReactionDelivery, ReactionModifier, ReactionPhase, ReactionTemp, ReactionToken,
    SetupAtmosphere, SetupInfo, SonicateSpec, StockBracketSpec, WorkupOp, WorkupToken,
};
use super::phrases::{
    apply_subscripts, capitalize, format_solvent_name, format_temperature, indefinite_article,
    is_known_insoluble, lookup_drying_agent, lookup_product_form, lookup_quench_reagent,
    lookup_vessel_phrase, serialize_list,
};
use crate::units::{format_compact_f64, Equivalence, MolesMmol};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Reagent table entry used to enrich decoded prose with stoichiometry and phase info.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReagentTableEntry {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mmol: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equiv: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mol_pct: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concentration: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Optional explicit phase hint: `"soluble"`, `"insoluble"`, or `"stock"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
}

/// Optional formatting configuration for [`decode_dsl`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecoderOptions {
    pub include_amounts: bool,
    pub include_equiv: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product_yield: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compound_number: Option<String>,
}

/// Decode a Protocol DSL v5.5/v5.6 string into thesis/SI-quality experimental prose.
pub fn decode_dsl(
    dsl: &str,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    options: &DecoderOptions,
) -> Result<String, String> {
    if dsl.trim().is_empty() {
        return Err("DSL input must be a non-empty string".to_owned());
    }
    Ok(generate_prose_internal(dsl, reagent_table, options))
}

/// Decode a Protocol DSL v5.5/v5.6 string, automatically extracting amounts from either
/// the supplied reagent table OR parenthesized amounts in the `REAGENTS:` header.
pub fn decode_dsl_with_table(
    dsl: &str,
    table_entries: &[ReagentTableEntry],
    options: &DecoderOptions,
) -> Result<String, String> {
    let mut table = BTreeMap::new();
    let parsed = parse_dsl(dsl);

    // Seed from DSL header amounts (self-contained Protocol DSL v5.5/v5.6 mode)
    for (ref_key, entry) in parsed.reagents.iter().chain(parsed.intermediates.iter()) {
        let is_solv = ref_key.starts_with("solv");
        let te = ReagentTableEntry {
            name: entry.name.clone(),
            amount: entry
                .amount
                .as_ref()
                .map(|v| v.raw.clone())
                .or_else(|| entry.volume.as_ref().map(|v| v.raw.clone())),
            mmol: entry
                .mmol
                .as_ref()
                .and_then(|v| v.value)
                .map(MolesMmol::get),
            equiv: entry
                .equiv
                .as_ref()
                .and_then(|v| v.value)
                .map(Equivalence::get),
            mol_pct: entry.mol_pct.as_ref().map(|v| v.raw.clone()),
            concentration: entry.concentration.as_ref().map(|v| v.raw.clone()),
            role: is_solv.then(|| "solvent".to_owned()),
            phase: None,
        };
        if te.amount.is_some()
            || te.mmol.is_some()
            || te.equiv.is_some()
            || te.mol_pct.is_some()
            || te.concentration.is_some()
        {
            table.insert(ref_key.clone(), te.clone());
            table.insert(entry.name.clone(), te);
        }
    }

    // Overlay caller-supplied reagent table rows using independent role counters
    let mut reagent_idx = 0usize;
    let mut solvent_idx = 0usize;
    for entry in table_entries {
        if entry.name.is_empty() {
            continue;
        }
        let role_lower = entry.role.as_deref().map(str::to_ascii_lowercase);
        if role_lower.as_deref() == Some("product") {
            table.insert("PRODUCT".to_owned(), entry.clone());
            table.insert(entry.name.clone(), entry.clone());
            continue;
        }
        let key = if role_lower.as_deref() == Some("solvent") {
            solvent_idx += 1;
            format!("solv{solvent_idx}")
        } else {
            reagent_idx += 1;
            format!("R{reagent_idx}")
        };
        table.insert(key, entry.clone());
        table.insert(entry.name.clone(), entry.clone());
    }

    let mut opts = options.clone();
    if !table.is_empty() {
        opts.include_amounts = true;
    }
    if opts.product_yield.is_none() {
        opts.product_yield = match (&parsed.product_amount, &parsed.product_yield) {
            (Some(amt), Some(yld)) => Some(format!("{}, {} yield", amt.raw, yld.raw)),
            (Some(amt), None) => Some(amt.raw.clone()),
            (None, Some(yld)) => Some(format!("{} yield", yld.raw)),
            (None, None) => None,
        };
    }

    decode_dsl(dsl, &table, &opts)
}

/// Replace generic placeholders (`"starting material"`, `"SM"`, `"the solvent"`, `"the product"`)
/// in decoded prose using actual compound names from a reagent table.
#[must_use]
pub fn rehydrate_prose(prose: &str, table_entries: &[ReagentTableEntry]) -> String {
    let mut product_name: Option<&str> = None;
    let mut sm_name: Option<&str> = None;
    let mut solvent_name: Option<&str> = None;

    for e in table_entries {
        if e.name.is_empty() {
            continue;
        }
        match e.role.as_deref() {
            Some("product") => product_name = Some(&e.name),
            Some("starting") => sm_name = Some(&e.name),
            Some("solvent") => solvent_name = Some(&e.name),
            _ => {}
        }
    }

    let mut result = prose.to_owned();
    if let Some(sm) = sm_name {
        result = replace_word_case_insensitive(&result, "starting material", sm);
        result = replace_word_exact(&result, "the SM", sm);
        result = replace_word_exact(&result, "SM", sm);
    }
    if let Some(solv) = solvent_name {
        result = replace_word_case_insensitive(&result, "the solvent", solv);
    }
    if let Some(pdt) = product_name {
        result = replace_word_case_insensitive(&result, "the product", pdt);
        result = replace_word_case_insensitive(&result, "desired product", pdt);
    }
    result
}

// ============================================================================
// CORE GENERATION PIPELINE
// ============================================================================

fn generate_prose_internal(
    dsl: &str,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    options: &DecoderOptions,
) -> String {
    let mut parsed = parse_dsl(dsl);
    expand_markers_in_reagents(&mut parsed.reagents, reagent_table);
    expand_markers_in_reagents(&mut parsed.intermediates, reagent_table);
    if let Some(resolved_pdt) = resolve_marker(&parsed.product, reagent_table) {
        parsed.product = resolved_pdt;
    }

    // Merge intermediates into lookup map so INTERMEDIATE/INT# resolve seamlessly everywhere
    let mut all_reagents = parsed.reagents.clone();
    for (k, v) in &parsed.intermediates {
        all_reagents.entry(k.clone()).or_insert_with(|| v.clone());
    }

    // Build merged lookup table (header amounts + caller table)
    let mut effective_table = reagent_table.clone();
    let mut header_had_amounts = false;
    for (ref_key, entry) in &all_reagents {
        if entry.amount.is_some()
            || entry.volume.is_some()
            || entry.mmol.is_some()
            || entry.equiv.is_some()
            || entry.mol_pct.is_some()
            || entry.concentration.is_some()
        {
            header_had_amounts = true;
            effective_table
                .entry(ref_key.clone())
                .or_insert_with(|| ReagentTableEntry {
                    name: entry.name.clone(),
                    amount: entry
                        .amount
                        .as_ref()
                        .map(|v| v.raw.clone())
                        .or_else(|| entry.volume.as_ref().map(|v| v.raw.clone())),
                    mmol: entry
                        .mmol
                        .as_ref()
                        .and_then(|v| v.value)
                        .map(MolesMmol::get),
                    equiv: entry
                        .equiv
                        .as_ref()
                        .and_then(|v| v.value)
                        .map(Equivalence::get),
                    mol_pct: entry.mol_pct.as_ref().map(|v| v.raw.clone()),
                    concentration: entry.concentration.as_ref().map(|v| v.raw.clone()),
                    role: ref_key.starts_with("solv").then(|| "solvent".to_owned()),
                    phase: None,
                });
        }
    }
    let include_amounts = options.include_amounts || header_had_amounts;

    let mut eff_options = options.clone();
    if eff_options.product_yield.is_none() {
        eff_options.product_yield = match (&parsed.product_amount, &parsed.product_yield) {
            (Some(amt), Some(yld)) => Some(format!("{}, {} yield", amt.raw, yld.raw)),
            (Some(amt), None) => Some(amt.raw.clone()),
            (None, Some(yld)) => Some(format!("{} yield", yld.raw)),
            (None, None) => None,
        };
    }

    let mut paragraphs: Vec<String> = Vec::new();
    let mut current_setup: Option<SetupInfo> = None;
    let mut is_first_reaction = true;

    for step in &parsed.steps {
        match &step.tokens {
            DslStepTokens::Setup(setup_step) => {
                current_setup = Some(setup_step.info.clone());
            }
            DslStepTokens::Notes(notes_step) => {
                for note in &notes_step.notes {
                    let formatted = format_note_prose(note);
                    if !formatted.is_empty() {
                        paragraphs.push(formatted);
                    }
                }
            }
            DslStepTokens::Reaction(rxn_step) => {
                let reaction_phases: Vec<&ReactionPhase> = rxn_step
                    .phases
                    .iter()
                    .filter(|p| !phase_is_inline_monitor(p))
                    .collect();
                if is_first_reaction {
                    let setup = current_setup.take().unwrap_or_else(|| SetupInfo {
                        vessel: "vessel".to_owned(),
                        ..SetupInfo::default()
                    });
                    emit_first_reaction(
                        &setup,
                        &reaction_phases,
                        &all_reagents,
                        &effective_table,
                        include_amounts,
                        &mut paragraphs,
                    );
                    is_first_reaction = false;
                } else {
                    paragraphs.push("\u{00B6}".to_owned());
                    if let Some(setup) = current_setup.take() {
                        if has_vessel_context(&setup) || setup.atmosphere.is_some() || setup.neat {
                            emit_first_reaction(
                                &setup,
                                &reaction_phases,
                                &all_reagents,
                                &effective_table,
                                include_amounts,
                                &mut paragraphs,
                            );
                            continue;
                        }
                    }
                    let sents = generate_reaction_prose(
                        &reaction_phases,
                        &all_reagents,
                        &effective_table,
                        include_amounts,
                        0,
                    );
                    paragraphs.extend(sents);
                }
            }
            DslStepTokens::Workup(wu_step) => {
                let sents = generate_workup_prose(
                    &wu_step.tokens,
                    &all_reagents,
                    &effective_table,
                    include_amounts,
                );
                paragraphs.extend(sents);
            }
            DslStepTokens::Purification(purif_step) => {
                let sents = generate_purification_prose(
                    &purif_step.info,
                    &all_reagents,
                    &parsed.product,
                    &eff_options,
                );
                paragraphs.extend(sents);
            }
        }
    }

    paragraphs
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .split(' ')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" \u{00B6} ", "\n\n")
        .replace("\u{00B6} ", "\n\n")
        .trim()
        .to_owned()
}

#[derive(Debug, Default)]
struct ReactionModifiers {
    phase: Option<&'static str>,
    neat: bool,
    temp: Option<String>,
    temp_change: Option<(bool, ReactionTemp, Option<DurationSpec>)>,
    delivery: Option<String>,
    microwave_temp: Option<String>,
    sonicate: Option<SonicateSpec>,
    duration: Option<DurationSpec>,
    until_endpoint: Option<String>,
}

impl ReactionModifiers {
    fn apply_slice(&mut self, modifiers: &[ReactionModifier]) {
        for m in modifiers {
            match m {
                ReactionModifier::Solution => self.phase = Some("soln"),
                ReactionModifier::Suspension => self.phase = Some("susp"),
                ReactionModifier::Neat => self.neat = true,
                ReactionModifier::TempChange {
                    is_cool,
                    target,
                    duration,
                } => {
                    self.temp_change = Some((*is_cool, target.clone(), duration.clone()));
                }
                ReactionModifier::Temp(ReactionTemp::Microwave(pv)) => {
                    self.microwave_temp = Some(pv.raw.clone());
                }
                ReactionModifier::Temp(t) => {
                    self.temp = Some(t.format_prose());
                }
                ReactionModifier::Sonicate(son) => {
                    self.sonicate = Some(son.clone());
                }
                ReactionModifier::Until(ep) => {
                    self.until_endpoint = Some(ep.clone());
                }
                ReactionModifier::Delivery(deliv) => {
                    self.delivery = Some(deliv.format_prose());
                }
                ReactionModifier::Duration(dur) => {
                    self.duration = Some(dur.clone());
                }
                ReactionModifier::Raw(_) => {}
            }
        }
    }
}

fn has_vessel_context(setup: &SetupInfo) -> bool {
    setup.dried
        || setup.sealed
        || setup.vessel_size.is_some()
        || setup.anode.is_some()
        || setup.cathode.is_some()
        || !setup.extras.is_empty()
        || !setup.descriptors.is_empty()
        || setup.pressure.is_some()
        || matches!(
            setup.vessel.to_ascii_lowercase().as_str(),
            "schlenk"
                | "bomb"
                | "parr"
                | "autoclave"
                | "nmrtube"
                | "nmr-tube"
                | "pressure-flask"
                | "erlenmeyer"
                | "2nf"
                | "3nf"
                | "beaker"
                | "tube"
                | "test-tube"
                | "microcentrifuge"
                | "undivided-cell"
                | "divided-cell"
        )
}

fn modifiers_have_unmergeable(modifiers: &[ReactionModifier]) -> bool {
    modifiers.iter().any(|m| {
        matches!(
            m,
            ReactionModifier::Temp(_)
                | ReactionModifier::Sonicate(_)
                | ReactionModifier::Until(_)
                | ReactionModifier::TempChange { .. }
        )
    })
}

fn has_unmergeable_modifier(phase: &ReactionPhase) -> bool {
    if phase.tokens.len() != 1 {
        return false;
    }
    match &phase.tokens[0] {
        ReactionToken::Stock { modifiers, .. }
        | ReactionToken::ReagentRef { modifiers, .. }
        | ReactionToken::IntermediateRef { modifiers, .. }
        | ReactionToken::SolventRef { modifiers, .. }
        | ReactionToken::Crude { modifiers, .. }
        | ReactionToken::Neat { modifiers, .. }
        | ReactionToken::ModifiersOnly { modifiers, .. }
        | ReactionToken::Reflux { modifiers, .. } => modifiers_have_unmergeable(modifiers),
        ReactionToken::TempChange { .. }
        | ReactionToken::Photochem { .. }
        | ReactionToken::Electrochem { .. }
        | ReactionToken::Note { .. }
        | ReactionToken::Sparge { .. }
        | ReactionToken::Quench { .. }
        | ReactionToken::Treat { .. } => true,
        _ => false,
    }
}

fn format_stock_spec(
    spec: &StockBracketSpec,
    dry: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> String {
    let solv_raw = spec.solvent.trim_start_matches('~');
    let conc = spec
        .concentration
        .as_deref()
        .filter(|c| !c.eq_ignore_ascii_case("unspec"));
    let reag_name =
        expand_reagent_with_amount(&spec.reagent_ref, reagents, reagent_table, include_amounts);
    let solv_fmt = solv_raw
        .split('/')
        .map(|s| expand_solvent(s.trim_start_matches('~'), reagents, Some(reagent_table)))
        .collect::<Vec<_>>()
        .join("/");
    let label = format_stock_label(&reag_name, conc, &solv_fmt);
    format!("{dry}{label}")
}

fn phase_is_pure_neat(phase: &ReactionPhase) -> bool {
    !phase.tokens.is_empty()
        && phase
            .tokens
            .iter()
            .all(|t| matches!(t, ReactionToken::Neat { .. }))
}

fn emit_first_reaction(
    setup: &SetupInfo,
    reaction_phases: &[&ReactionPhase],
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
    paragraphs: &mut Vec<String>,
) {
    let mut mods = ReactionModifiers {
        neat: setup.neat,
        ..ReactionModifiers::default()
    };
    let mut solvent: Option<String> = None;
    let mut reagent_names: Vec<String> = Vec::new();
    let mut phase_notes: Vec<String> = Vec::new();

    // Handle `REACTION_neat | R1+R2_temp100;` by folding the leading `neat` phase into phase 1
    let mut start_idx = 0usize;
    if reaction_phases.len() >= 2
        && reaction_phases
            .first()
            .is_some_and(|p| phase_is_pure_neat(p))
    {
        mods.neat = true;
        for tok in &reaction_phases[0].tokens {
            if let ReactionToken::Neat { modifiers, .. } = tok {
                mods.apply_slice(modifiers);
            }
        }
        start_idx = 1;
    }

    if let Some(first_phase) = reaction_phases.get(start_idx) {
        for tok in &first_phase.tokens {
            match tok {
                ReactionToken::Note { text, .. } => {
                    phase_notes.push(text.clone());
                }
                ReactionToken::Neat { modifiers, .. } => {
                    mods.neat = true;
                    mods.apply_slice(modifiers);
                }
                ReactionToken::Stock {
                    anhydrous,
                    bracket,
                    modifiers,
                    ..
                } => {
                    mods.apply_slice(modifiers);
                    let dry = if *anhydrous { "anhydrous " } else { "" };
                    if let Some(spec) = bracket {
                        reagent_names.push(format_stock_spec(
                            spec,
                            dry,
                            reagents,
                            reagent_table,
                            include_amounts,
                        ));
                    }
                }
                ReactionToken::SolventRef {
                    solvent_refs,
                    anhydrous,
                    modifiers,
                    ..
                } => {
                    mods.apply_slice(modifiers);
                    let dry = if *anhydrous { "anhydrous " } else { "" };
                    if solvent_refs.len() == 1 {
                        let solv_name = expand_solvent_with_amount(
                            &solvent_refs[0],
                            reagents,
                            reagent_table,
                            include_amounts,
                        );
                        solvent = Some(format!("{dry}{solv_name}"));
                    } else {
                        let joined = solvent_refs
                            .iter()
                            .map(|s| expand_solvent(s, reagents, Some(reagent_table)))
                            .collect::<Vec<_>>()
                            .join("/");
                        solvent = Some(format!("{dry}{joined}"));
                    }
                }
                ReactionToken::Crude { modifiers, .. } => {
                    mods.apply_slice(modifiers);
                    reagent_names.push("the crude material".to_owned());
                }
                ReactionToken::ReagentRef {
                    reagent_ref,
                    anhydrous,
                    modifiers,
                    ..
                } => {
                    mods.apply_slice(modifiers);
                    let dry = if *anhydrous { "anhydrous " } else { "" };
                    let expanded = expand_reagent_with_amount(
                        reagent_ref,
                        reagents,
                        reagent_table,
                        include_amounts,
                    );
                    reagent_names.push(format!("{dry}{expanded}"));
                }
                ReactionToken::IntermediateRef {
                    intermediate_ref,
                    anhydrous,
                    modifiers,
                    ..
                } => {
                    mods.apply_slice(modifiers);
                    let dry = if *anhydrous { "anhydrous " } else { "" };
                    let expanded = expand_reagent_with_amount(
                        intermediate_ref,
                        reagents,
                        reagent_table,
                        include_amounts,
                    );
                    reagent_names.push(format!("{dry}{expanded}"));
                }
                ReactionToken::ModifiersOnly { modifiers, .. }
                | ReactionToken::Reflux { modifiers, .. }
                | ReactionToken::NamedReagent { modifiers, .. } => {
                    mods.apply_slice(modifiers);
                }
                ReactionToken::TempChange {
                    is_cool,
                    target: Some(t),
                    duration,
                    ..
                } => {
                    mods.temp_change = Some((*is_cool, t.clone(), duration.clone()));
                }
                _ => {}
            }
        }
    }

    let atmos = setup.atmosphere.as_ref();
    let second_phase = reaction_phases.get(start_idx + 1).copied();
    let vessel_clean = is_clean_vessel(setup);
    let vessel_adds_context = has_vessel_context(setup);
    let compound_focused =
        !reagent_names.is_empty() && solvent.is_some() && !(vessel_clean && vessel_adds_context);
    let first_has_action = mods.duration.is_some()
        || mods.microwave_temp.is_some()
        || mods.sonicate.is_some()
        || mods.temp_change.is_some()
        || mods.until_endpoint.is_some()
        || !phase_notes.is_empty();

    let should_merge_stock = second_phase
        .is_some_and(|p| is_stock_solution_addition(p) && !has_unmergeable_modifier(p))
        && compound_focused
        && !first_has_action;
    let should_merge_simple = !should_merge_stock
        && second_phase
            .is_some_and(|p| is_simple_reagent_addition(p) && !has_unmergeable_modifier(p))
        && compound_focused
        && !first_has_action;

    let mut skip_second = false;

    if should_merge_stock {
        let first_part = generate_first_sentence(
            setup,
            &reagent_names,
            solvent.as_deref(),
            mods.neat,
            mods.temp.as_deref(),
            atmos,
            mods.phase,
            reagent_table,
            false,
            false,
        );
        let (stock_text, dur) = format_stock_solution_for_merge(
            second_phase.unwrap(),
            reagents,
            reagent_table,
            include_amounts,
        );
        paragraphs.push(format!("{first_part} {stock_text}"));
        if let Some(d) = dur {
            if d == "overnight" {
                paragraphs.push("The reaction mixture was stirred overnight.".to_owned());
            } else {
                paragraphs.push(format!("The reaction mixture was stirred for {d}."));
            }
        }
        skip_second = true;
    } else if should_merge_simple {
        let first_part = generate_first_sentence(
            setup,
            &reagent_names,
            solvent.as_deref(),
            mods.neat,
            mods.temp.as_deref(),
            atmos,
            mods.phase,
            reagent_table,
            false,
            false,
        );
        let (simple_text, dur) = format_simple_reagent_for_merge(
            second_phase.unwrap(),
            reagents,
            reagent_table,
            include_amounts,
        );
        paragraphs.push(format!("{first_part} {simple_text}"));
        if let Some(d) = dur {
            if d == "overnight" {
                paragraphs.push("The reaction mixture was stirred overnight.".to_owned());
            } else {
                paragraphs.push(format!("The reaction mixture was stirred for {d}."));
            }
        }
        skip_second = true;
    } else {
        let mut first = generate_first_sentence(
            setup,
            &reagent_names,
            solvent.as_deref(),
            mods.neat,
            mods.temp.as_deref(),
            atmos,
            mods.phase,
            reagent_table,
            false,
            compound_focused,
        );
        if let Some(deliv) = &mods.delivery {
            first.push_str(&format!(" {deliv}"));
        }
        first.push('.');
        paragraphs.push(first);
    }

    for note in &setup.notes {
        let formatted = format_note_prose(note);
        if !formatted.is_empty() {
            paragraphs.push(formatted);
        }
    }

    if let Some((is_cool, target, dur)) = &mods.temp_change {
        paragraphs.push(format_temp_change_sentence(
            *is_cool,
            Some(target),
            dur.as_ref(),
            "The solution",
        ));
    }

    // Emit pressure / sparge / freeze-pump-thaw / evacuation / azeotrope setup sentences
    if let Some(press) = &setup.pressure {
        paragraphs.push(press.format_sentence());
    }
    for extra in &setup.extras {
        if extra.starts_with("evacuated") || extra.starts_with("placed in") {
            paragraphs.push(format!("The vessel was {extra}."));
        } else if extra.starts_with("azeotropically") || extra == "sonicated" {
            paragraphs.push(format!("The mixture was {extra}."));
        } else if extra.starts_with("sparged") || extra.starts_with("degassed") {
            paragraphs.push(format!("The solution was {extra}."));
        }
    }

    if let Some(son) = &mods.sonicate {
        paragraphs.push(format!("The mixture was {}.", son.format_clause()));
    }

    if let Some(mw_temp) = mods.microwave_temp {
        let mut s = format!(
            "The reaction mixture was heated under microwave irradiation at {}",
            format_temperature(&mw_temp)
        );
        if let Some(dur) = &mods.duration {
            match dur {
                DurationSpec::Overnight => s.push_str(" overnight"),
                other => s.push_str(&format!(" for {}", other.format_prose())),
            }
        }
        if let Some(ep) = &mods.until_endpoint {
            s.push_str(&format!(" until {ep}"));
        }
        s.push('.');
        paragraphs.push(s);
    } else if let Some(dur) = &mods.duration {
        let ep_suffix = mods
            .until_endpoint
            .as_deref()
            .map(|ep| format!(" until {ep}"))
            .unwrap_or_default();
        match dur {
            DurationSpec::Overnight => paragraphs.push(format!(
                "The reaction mixture was stirred overnight{ep_suffix}."
            )),
            other => paragraphs.push(format!(
                "The reaction mixture was stirred for {}{ep_suffix}.",
                other.format_prose()
            )),
        }
    } else if let Some(ep) = &mods.until_endpoint {
        if mods.sonicate.is_none() {
            paragraphs.push(format!("The reaction mixture was stirred until {ep}."));
        }
    }

    for note in &phase_notes {
        let formatted = format_note_prose(note);
        if !formatted.is_empty() {
            paragraphs.push(formatted);
        }
    }

    let skip = start_idx + if skip_second { 2 } else { 1 };
    let remaining = generate_reaction_prose(
        reaction_phases,
        reagents,
        reagent_table,
        include_amounts,
        skip,
    );
    paragraphs.extend(remaining);
}

#[allow(clippy::too_many_arguments)]
fn generate_first_sentence(
    setup: &SetupInfo,
    reagent_names: &[String],
    solvent: Option<&str>,
    is_neat: bool,
    temp: Option<&str>,
    atmos: Option<&SetupAtmosphere>,
    phase_modifier: Option<&str>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    add_period: bool,
    standalone: bool,
) -> String {
    let vessel_phrase = generate_vessel_phrase(setup);

    let mut phase = "solution";
    if phase_modifier == Some("susp") {
        phase = "suspension";
    } else if phase_modifier == Some("soln") {
        phase = "solution";
    } else if let (Some(first_reag), Some(_)) = (reagent_names.first(), solvent) {
        let base_name = first_reag.split(" (").next().unwrap_or(first_reag);
        let table_insoluble = reagent_table
            .get(base_name)
            .and_then(|e| e.phase.as_deref())
            == Some("insoluble");
        if table_insoluble || is_known_insoluble(base_name) {
            phase = "suspension";
        }
    }

    let vessel_clean = is_clean_vessel(setup);
    let vessel_adds_context = has_vessel_context(setup);

    let mut sentence = if !reagent_names.is_empty() && solvent.is_some() {
        let solv = solvent.unwrap_or("");
        if vessel_clean && vessel_adds_context {
            let mut s = format!(
                "To {vessel_phrase} was added {} followed by {solv}",
                reagent_names[0]
            );
            if reagent_names.len() > 1 {
                let rest = serialize_list(&reagent_names[1..]);
                let verb = if reagent_names.len() > 2 {
                    "were"
                } else {
                    "was"
                };
                s.push_str(&format!(". {} {verb} added", capitalize(&rest)));
            }
            s
        } else if standalone {
            let list = serialize_list(reagent_names);
            let verb = if reagent_names.len() > 1 {
                "were"
            } else {
                "was"
            };
            let action = if phase == "suspension" {
                "suspended"
            } else {
                "dissolved"
            };
            format!("{} {verb} {action} in {solv}", capitalize(&list))
        } else {
            let list = serialize_list(reagent_names);
            format!("To a {phase} of {list} in {solv}")
        }
    } else if !reagent_names.is_empty() {
        let list = serialize_list(reagent_names);
        let neat_suffix = if is_neat { " neat" } else { "" };
        if vessel_clean && vessel_adds_context {
            format!("To {vessel_phrase} was added {list}{neat_suffix}")
        } else if is_neat {
            let verb = if reagent_names.len() > 1 {
                "were combined"
            } else {
                "was reacted"
            };
            format!("{} {verb} neat", capitalize(&list))
        } else {
            format!("{} was added", capitalize(&list))
        }
    } else if let Some(solv) = solvent {
        if vessel_clean && vessel_adds_context {
            format!("To {vessel_phrase} was added {solv}")
        } else {
            format!("{} was added", capitalize(solv))
        }
    } else if vessel_clean {
        format!("To {vessel_phrase}")
    } else {
        "To a flask".to_owned()
    };

    if let Some(t) = temp {
        sentence.push_str(&format!(" at {t}"));
    }
    if let Some(a) = atmos {
        sentence.push_str(&format!(" under {}", a.format_prose()));
    }
    if add_period {
        sentence.push('.');
    }
    sentence
}

fn generate_reaction_prose(
    phases: &[&ReactionPhase],
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
    skip_count: usize,
) -> Vec<String> {
    let mut sentences = Vec::new();
    let slice = if skip_count < phases.len() {
        &phases[skip_count..]
    } else {
        &[]
    };

    for phase in slice {
        if phase.tokens.is_empty() {
            continue;
        }
        if phase.tokens.len() > 1 {
            emit_multi_reagent_addition(
                phase,
                reagents,
                reagent_table,
                include_amounts,
                &mut sentences,
            );
            continue;
        }

        match &phase.tokens[0] {
            ReactionToken::Note { text, .. } => {
                let formatted = format_note_prose(text);
                if !formatted.is_empty() {
                    sentences.push(formatted);
                }
            }
            ReactionToken::Neat { modifiers, .. } => {
                let mut mods = ReactionModifiers::default();
                mods.apply_slice(modifiers);
                if let Some(dur) = &mods.duration {
                    let tp = mods
                        .temp
                        .as_deref()
                        .map(|t| format!(" at {t}"))
                        .unwrap_or_default();
                    match dur {
                        DurationSpec::Overnight => sentences.push(format!(
                            "The neat reaction mixture was stirred{tp} overnight."
                        )),
                        other => sentences.push(format!(
                            "The neat reaction mixture was stirred{tp} for {}.",
                            other.format_prose()
                        )),
                    }
                } else if let Some(t) = &mods.temp {
                    sentences.push(format!("The neat reaction mixture was maintained at {t}."));
                }
            }
            ReactionToken::Electrochem {
                mode,
                charge_f,
                temp,
                duration,
                until,
                ..
            } => {
                sentences.push(format_electrochem_sentence(
                    mode.as_ref(),
                    *charge_f,
                    temp.as_ref(),
                    duration.as_ref(),
                    until.as_deref(),
                ));
            }
            ReactionToken::PurgeGas { gas, .. } => {
                sentences.push(format!(
                    "The reaction vessel was purged with {}.",
                    gas.format_prose()
                ));
            }
            ReactionToken::Filter { medium: None, .. } => {
                sentences.push("The mixture was filtered.".to_owned());
            }
            ReactionToken::Filter {
                medium: Some(med), ..
            } => {
                if med == "celite" {
                    sentences.push("The mixture was filtered through a pad of Celite.".to_owned());
                }
            }
            ReactionToken::Concentration { temp: None, .. } => {
                sentences.push("The mixture was concentrated.".to_owned());
            }
            ReactionToken::Concentration { temp: Some(t), .. } => {
                sentences.push(format!(
                    "The mixture was concentrated at {}.",
                    t.format_prose()
                ));
            }
            ReactionToken::Photochem {
                light,
                sparge,
                duration,
                ..
            } => {
                sentences.push(format_photochem_sentence(
                    light.as_ref(),
                    sparge.as_ref(),
                    duration.as_ref(),
                ));
            }
            ReactionToken::Sparge {
                gas,
                duration,
                until,
                ..
            } => {
                let mut sent = format!(
                    "The reaction mixture was sparged with {}",
                    gas.format_prose()
                );
                if let Some(ep) = until {
                    sent.push_str(&format!(" until {ep}"));
                }
                if let Some(dur) = duration {
                    match dur {
                        DurationSpec::Overnight => sent.push_str(" overnight"),
                        other => sent.push_str(&format!(" for {}", other.format_prose())),
                    }
                }
                sent.push('.');
                sentences.push(sent);
            }
            ReactionToken::Quench {
                target,
                duration,
                until,
                ..
            } => {
                let qname = expand_aqueous_token(target, reagents);
                let mut sent = format!("The reaction was quenched with {qname}");
                if let Some(ep) = until {
                    sent.push_str(&format!(" until {ep}"));
                }
                if let Some(dur) = duration {
                    match dur {
                        DurationSpec::Overnight => sent.push_str(" and stirred overnight"),
                        other => {
                            sent.push_str(&format!(" and stirred for {}", other.format_prose()))
                        }
                    }
                }
                sent.push('.');
                sentences.push(sent);
            }
            ReactionToken::Treat {
                target,
                sonicate,
                duration,
                until,
                ..
            } => {
                sentences.push(format_treat_sentence_parts(
                    target,
                    sonicate.as_ref(),
                    duration.as_ref(),
                    until.as_deref(),
                    reagents,
                    reagent_table,
                    include_amounts,
                ));
            }
            ReactionToken::Load { support, .. } => {
                let lower = support.to_ascii_lowercase();
                let sup = match lower.as_str() {
                    "celite" => "Celite",
                    "silica" => "silica gel",
                    _ => support.as_str(),
                };
                sentences.push(format!("The crude material was loaded onto {sup}."));
            }
            ReactionToken::Store { target, .. } => {
                let temp = format_temperature(target);
                sentences.push(format!("The mixture was stored at {temp}."));
            }
            ReactionToken::Dilute { target, .. } => {
                let diluent = expand_solvent(target, reagents, Some(reagent_table));
                sentences.push(format!("The mixture was diluted with {diluent}."));
            }
            ReactionToken::Reflux { modifiers, .. } => {
                let dur = modifiers.iter().find_map(|m| match m {
                    ReactionModifier::Duration(d) => Some(d),
                    _ => None,
                });
                match dur {
                    Some(DurationSpec::Overnight) => {
                        sentences.push(
                            "The reaction mixture was heated at reflux overnight.".to_owned(),
                        );
                    }
                    Some(d) => {
                        sentences.push(format!(
                            "The reaction mixture was heated at reflux for {}.",
                            d.format_prose()
                        ));
                    }
                    None => {
                        sentences.push("The reaction mixture was heated at reflux.".to_owned());
                    }
                }
            }
            ReactionToken::ModifiersOnly {
                modifiers,
                has_leading_underscore,
                ..
            } => {
                if !has_leading_underscore && modifiers.len() == 1 {
                    match &modifiers[0] {
                        ReactionModifier::Until(_) => continue,
                        ReactionModifier::Temp(ReactionTemp::Microwave(pv)) => {
                            sentences.push(format!(
                                "The reaction mixture was heated under microwave irradiation at {}.",
                                format_temperature(&pv.raw)
                            ));
                        }
                        ReactionModifier::Sonicate(spec) => {
                            sentences.push(format!("The mixture was {}.", spec.format_clause()));
                        }
                        ReactionModifier::Duration(DurationSpec::Overnight) => {
                            sentences
                                .push("The reaction mixture was stirred overnight.".to_owned());
                        }
                        ReactionModifier::Duration(d) => {
                            sentences.push(format!(
                                "The reaction mixture was stirred for {}.",
                                d.format_prose()
                            ));
                        }
                        _ => {}
                    }
                    continue;
                }

                let mut mods = ReactionModifiers::default();
                mods.apply_slice(modifiers);
                if let Some(mw_temp) = mods.microwave_temp {
                    let mut sent = format!(
                        "The reaction mixture was heated under microwave irradiation at {}",
                        format_temperature(&mw_temp)
                    );
                    if let Some(dur) = &mods.duration {
                        match dur {
                            DurationSpec::Overnight => sent.push_str(" overnight"),
                            other => sent.push_str(&format!(" for {}", other.format_prose())),
                        }
                    }
                    if let Some(ep) = &mods.until_endpoint {
                        sent.push_str(&format!(" until {ep}"));
                    }
                    sent.push('.');
                    sentences.push(sent);
                } else {
                    if let Some(son) = mods.sonicate {
                        sentences.push(format!("The mixture was {}.", son.format_clause()));
                    }
                    if let Some(dur) = mods.duration {
                        let tp = mods
                            .temp
                            .as_deref()
                            .map(|t| format!(" at {t}"))
                            .unwrap_or_default();
                        let ep = mods
                            .until_endpoint
                            .as_deref()
                            .map(|e| format!(" until {e}"))
                            .unwrap_or_default();
                        match dur {
                            DurationSpec::Overnight => {
                                sentences.push(format!(
                                    "The reaction mixture was stirred{tp} overnight{ep}."
                                ));
                            }
                            other => {
                                sentences.push(format!(
                                    "The reaction mixture was stirred{tp} for {}{ep}.",
                                    other.format_prose()
                                ));
                            }
                        }
                    } else if let Some(ep) = mods.until_endpoint {
                        let tp = mods
                            .temp
                            .as_deref()
                            .map(|t| format!(" at {t}"))
                            .unwrap_or_default();
                        sentences.push(format!("The reaction mixture was stirred{tp} until {ep}."));
                    } else if let Some(t) = mods.temp {
                        sentences.push(format!("The reaction mixture was maintained at {t}."));
                    }
                }
            }
            ReactionToken::TempChange {
                is_cool,
                target,
                duration,
                ..
            } => {
                sentences.push(format_temp_change_sentence(
                    *is_cool,
                    target.as_ref(),
                    duration.as_ref(),
                    "The reaction mixture",
                ));
            }
            ReactionToken::Stock {
                anhydrous,
                bracket,
                modifiers,
                ..
            } => {
                if let Some(stock_sents) = format_stock_solution_standalone(
                    *anhydrous,
                    bracket.as_ref(),
                    modifiers,
                    reagents,
                    reagent_table,
                    include_amounts,
                ) {
                    sentences.extend(stock_sents);
                }
            }
            tok @ (ReactionToken::ReagentRef { .. }
            | ReactionToken::IntermediateRef { .. }
            | ReactionToken::SolventRef { .. }
            | ReactionToken::Crude { .. }) => {
                emit_single_reagent_addition(
                    tok,
                    reagents,
                    reagent_table,
                    include_amounts,
                    &mut sentences,
                );
            }
            ReactionToken::Monitor { .. }
            | ReactionToken::InvalidChars(_)
            | ReactionToken::StrayNumber { .. }
            | ReactionToken::NamedReagent { .. }
            | ReactionToken::Raw(_) => {}
        }
    }

    sentences
}

fn format_azeotrope_op(
    spec: &AzeotropeSpec,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
) -> String {
    let solv = expand_solvent(&spec.solvent, reagents, None);
    let temp_str = spec
        .temperature
        .as_ref()
        .map(|pv| format!(" at {}", format_temperature(&pv.raw)))
        .unwrap_or_default();
    let rep = if spec.repeats > 1 {
        format!(" ({}\u{00D7})", spec.repeats)
    } else {
        String::new()
    };
    format!("concentrated and azeotroped with {solv}{temp_str}{rep}")
}

fn generate_workup_prose(
    tokens: &[WorkupToken],
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut extract_count: u64 = 0;
    let mut has_transfer = false;
    let mut transfer_solvent = String::new();
    let mut transfer_volume = String::new();
    let mut wash_ops: Vec<String> = Vec::new();
    let mut final_ops: Vec<String> = Vec::new();
    let mut in_sep_funnel = false;
    let mut had_transfer_or_wash = false;

    fn flush_transfer_and_washes(
        has_transfer: &mut bool,
        transfer_solvent: &mut String,
        transfer_volume: &mut String,
        wash_ops: &mut Vec<String>,
        sentences: &mut Vec<String>,
    ) {
        if !*has_transfer && wash_ops.is_empty() {
            return;
        }
        let mut parts = Vec::new();
        if *has_transfer {
            if transfer_solvent.is_empty() {
                parts.push("transferred to a separatory funnel".to_owned());
            } else {
                parts.push(format!(
                    "transferred to a separatory funnel with {transfer_solvent}{transfer_volume}"
                ));
            }
            *has_transfer = false;
            transfer_solvent.clear();
            transfer_volume.clear();
        }
        parts.append(wash_ops);
        if !parts.is_empty() {
            sentences.push(format!("The mixture was {}.", serialize_list(&parts)));
        }
    }

    fn flush_final_ops(
        final_ops: &mut Vec<String>,
        extract_count: u64,
        had_transfer_or_wash: bool,
        sentences: &mut Vec<String>,
    ) {
        if final_ops.is_empty() {
            return;
        }
        let subject = if extract_count > 1 {
            "The combined organic layers were"
        } else if extract_count == 1 || had_transfer_or_wash {
            "The organic layer was"
        } else {
            "The mixture was"
        };
        let drained = std::mem::take(final_ops);
        sentences.push(format!("{subject} {}.", serialize_list(&drained)));
    }

    #[allow(clippy::too_many_arguments)]
    fn flush_all(
        has_transfer: &mut bool,
        transfer_solvent: &mut String,
        transfer_volume: &mut String,
        wash_ops: &mut Vec<String>,
        final_ops: &mut Vec<String>,
        in_sep_funnel: &mut bool,
        extract_count: &mut u64,
        had_transfer_or_wash: &mut bool,
        sentences: &mut Vec<String>,
    ) {
        flush_transfer_and_washes(
            has_transfer,
            transfer_solvent,
            transfer_volume,
            wash_ops,
            sentences,
        );
        flush_final_ops(final_ops, *extract_count, *had_transfer_or_wash, sentences);
        *in_sep_funnel = false;
        *extract_count = 0;
        *had_transfer_or_wash = false;
    }

    for tok in tokens {
        match &tok.op {
            WorkupOp::None => continue,
            WorkupOp::Note(text) => {
                flush_all(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut final_ops,
                    &mut in_sep_funnel,
                    &mut extract_count,
                    &mut had_transfer_or_wash,
                    &mut sentences,
                );
                let formatted = format_note_prose(text);
                if !formatted.is_empty() {
                    sentences.push(formatted);
                }
            }
            WorkupOp::TempChange {
                is_cool,
                target,
                duration,
            } => {
                flush_all(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut final_ops,
                    &mut in_sep_funnel,
                    &mut extract_count,
                    &mut had_transfer_or_wash,
                    &mut sentences,
                );
                sentences.push(format_temp_change_sentence(
                    *is_cool,
                    Some(target),
                    duration.as_ref(),
                    "The mixture",
                ));
            }
            WorkupOp::Quench {
                reagent,
                volume,
                duration,
                until,
            } => {
                flush_all(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut final_ops,
                    &mut in_sep_funnel,
                    &mut extract_count,
                    &mut had_transfer_or_wash,
                    &mut sentences,
                );
                let expanded = expand_aqueous_token(reagent, reagents);
                let vol = volume
                    .as_ref()
                    .map(|v| format!(" ({})", v.raw))
                    .unwrap_or_default();
                let mut sent = format!("The reaction was quenched with {expanded}{vol}");
                if let Some(ep) = until {
                    sent.push_str(&format!(" until {ep}"));
                }
                if let Some(d) = duration {
                    match d {
                        DurationSpec::Overnight => sent.push_str(" and stirred overnight"),
                        other => {
                            sent.push_str(&format!(" and stirred for {}", other.format_prose()))
                        }
                    }
                }
                sent.push('.');
                sentences.push(sent);
            }
            WorkupOp::Dilute { solvent, volume } => {
                flush_all(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut final_ops,
                    &mut in_sep_funnel,
                    &mut extract_count,
                    &mut had_transfer_or_wash,
                    &mut sentences,
                );
                let solv = expand_solvent(solvent, reagents, Some(reagent_table));
                let vol = volume
                    .as_ref()
                    .map(|v| format!(" ({})", v.raw))
                    .unwrap_or_default();
                sentences.push(format!("The mixture was diluted with {solv}{vol}."));
            }
            WorkupOp::Treat {
                target,
                sonicate,
                duration,
                until,
            } => {
                flush_all(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut final_ops,
                    &mut in_sep_funnel,
                    &mut extract_count,
                    &mut had_transfer_or_wash,
                    &mut sentences,
                );
                if target == "charcoal" {
                    sentences.push("The mixture was treated with activated charcoal.".to_owned());
                } else {
                    sentences.push(format_treat_sentence_parts(
                        target,
                        sonicate.as_ref(),
                        duration.as_ref(),
                        until.as_deref(),
                        reagents,
                        reagent_table,
                        include_amounts,
                    ));
                }
            }
            WorkupOp::Charcoal => {
                flush_all(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut final_ops,
                    &mut in_sep_funnel,
                    &mut extract_count,
                    &mut had_transfer_or_wash,
                    &mut sentences,
                );
                sentences.push("The mixture was treated with activated charcoal.".to_owned());
            }
            WorkupOp::Transfer {
                destination,
                volume,
            } => {
                flush_final_ops(
                    &mut final_ops,
                    extract_count,
                    had_transfer_or_wash,
                    &mut sentences,
                );
                has_transfer = true;
                had_transfer_or_wash = true;
                in_sep_funnel = true;
                if matches!(
                    destination.to_ascii_lowercase().as_str(),
                    "sepfunnel" | "sep"
                ) {
                    transfer_solvent.clear();
                    transfer_volume.clear();
                } else {
                    transfer_solvent = expand_solvent(destination, reagents, Some(reagent_table));
                    transfer_volume = volume
                        .as_ref()
                        .map(|v| format!(" ({})", v.raw))
                        .unwrap_or_default();
                }
            }
            WorkupOp::Store { target, duration } => {
                flush_all(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut final_ops,
                    &mut in_sep_funnel,
                    &mut extract_count,
                    &mut had_transfer_or_wash,
                    &mut sentences,
                );
                let place = if target.ends_with(['C', 'c'])
                    || matches!(target.to_ascii_lowercase().as_str(), "rt" | "roomtemp")
                {
                    format_temperature(target)
                } else {
                    target.replace('-', " ")
                };
                let mut sent = format!("The mixture was stored at {place}");
                if let Some(d) = duration {
                    match d {
                        DurationSpec::Overnight => sent.push_str(" overnight"),
                        other => sent.push_str(&format!(" for {}", other.format_prose())),
                    }
                }
                sent.push('.');
                sentences.push(sent);
            }
            WorkupOp::Extract {
                solvent,
                volume,
                repeats,
            } => {
                flush_transfer_and_washes(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut sentences,
                );
                flush_final_ops(
                    &mut final_ops,
                    extract_count,
                    had_transfer_or_wash,
                    &mut sentences,
                );
                match solvent {
                    None => {
                        extract_count = extract_count.max(1);
                        in_sep_funnel = true;
                        sentences.push("The reaction mixture was extracted.".to_owned());
                    }
                    Some(solv_tok) => {
                        let solv = expand_solvent(solv_tok, reagents, Some(reagent_table));
                        extract_count = *repeats;
                        in_sep_funnel = true;
                        let vol_phrase = format_vol_and_repeat(
                            volume.as_ref().map(|v| v.raw.as_str()),
                            *repeats,
                        );
                        sentences.push(format!(
                            "The reaction mixture was extracted with {solv}{vol_phrase}."
                        ));
                    }
                }
            }
            WorkupOp::Partition {
                phases: Some((aq_raw, org_raw)),
            } => {
                flush_transfer_and_washes(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut sentences,
                );
                flush_final_ops(
                    &mut final_ops,
                    extract_count,
                    had_transfer_or_wash,
                    &mut sentences,
                );
                let aq = expand_aqueous_token(aq_raw, reagents);
                let org = expand_solvent(org_raw, reagents, Some(reagent_table));
                sentences.push(format!(
                    "The reaction mixture was partitioned between {aq} and {org}."
                ));
                extract_count = 1;
                in_sep_funnel = true;
            }
            WorkupOp::Partition { phases: None } => {}
            WorkupOp::Wash {
                reagent,
                volume,
                repeats,
            } => {
                flush_final_ops(
                    &mut final_ops,
                    extract_count,
                    had_transfer_or_wash,
                    &mut sentences,
                );
                let expanded = expand_aqueous_token(reagent, reagents);
                let vol_phrase =
                    format_vol_and_repeat(volume.as_ref().map(|v| v.raw.as_str()), *repeats);
                if in_sep_funnel {
                    wash_ops.push(format!("washed with {expanded}{vol_phrase}"));
                    had_transfer_or_wash = true;
                } else {
                    sentences.push(format!(
                        "The mixture was washed with {expanded}{vol_phrase}."
                    ));
                }
            }
            WorkupOp::Dry(opt_agent) => {
                flush_transfer_and_washes(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut sentences,
                );
                let agent_clean = opt_agent.as_deref().unwrap_or("");
                let agent = lookup_drying_agent(agent_clean)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        if agent_clean.is_empty() {
                            "Na\u{2082}SO\u{2084}".to_owned()
                        } else {
                            apply_subscripts(agent_clean)
                        }
                    });
                final_ops.push(format!("dried over {agent}"));
            }
            WorkupOp::Filter(opt_medium) => {
                flush_transfer_and_washes(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut sentences,
                );
                let phrase = match opt_medium {
                    None => "filtered".to_owned(),
                    Some(medium) if medium.eq_ignore_ascii_case("celite") => {
                        "filtered through a pad of Celite".to_owned()
                    }
                    Some(medium) => format!("filtered through {medium}"),
                };
                final_ops.push(phrase);
            }
            WorkupOp::Concentrate(opt_spec) => {
                flush_transfer_and_washes(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut sentences,
                );
                match opt_spec {
                    None => final_ops.push("concentrated".to_owned()),
                    Some(ConcentrateSpec::Azeotrope(az)) => {
                        final_ops.push(format_azeotrope_op(az, reagents));
                    }
                    Some(ConcentrateSpec::Temperature(pv)) => {
                        final_ops.push(format!("concentrated at {}", format_temperature(&pv.raw)));
                    }
                }
            }
            WorkupOp::Azeotrope(spec) => {
                flush_transfer_and_washes(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut sentences,
                );
                final_ops.push(format_azeotrope_op(spec, reagents));
            }
            WorkupOp::PhAdjust(val) => {
                flush_all(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut final_ops,
                    &mut in_sep_funnel,
                    &mut extract_count,
                    &mut had_transfer_or_wash,
                    &mut sentences,
                );
                let t = val.trim();
                let clean = t
                    .strip_prefix("pH")
                    .or_else(|| t.strip_prefix("ph"))
                    .unwrap_or(t)
                    .trim_start_matches('-');
                sentences.push(format!("The mixture was adjusted to pH {clean}."));
            }
            WorkupOp::SaltNaCl => {
                flush_all(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut final_ops,
                    &mut in_sep_funnel,
                    &mut extract_count,
                    &mut had_transfer_or_wash,
                    &mut sentences,
                );
                sentences.push("The aqueous layer was saturated with solid NaCl.".to_owned());
            }
            WorkupOp::Triturate(solv_raw) => {
                flush_all(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut final_ops,
                    &mut in_sep_funnel,
                    &mut extract_count,
                    &mut had_transfer_or_wash,
                    &mut sentences,
                );
                let solv = expand_solvent(solv_raw, reagents, Some(reagent_table));
                sentences.push(format!("The residue was triturated with {solv}."));
            }
            WorkupOp::Precipitate(solv_raw) => {
                flush_all(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut final_ops,
                    &mut in_sep_funnel,
                    &mut extract_count,
                    &mut had_transfer_or_wash,
                    &mut sentences,
                );
                let solv = expand_solvent(solv_raw, reagents, Some(reagent_table));
                sentences.push(format!("The product was precipitated from {solv}."));
            }
            WorkupOp::Raw(_) => {
                flush_all(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut final_ops,
                    &mut in_sep_funnel,
                    &mut extract_count,
                    &mut had_transfer_or_wash,
                    &mut sentences,
                );
            }
        }
    }

    flush_all(
        &mut has_transfer,
        &mut transfer_solvent,
        &mut transfer_volume,
        &mut wash_ops,
        &mut final_ops,
        &mut in_sep_funnel,
        &mut extract_count,
        &mut had_transfer_or_wash,
        &mut sentences,
    );

    sentences
}

fn format_distillation_spec(spec: &DistillSpec) -> String {
    let mut base = if spec.is_vacuum {
        "Purification was accomplished by vacuum distillation".to_owned()
    } else {
        "Purification was accomplished by distillation".to_owned()
    };

    if let Some(bp) = &spec.bp_range {
        base.push_str(&format!(" (bp {bp} \u{00B0}C)"));
        return base;
    }

    let temp_opt = spec
        .temperature
        .as_ref()
        .map(|pv| format_temperature(&pv.raw));
    let press_opt = spec.pressure.map(|p| p.to_string());

    match (temp_opt, press_opt) {
        (Some(t), Some(p)) => base.push_str(&format!(" (bp {t}, {p})")),
        (Some(t), None) => base.push_str(&format!(" (bp {t})")),
        (None, Some(p)) => base.push_str(&format!(" ({p})")),
        (None, None) => {}
    }
    base
}

fn normalize_label_for_cmp(s: &str) -> String {
    s.trim()
        .to_ascii_lowercase()
        .replace(['-', '_'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_non_appearance_product_tag(
    app: &str,
    product_name: &str,
    compound_number: Option<&str>,
) -> bool {
    let trimmed = app.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("unknown") {
        return true;
    }
    let app_norm = normalize_label_for_cmp(trimmed);
    if !product_name.trim().is_empty() && app_norm == normalize_label_for_cmp(product_name) {
        return true;
    }
    if let Some(num) = compound_number {
        if !num.trim().is_empty() && app_norm == normalize_label_for_cmp(num) {
            return true;
        }
    }
    let has_physical_form = trimmed.split('-').any(|seg| {
        lookup_product_form(seg).is_some()
            || matches!(
                seg.to_ascii_lowercase().as_str(),
                "wax"
                    | "needles"
                    | "plates"
                    | "syrup"
                    | "gel"
                    | "paste"
                    | "resin"
                    | "glass"
                    | "amorphous"
                    | "flakes"
                    | "prisms"
                    | "granules"
                    | "crude"
            )
    });
    if has_physical_form {
        return false;
    }
    // Compound numbers like `3`, `2a`, `4.21`, `3a-1`, `S1`, `S12a`, `compound-3`
    let starts_with_digit = trimmed.chars().next().is_some_and(|c| c.is_ascii_digit());
    if starts_with_digit
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '\''))
    {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    for prefix in ["compound-", "cpd-", "cmpd-", "product-", "entry-"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.chars().any(|c| c.is_ascii_digit()) {
                return true;
            }
        }
    }
    // Single-letter + digits SI labels like `S1`, `S3a`, `P2`
    let mut chars = trimmed.chars();
    if let (Some(first), Some(second)) = (chars.next(), chars.next()) {
        if first.is_ascii_alphabetic()
            && second.is_ascii_digit()
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '.')
        {
            return true;
        }
    }
    false
}

fn generate_purification_prose(
    purif: &PurificationInfo,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    product_name: &str,
    options: &DecoderOptions,
) -> Vec<String> {
    if purif.method.is_none()
        && purif.appearance.is_none()
        && purif.eluent.is_none()
        && purif.loading.is_none()
        && purif.yield_pct.is_none()
        && purif.notes.is_empty()
    {
        return Vec::new();
    }

    let mut phrase = String::new();
    if let Some(method) = &purif.method {
        phrase = match method {
            PurificationMethod::Flash(m) => {
                if m.starts_with("flash-reverse") {
                    "Purification was accomplished by reverse-phase flash chromatography".to_owned()
                } else if m.starts_with("flash-vacuum") || m.starts_with("flash-vac") {
                    "Purification was accomplished by silica gel vacuum column chromatography"
                        .to_owned()
                } else if m.starts_with("flash-normal") {
                    "Purification was accomplished by silica gel flash column chromatography"
                        .to_owned()
                } else {
                    "Purification was accomplished by flash column chromatography".to_owned()
                }
            }
            PurificationMethod::Column(_) => {
                "Purification was accomplished by silica gel column chromatography".to_owned()
            }
            PurificationMethod::GravityColumn(_) => {
                "Purification was accomplished by gravity column chromatography".to_owned()
            }
            PurificationMethod::PrepTlc(_) => {
                "Purification was accomplished by preparative TLC".to_owned()
            }
            PurificationMethod::PrepHplc(_) => {
                "Purification was accomplished by preparative HPLC".to_owned()
            }
            PurificationMethod::Recryst(solv) => {
                let expanded = solv
                    .split('/')
                    .map(|s| expand_solvent(s, reagents, None))
                    .collect::<Vec<_>>()
                    .join("/");
                format!("Recrystallization from {expanded}")
            }
            PurificationMethod::Triturate(solv) => {
                let expanded = expand_solvent(solv, reagents, None);
                format!("Trituration with {expanded}")
            }
            PurificationMethod::Distill(spec) => format_distillation_spec(spec),
            PurificationMethod::Telescope(_) => {
                let mut out = vec![
                    "The crude product was carried forward directly to the next step without further purification.".to_owned(),
                ];
                for note in &purif.notes {
                    let formatted = format_note_prose(note);
                    if !formatted.is_empty() {
                        out.push(formatted);
                    }
                }
                return out;
            }
            PurificationMethod::Other(_) => {
                "Purification was accomplished by column chromatography".to_owned()
            }
        };
    }

    let formatted_eluent = purif
        .eluent
        .as_deref()
        .and_then(|e| format_eluent(e, reagents));

    if let Some(formatted) = formatted_eluent {
        if phrase.is_empty() {
            phrase = match &purif.loading {
                Some(PurificationLoading::Direct) => format!(
                    "The crude mixture was loaded directly onto a silica gel column and eluted with {formatted}"
                ),
                Some(PurificationLoading::Dry) => format!(
                    "The crude residue was dry-loaded onto silica gel and purified by column chromatography ({formatted})"
                ),
                Some(PurificationLoading::Celite) => format!(
                    "The crude residue was adsorbed onto Celite and purified by column chromatography ({formatted})"
                ),
                Some(PurificationLoading::Solvent(solv)) => {
                    let solv_fmt = expand_solvent(solv, reagents, None);
                    format!(
                        "The crude residue was loaded in {solv_fmt} onto a silica gel column ({formatted})"
                    )
                }
                None => format!(
                    "Purification was accomplished by column chromatography ({formatted})"
                ),
            };
        } else {
            phrase.push_str(&format!(" ({formatted})"));
        }
    }

    if let Some(load) = &purif.loading {
        let already_handled = phrase.starts_with("The crude mixture was loaded directly")
            || phrase.starts_with("The crude residue was dry-loaded")
            || phrase.starts_with("The crude residue was adsorbed")
            || phrase.starts_with("The crude residue was loaded in ");
        if !already_handled {
            let lead = match load {
                PurificationLoading::Direct => {
                    "The crude mixture was loaded directly onto the column".to_owned()
                }
                PurificationLoading::Dry => {
                    "The crude residue was dry-loaded onto silica gel".to_owned()
                }
                PurificationLoading::Celite => {
                    "The crude residue was adsorbed onto Celite".to_owned()
                }
                PurificationLoading::Solvent(solv) => {
                    let solv_fmt = expand_solvent(solv, reagents, None);
                    format!("The crude residue was loaded in {solv_fmt}")
                }
            };
            if phrase.is_empty() {
                phrase = lead;
            } else {
                phrase = format!("{lead}. {phrase}");
            }
        }
    }

    let mut product_parts = Vec::new();
    if let Some(num) = &options.compound_number {
        product_parts.push(format!("**{num}**"));
    } else if !product_name.is_empty()
        && !matches!(
            product_name.to_ascii_lowercase().as_str(),
            "product" | "test" | "test compound" | "target compound"
        )
    {
        product_parts.push(product_name.to_owned());
    } else {
        product_parts.push("the title compound".to_owned());
    }

    let effective_yield = match (&options.product_yield, &purif.yield_pct) {
        (Some(existing), Some(py)) if !existing.contains('%') => {
            Some(format!("{existing}, {} yield", py.raw))
        }
        (Some(existing), _) => Some(existing.clone()),
        (None, Some(py)) => Some(format!("{} yield", py.raw)),
        (None, None) => None,
    };
    if let Some(yld) = effective_yield {
        product_parts.push(format!("({yld})"));
    }

    let effective_appearance = purif.appearance.as_deref().filter(|app| {
        !is_non_appearance_product_tag(app, product_name, options.compound_number.as_deref())
    });

    if let Some(app) = effective_appearance {
        let parts: Vec<&str> = app.split('-').collect();
        let last = parts.last().copied().unwrap_or(app);
        let form = lookup_product_form(last).unwrap_or(last);
        let color = if parts.len() > 1 {
            parts[..parts.len() - 1]
                .join(" ")
                .replace("off white", "off-white")
        } else {
            String::new()
        };
        let noun_phrase = if color.is_empty() {
            form.to_owned()
        } else {
            format!("{color} {form}")
        };
        let article = if form.ends_with('s') {
            String::new()
        } else {
            format!("{} ", indefinite_article(&noun_phrase))
        };
        product_parts.push(format!("as {article}{noun_phrase}"));
    }

    let mut out = if !phrase.is_empty() {
        let verb = if phrase.starts_with("Recrystallization") || phrase.starts_with("Trituration") {
            "afforded"
        } else {
            "affording"
        };
        phrase.push_str(&format!(" {verb} {}.", product_parts.join(" ")));
        vec![phrase]
    } else if effective_appearance.is_some() || purif.yield_pct.is_some() {
        vec![format!(
            "The crude residue afforded {}.",
            product_parts.join(" ")
        )]
    } else {
        Vec::new()
    };

    for note in &purif.notes {
        let formatted = format_note_prose(note);
        if !formatted.is_empty() {
            out.push(formatted);
        }
    }
    out
}

// ============================================================================
// HELPER FORMATTERS
// ============================================================================

fn format_note_prose(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let body = if trimmed.to_ascii_lowercase().starts_with("note:") {
        trimmed.to_owned()
    } else {
        format!("Note: {trimmed}")
    };
    if body.ends_with(['.', '!', '?']) {
        body
    } else {
        format!("{body}.")
    }
}

fn format_electrode_material(mat: &str) -> String {
    mat.trim().replace('-', " ")
}

fn format_electrochem_sentence(
    mode: Option<&ElectrolysisMode>,
    charge_f: Option<f64>,
    temp: Option<&ReactionTemp>,
    duration: Option<&DurationSpec>,
    until: Option<&str>,
) -> String {
    let mut sent = if let Some(m) = mode {
        format!(
            "The reaction mixture was electrolyzed at {}",
            m.format_prose()
        )
    } else if let Some(f) = charge_f {
        if duration.is_some() {
            format!(
                "The reaction mixture was electrolyzed ({} F)",
                format_compact_f64(f)
            )
        } else {
            return format!(
                "Electrolysis was carried out until {} F of charge had been passed.",
                format_compact_f64(f)
            );
        }
    } else {
        "The reaction mixture was electrolyzed".to_owned()
    };

    if mode.is_some() {
        if let Some(f) = charge_f {
            sent.push_str(&format!(" ({} F)", format_compact_f64(f)));
        }
    }
    if let Some(t) = temp {
        sent.push_str(&format!(" at {}", t.format_prose()));
    }
    if let Some(dur) = duration {
        match dur {
            DurationSpec::Overnight => sent.push_str(" overnight"),
            other => sent.push_str(&format!(" for {}", other.format_prose())),
        }
    }
    if let Some(ep) = until {
        sent.push_str(&format!(" until {ep}"));
    }
    sent.push('.');
    sent
}

fn is_clean_vessel(setup: &SetupInfo) -> bool {
    lookup_vessel_phrase(&setup.vessel).is_some()
}

fn generate_vessel_phrase(setup: &SetupInfo) -> String {
    let mut parts = Vec::new();
    if setup.dried {
        parts.push("flame-dried".to_owned());
    }
    if setup.sealed && !matches!(setup.vessel.as_str(), "bomb" | "parr" | "autoclave") {
        parts.push("sealed".to_owned());
    }
    if let Some(sz) = setup.vessel_size {
        parts.push(sz.format_prose());
    }
    for d in &setup.descriptors {
        parts.push(d.clone());
    }
    let vessel_name = lookup_vessel_phrase(&setup.vessel).unwrap_or(&setup.vessel);
    parts.push(vessel_name.to_owned());

    let vessel_desc = parts.join(" ");
    let mut phrase = format!("{} {vessel_desc}", indefinite_article(&vessel_desc));
    let mut equip = vec!["a stir bar".to_owned()];
    if let Some(anode) = &setup.anode {
        let mat = format_electrode_material(anode);
        equip.push(format!("{} {mat} anode", indefinite_article(&mat)));
    }
    if let Some(cathode) = &setup.cathode {
        let mat = format_electrode_material(cathode);
        equip.push(format!("{} {mat} cathode", indefinite_article(&mat)));
    }
    for e in &setup.extras {
        if !e.starts_with("sparged")
            && !e.starts_with("degassed")
            && !e.starts_with("evacuated")
            && !e.starts_with("azeotropically")
            && !e.starts_with("placed in")
            && e != "sonicated"
        {
            equip.push(e.clone());
        }
    }
    if !equip.is_empty() {
        phrase.push_str(&format!(" equipped with {}", serialize_list(&equip)));
    }
    phrase
}

fn format_photochem_sentence(
    light: Option<&LightSpec>,
    sparge: Option<&SetupAtmosphere>,
    duration: Option<&DurationSpec>,
) -> String {
    let light_str = light.map_or_else(|| " light".to_owned(), LightSpec::format_prose);
    let mut sent = format!("The reaction mixture was irradiated with {light_str}");
    if let Some(gas) = sparge {
        sent.push_str(&format!(" while sparging with {}", gas.format_prose()));
    }
    if let Some(dur) = duration {
        match dur {
            DurationSpec::Overnight => sent.push_str(" overnight"),
            other => sent.push_str(&format!(" for {}", other.format_prose())),
        }
    }
    sent.push('.');
    sent
}

fn format_temp_change_sentence(
    is_cool: bool,
    target: Option<&ReactionTemp>,
    dur: Option<&DurationSpec>,
    subject: &str,
) -> String {
    let temp_fmt = target.map_or_else(String::new, ReactionTemp::format_prose);
    let is_rt = matches!(target, Some(ReactionTemp::RoomTemp));

    let base = if !is_cool {
        if is_rt {
            format!("{subject} was allowed to warm to {temp_fmt}")
        } else {
            format!("{subject} was heated to {temp_fmt}")
        }
    } else {
        format!("{subject} was cooled to {temp_fmt}")
    };

    match dur {
        Some(DurationSpec::Overnight) => format!("{base} and stirred overnight."),
        Some(d) => format!("{base} and stirred for {}.", d.format_prose()),
        None => format!("{base}."),
    }
}

fn format_treat_sentence_parts(
    base: &str,
    sonicate: Option<&SonicateSpec>,
    duration: Option<&DurationSpec>,
    until_endpoint: Option<&str>,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> String {
    let reagent = if base == "charcoal" {
        "activated charcoal".to_owned()
    } else if is_r_ref(base) {
        expand_reagent_with_amount(base, reagents, reagent_table, include_amounts)
    } else if let Some(known) = lookup_quench_reagent(base) {
        known.to_owned()
    } else {
        let aq = expand_aqueous_token(base, reagents);
        if aq != base && aq != apply_subscripts(base) {
            aq
        } else if base.contains('-') {
            base.replace('-', " ")
        } else {
            aq
        }
    };

    let mut sent = format!("The mixture was treated with {reagent}");
    if let Some(ep) = until_endpoint {
        sent.push_str(&format!(" until {ep}"));
    }
    if let Some(s) = sonicate {
        sent.push_str(&format!(" and {}", s.format_clause()));
    }
    if let Some(dur) = duration {
        match dur {
            DurationSpec::Overnight => sent.push_str(" and stirred overnight"),
            other => sent.push_str(&format!(" and stirred for {}", other.format_prose())),
        }
    }
    sent.push('.');
    sent
}

fn format_eluent(eluent: &str, reagents: &BTreeMap<String, ParsedReagentEntry>) -> Option<String> {
    let (phases_part, grad_part) = eluent.rsplit_once('-')?;
    if !grad_part.ends_with('%') {
        return None;
    }
    let grad_inner = &grad_part[..grad_part.len() - 1];
    let gradient = if let Some((start, end)) = grad_inner.split_once("to") {
        format!("{start}\u{2013}{end}%")
    } else {
        format!("{grad_inner}%")
    };
    let (phase_a, phase_b) = phases_part.split_once('/')?;
    let a = format_eluent_phase(phase_a, reagents);
    let b = format_eluent_phase(phase_b, reagents);
    Some(format!("{gradient} {a}/{b}"))
}

fn format_eluent_phase(raw: &str, reagents: &BTreeMap<String, ParsedReagentEntry>) -> String {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.starts_with('[') && trimmed.ends_with(']') {
        let inner = &trimmed[1..trimmed.len() - 1];
        if let Some((solv, additive)) = inner.split_once('-') {
            let solv_fmt = expand_solvent(solv, reagents, None);
            return format!("{solv_fmt} with {}", format_eluent_additive(additive));
        }
    }
    expand_solvent(trimmed, reagents, None)
}

fn format_eluent_additive(raw: &str) -> String {
    let sub = apply_subscripts(raw);
    let chars: Vec<char> = sub.chars().collect();
    let mut out = String::with_capacity(sub.len() + 2);
    for (i, &ch) in chars.iter().enumerate() {
        out.push(ch);
        if ch == '%' && chars.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic()) {
            out.push(' ');
        }
    }
    out
}

fn is_stock_solution_addition(phase: &ReactionPhase) -> bool {
    phase.tokens.len() == 1
        && matches!(
            phase.tokens[0],
            ReactionToken::Stock {
                bracket: Some(_),
                ..
            }
        )
}

fn is_simple_reagent_addition(phase: &ReactionPhase) -> bool {
    phase.tokens.len() == 1
        && matches!(
            &phase.tokens[0],
            ReactionToken::ReagentRef { modifiers, .. }
            if modifiers.iter().all(|m| match m {
                ReactionModifier::Delivery(ReactionDelivery::Dropwise { has_add_prefix, .. }) => {
                    !*has_add_prefix
                }
                ReactionModifier::Delivery(ReactionDelivery::Portions { .. })
                | ReactionModifier::Duration(_) => true,
                _ => false,
            })
        )
}

fn format_stock_label(reag_name: &str, conc: Option<&str>, solv_fmt: &str) -> String {
    if let Some(open) = reag_name.rfind(" (") {
        if reag_name.ends_with(')') && reag_name[open + 2..reag_name.len() - 1].contains("M in ") {
            return reag_name.to_owned();
        }
    }
    match conc {
        Some(c) => {
            if let Some(open) = reag_name.rfind(" (") {
                if reag_name.ends_with(')') {
                    let base = &reag_name[..open];
                    let inside = &reag_name[open + 2..reag_name.len() - 1];
                    return format!("{base} ({c} in {solv_fmt}, {inside})");
                }
            }
            format!("{reag_name} ({c} in {solv_fmt})")
        }
        None => format!("{reag_name} in {solv_fmt}"),
    }
}

fn emit_reaction_addition_tail(
    mut base_sent: String,
    mods: &ReactionModifiers,
    sentences: &mut Vec<String>,
) {
    if let Some(m) = &mods.delivery {
        base_sent.push_str(&format!(" {m}"));
    }
    if let Some(t) = &mods.temp {
        base_sent.push_str(&format!(" at {t}"));
    }
    if mods.duration.is_none() && mods.sonicate.is_none() && mods.microwave_temp.is_none() {
        if let Some(ep) = &mods.until_endpoint {
            base_sent.push_str(&format!(" until {ep}"));
        }
    }
    base_sent.push('.');
    sentences.push(base_sent);

    if let Some((is_cool, target, dur)) = &mods.temp_change {
        sentences.push(format_temp_change_sentence(
            *is_cool,
            Some(target),
            dur.as_ref(),
            "The reaction mixture",
        ));
    }
    if let Some(son) = &mods.sonicate {
        let ep_suffix = if mods.duration.is_none() && mods.microwave_temp.is_none() {
            mods.until_endpoint
                .as_deref()
                .map(|ep| format!(" until {ep}"))
                .unwrap_or_default()
        } else {
            String::new()
        };
        sentences.push(format!(
            "The mixture was {}{ep_suffix}.",
            son.format_clause()
        ));
    }
    if let Some(mw_temp) = &mods.microwave_temp {
        let mut s = format!(
            "The reaction mixture was heated under microwave irradiation at {}",
            format_temperature(mw_temp)
        );
        if let Some(dur) = &mods.duration {
            match dur {
                DurationSpec::Overnight => s.push_str(" overnight"),
                other => s.push_str(&format!(" for {}", other.format_prose())),
            }
        }
        if let Some(ep) = &mods.until_endpoint {
            s.push_str(&format!(" until {ep}"));
        }
        s.push('.');
        sentences.push(s);
    } else if let Some(dur) = &mods.duration {
        let ep_suffix = mods
            .until_endpoint
            .as_deref()
            .map(|ep| format!(" until {ep}"))
            .unwrap_or_default();
        match dur {
            DurationSpec::Overnight => {
                sentences.push(format!(
                    "The reaction mixture was stirred overnight{ep_suffix}."
                ));
            }
            other => {
                sentences.push(format!(
                    "The reaction mixture was stirred for {}{ep_suffix}.",
                    other.format_prose()
                ));
            }
        }
    }
}

fn format_stock_solution_for_merge(
    phase: &ReactionPhase,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> (String, Option<String>) {
    let Some(ReactionToken::Stock {
        bracket: Some(spec),
        modifiers,
        ..
    }) = phase.tokens.first()
    else {
        return (String::new(), None);
    };
    let label = format_stock_spec(spec, "", reagents, reagent_table, include_amounts);
    let mut mods = ReactionModifiers::default();
    mods.apply_slice(modifiers);
    let mut text = format!("was added {label}");
    if let Some(m) = mods.delivery {
        text.push_str(&format!(" {m}"));
    }
    text.push('.');
    (text, mods.duration.map(|d| d.format_prose()))
}

fn format_stock_solution_standalone(
    anhydrous: bool,
    bracket: Option<&StockBracketSpec>,
    modifiers: &[ReactionModifier],
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> Option<Vec<String>> {
    let spec = bracket?;
    let dry = if anhydrous { "anhydrous " } else { "" };
    let label = format_stock_spec(spec, dry, reagents, reagent_table, include_amounts);
    let mut mods = ReactionModifiers::default();
    mods.apply_slice(modifiers);
    let base = format!("{} was added", capitalize(&label));
    let mut out = Vec::new();
    emit_reaction_addition_tail(base, &mods, &mut out);
    Some(out)
}

fn format_simple_reagent_for_merge(
    phase: &ReactionPhase,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> (String, Option<String>) {
    let Some(ReactionToken::ReagentRef {
        reagent_ref,
        anhydrous,
        modifiers,
        ..
    }) = phase.tokens.first()
    else {
        return (String::new(), None);
    };
    let dry = if *anhydrous { "anhydrous " } else { "" };
    let name = format!(
        "{dry}{}",
        expand_reagent_with_amount(reagent_ref, reagents, reagent_table, include_amounts)
    );
    let mut mods = ReactionModifiers::default();
    mods.apply_slice(modifiers);

    let mut text = format!("was added {name}");
    if let Some(m) = mods.delivery {
        text.push_str(&format!(" {m}"));
    }
    text.push('.');
    (text, mods.duration.map(|d| d.format_prose()))
}

fn emit_multi_reagent_addition(
    phase: &ReactionPhase,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
    sentences: &mut Vec<String>,
) {
    let mut all_items = Vec::new();
    let mut solvents = Vec::new();
    let mut solutes = Vec::new();
    let mut phase_notes = Vec::new();
    let mut mods = ReactionModifiers::default();

    for tok in &phase.tokens {
        match tok {
            ReactionToken::Note { text, .. } => {
                phase_notes.push(text.clone());
            }
            ReactionToken::Neat { modifiers, .. } => {
                mods.neat = true;
                mods.apply_slice(modifiers);
            }
            ReactionToken::Stock {
                anhydrous,
                bracket,
                modifiers,
                ..
            } => {
                mods.apply_slice(modifiers);
                let dry = if *anhydrous { "anhydrous " } else { "" };
                if let Some(spec) = bracket {
                    let item =
                        format_stock_spec(spec, dry, reagents, reagent_table, include_amounts);
                    solutes.push(item.clone());
                    all_items.push(item);
                }
            }
            ReactionToken::SolventRef {
                solvent_refs,
                anhydrous_parts,
                anhydrous,
                modifiers,
                ..
            } => {
                mods.apply_slice(modifiers);
                let dry = if *anhydrous { "anhydrous " } else { "" };
                let item = if solvent_refs.len() == 1 {
                    format!(
                        "{dry}{}",
                        expand_solvent_with_amount(
                            &solvent_refs[0],
                            reagents,
                            reagent_table,
                            include_amounts
                        )
                    )
                } else {
                    let joined = solvent_refs
                        .iter()
                        .zip(anhydrous_parts.iter())
                        .map(|(s, &part_anhydrous)| {
                            let part_dry = if part_anhydrous { "anhydrous " } else { "" };
                            format!(
                                "{part_dry}{}",
                                expand_solvent(s, reagents, Some(reagent_table))
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("/");
                    format!("{dry}{joined}")
                };
                solvents.push(item.clone());
                all_items.push(item);
            }
            ReactionToken::Crude { modifiers, .. } => {
                mods.apply_slice(modifiers);
                let item = "the crude material".to_owned();
                solutes.push(item.clone());
                all_items.push(item);
            }
            ReactionToken::ReagentRef {
                reagent_ref,
                anhydrous,
                modifiers,
                ..
            } => {
                mods.apply_slice(modifiers);
                let dry = if *anhydrous { "anhydrous " } else { "" };
                let item = format!(
                    "{dry}{}",
                    expand_reagent_with_amount(
                        reagent_ref,
                        reagents,
                        reagent_table,
                        include_amounts
                    )
                );
                solutes.push(item.clone());
                all_items.push(item);
            }
            ReactionToken::IntermediateRef {
                intermediate_ref,
                anhydrous,
                modifiers,
                ..
            } => {
                mods.apply_slice(modifiers);
                let dry = if *anhydrous { "anhydrous " } else { "" };
                let item = format!(
                    "{dry}{}",
                    expand_reagent_with_amount(
                        intermediate_ref,
                        reagents,
                        reagent_table,
                        include_amounts
                    )
                );
                solutes.push(item.clone());
                all_items.push(item);
            }
            ReactionToken::NamedReagent {
                name,
                anhydrous,
                modifiers,
                ..
            } => {
                mods.apply_slice(modifiers);
                let dry = if *anhydrous { "anhydrous " } else { "" };
                let item = format!(
                    "{dry}{}",
                    expand_solvent(name, reagents, Some(reagent_table))
                );
                solutes.push(item.clone());
                all_items.push(item);
            }
            ReactionToken::Raw(raw) => {
                let item = expand_solvent(raw, reagents, Some(reagent_table));
                solutes.push(item.clone());
                all_items.push(item);
            }
            _ => {}
        }
    }

    if !all_items.is_empty() {
        let sent = if !solvents.is_empty() && !solutes.is_empty() {
            let verb = if solutes.len() > 1 { "were" } else { "was" };
            format!(
                "{} {verb} dissolved in {}",
                capitalize(&serialize_list(&solutes)),
                serialize_list(&solvents)
            )
        } else if mods.neat {
            let verb = if all_items.len() > 1 {
                "were combined"
            } else {
                "was added"
            };
            format!("{} {verb} neat", capitalize(&serialize_list(&all_items)))
        } else {
            let verb = if all_items.len() > 1 { "were" } else { "was" };
            format!("{} {verb} added", capitalize(&serialize_list(&all_items)))
        };
        emit_reaction_addition_tail(sent, &mods, sentences);
    }

    for note in phase_notes {
        let formatted = format_note_prose(&note);
        if !formatted.is_empty() {
            sentences.push(formatted);
        }
    }
}

fn emit_single_reagent_addition(
    tok: &ReactionToken,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
    sentences: &mut Vec<String>,
) {
    let (name, modifiers) = match tok {
        ReactionToken::ReagentRef {
            reagent_ref,
            anhydrous,
            modifiers,
            ..
        } => {
            let dry = if *anhydrous { "anhydrous " } else { "" };
            (
                format!(
                    "{dry}{}",
                    expand_reagent_with_amount(
                        reagent_ref,
                        reagents,
                        reagent_table,
                        include_amounts
                    )
                ),
                modifiers.as_slice(),
            )
        }
        ReactionToken::IntermediateRef {
            intermediate_ref,
            anhydrous,
            modifiers,
            ..
        } => {
            let dry = if *anhydrous { "anhydrous " } else { "" };
            (
                format!(
                    "{dry}{}",
                    expand_reagent_with_amount(
                        intermediate_ref,
                        reagents,
                        reagent_table,
                        include_amounts
                    )
                ),
                modifiers.as_slice(),
            )
        }
        ReactionToken::Crude { modifiers, .. } => {
            ("the crude material".to_owned(), modifiers.as_slice())
        }
        ReactionToken::SolventRef {
            solvent_refs,
            anhydrous,
            modifiers,
            ..
        } if solvent_refs.len() == 1 => {
            let dry = if *anhydrous { "anhydrous " } else { "" };
            (
                format!(
                    "{dry}{}",
                    expand_solvent_with_amount(
                        &solvent_refs[0],
                        reagents,
                        reagent_table,
                        include_amounts
                    )
                ),
                modifiers.as_slice(),
            )
        }
        _ => return,
    };

    let mut mods = ReactionModifiers::default();
    mods.apply_slice(modifiers);

    let sent = if mods.neat {
        format!("{} was added neat", capitalize(&name))
    } else {
        format!("{} was added", capitalize(&name))
    };
    emit_reaction_addition_tail(sent, &mods, sentences);
}

fn expand_solvent(
    name: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: Option<&BTreeMap<String, ReagentTableEntry>>,
) -> String {
    let trimmed = name.trim();
    if trimmed.contains('+') {
        let parts: Vec<String> = trimmed
            .split('+')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|p| expand_solvent(p, reagents, reagent_table))
            .collect();
        return serialize_list(&parts);
    }
    if trimmed.contains('/') {
        let parts: Vec<&str> = trimmed.split('/').map(str::trim).collect();
        if parts.iter().any(|p| {
            let k = p.trim_start_matches('~');
            is_solv_ref(k) || is_r_ref(k) || is_intermediate_key(k)
        }) {
            return parts
                .into_iter()
                .map(|p| expand_solvent(p, reagents, reagent_table))
                .collect::<Vec<_>>()
                .join("/");
        }
    }

    let dry_prefix = if trimmed.starts_with('~') {
        "anhydrous "
    } else {
        ""
    };
    let lookup_raw = trimmed.trim_start_matches('~');

    // Handle dilution/repeat suffixes attached directly to a declared key, e.g. `solv2-x10000`
    let (lookup_key, repeat_suffix) = if let Some((head, tail)) = lookup_raw.rsplit_once("-x") {
        if (is_solv_ref(head) || is_r_ref(head) || is_intermediate_key(head))
            && !tail.is_empty()
            && tail.chars().all(|c| c.is_ascii_digit())
        {
            (head, Some(format!(" ({tail}\u{00D7})")))
        } else {
            (lookup_raw, None)
        }
    } else {
        (lookup_raw, None)
    };

    let mut resolved =
        if is_solv_ref(lookup_key) || is_r_ref(lookup_key) || is_intermediate_key(lookup_key) {
            reagents
                .get(lookup_key)
                .map(|e| e.name.clone())
                .unwrap_or_else(|| lookup_key.to_owned())
        } else {
            lookup_key.to_owned()
        };

    if let Some(table) = reagent_table {
        if let Some(expanded) = resolve_marker(&resolved, table) {
            resolved = expanded;
        }
    }
    let formatted = format_solvent_name(&resolved);
    let final_name = if formatted != resolved {
        formatted
    } else if let Some(q) = lookup_quench_reagent(&resolved) {
        if resolved.eq_ignore_ascii_case("acoh") {
            resolved
        } else {
            q.to_owned()
        }
    } else {
        formatted
    };
    match repeat_suffix {
        Some(suf) => format!("{dry_prefix}{final_name}{suf}"),
        None => format!("{dry_prefix}{final_name}"),
    }
}

fn expand_solvent_with_amount(
    ref_key: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> String {
    let formatted = expand_solvent(ref_key, reagents, Some(reagent_table));
    if !include_amounts {
        return formatted;
    }
    if let Some(entry) = reagents.get(ref_key) {
        let mut parts = Vec::new();
        if let Some(v) = &entry.volume {
            parts.push(v.raw.clone());
        } else if let Some(a) = &entry.amount {
            parts.push(a.raw.clone());
        }
        if let Some(c) = &entry.concentration {
            parts.push(c.raw.clone());
        }
        if !parts.is_empty() {
            return format!("{formatted} ({})", parts.join(", "));
        }
    }
    if let Some(te) = reagent_table
        .get(ref_key)
        .or_else(|| reagent_table.get(&formatted))
    {
        if let Some(amt) = &te.amount {
            return format!("{formatted} ({amt})");
        }
    }
    formatted
}

fn expand_reagent_with_amount(
    ref_key: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> String {
    let mut name = reagents
        .get(ref_key)
        .map(|e| e.name.clone())
        .unwrap_or_else(|| ref_key.to_owned());

    if let Some(expanded) = resolve_marker(&name, reagent_table) {
        name = expanded;
    }
    if !include_amounts {
        return name;
    }
    if let Some(te) = reagent_table
        .get(ref_key)
        .or_else(|| reagent_table.get(&name))
    {
        let amt = format_amount(te);
        if !amt.is_empty() {
            return format!("{name} ({amt})");
        }
    }
    name
}

fn format_amount(entry: &ReagentTableEntry) -> String {
    let mut parts = Vec::new();
    if let Some(conc) = &entry.concentration {
        let t = conc.trim();
        if !t.is_empty() {
            parts.push(t.to_owned());
        }
    }
    if let Some(amt) = &entry.amount {
        let t = amt.trim();
        let has_unit = [
            "mg",
            "g",
            "kg",
            "ug",
            "\u{00B5}g",
            "\u{03BC}g",
            "ml",
            "l",
            "ul",
            "\u{00B5}l",
            "\u{03BC}l",
        ]
        .iter()
        .any(|u| t.to_ascii_lowercase().ends_with(u));
        parts.push(if has_unit {
            t.to_owned()
        } else {
            format!("{t} g")
        });
    }
    if let Some(mmol) = entry.mmol {
        if mmol > 0.0 {
            parts.push(format!("{mmol:.2} mmol"));
        }
    }
    if let Some(equiv) = entry.equiv {
        if equiv > 0.0 {
            if equiv < 0.1 && ((equiv * 100.0).round() - equiv * 100.0).abs() > 1e-4 {
                parts.push(format!("{equiv:.3} Eq."));
            } else {
                parts.push(format!("{equiv:.2} Eq."));
            }
        }
    }
    if let Some(mol_pct) = &entry.mol_pct {
        let t = mol_pct.trim();
        if !t.is_empty() {
            parts.push(t.to_owned());
        }
    }
    parts.join(", ")
}

fn try_expand_molar_aqueous(s: &str) -> Option<String> {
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
    let unit_ch = *bytes.get(i)? as char;
    if unit_ch != 'M' && unit_ch != 'N' {
        return None;
    }
    let num = &s[..i];
    let formula = s[i + 1..].trim_start_matches('-').trim();
    if formula.is_empty()
        || !formula
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    {
        return None;
    }
    Some(format!("{num} {unit_ch} aq. {}", apply_subscripts(formula)))
}

fn expand_aqueous_token(tok: &str, reagents: &BTreeMap<String, ParsedReagentEntry>) -> String {
    let unquoted = tok.trim().trim_matches('"');
    if unquoted.contains('+') {
        let parts: Vec<String> = unquoted
            .split('+')
            .map(|p| expand_aqueous_token(p, reagents))
            .collect();
        return serialize_list(&parts);
    }
    let key = unquoted.trim_start_matches('~');
    if is_solv_ref(key) || is_r_ref(key) || is_intermediate_key(key) {
        if let Some(entry) = reagents.get(key) {
            let name = entry.name.trim();
            if let Some(q) = lookup_quench_reagent(name) {
                return q.to_owned();
            }
            let solv_fmt = format_solvent_name(name);
            if solv_fmt != name {
                return solv_fmt;
            }
            if let Some(molar_fmt) = try_expand_molar_aqueous(name) {
                return molar_fmt;
            }
            return apply_subscripts(name);
        }
    }
    if let Some(q) = lookup_quench_reagent(unquoted) {
        return q.to_owned();
    }
    if let Some(rest) = unquoted
        .strip_prefix("sat-")
        .or_else(|| unquoted.strip_prefix("sat_"))
    {
        let compact = format!("sat{}", rest.replace('-', ""));
        if let Some(q) = lookup_quench_reagent(&compact) {
            return q.to_owned();
        }
        let clean = rest.strip_prefix("aq-").unwrap_or(rest);
        return format!("sat. aq. {}", apply_subscripts(clean));
    }
    if let Some(molar_fmt) = try_expand_molar_aqueous(unquoted) {
        return molar_fmt;
    }
    if let Some(pct_idx) = unquoted.find('%') {
        let pct = &unquoted[..=pct_idx];
        let rest = unquoted[pct_idx + 1..].trim_start_matches('-').trim();
        if !rest.is_empty() {
            if rest.to_ascii_lowercase().starts_with("aq") {
                return format!("{pct} {}", apply_subscripts(rest));
            }
            return format!("{pct} aq. {}", apply_subscripts(rest));
        }
    }
    let solv = expand_solvent(unquoted, reagents, None);
    if solv != unquoted {
        return solv;
    }
    apply_subscripts(unquoted)
}

fn expand_markers_in_reagents(
    reagents: &mut BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
) {
    for entry in reagents.values_mut() {
        if let Some(resolved) = resolve_marker(&entry.name, reagent_table) {
            entry.name = resolved;
        }
    }
}

fn resolve_marker(
    val: &str,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
) -> Option<String> {
    let inner = val.trim().strip_prefix("{{")?.strip_suffix("}}")?.trim();
    let lower = inner.to_ascii_lowercase();
    if lower == "sm" || lower == "starting" {
        return reagent_table
            .values()
            .find(|e| e.role.as_deref() == Some("starting"))
            .map(|e| e.name.clone());
    }
    if lower == "pdt" || lower == "product" {
        return reagent_table
            .values()
            .find(|e| e.role.as_deref() == Some("product"))
            .map(|e| e.name.clone());
    }
    if lower == "solvent" || lower == "solv" {
        return reagent_table
            .values()
            .find(|e| e.role.as_deref() == Some("solvent"))
            .map(|e| e.name.clone());
    }
    if let Some(num_str) = lower.strip_prefix('r') {
        if let Ok(target_idx) = num_str.parse::<usize>() {
            let mut seen = 0usize;
            for e in reagent_table.values() {
                if !matches!(e.role.as_deref(), Some("starting" | "product" | "solvent")) {
                    seen += 1;
                    if seen == target_idx {
                        return Some(e.name.clone());
                    }
                }
            }
        }
    }
    None
}

fn format_vol_and_repeat(volume: Option<&str>, times: u64) -> String {
    match (volume, times > 1) {
        (Some(v), true) => format!(" ({times} \u{00D7} {v})"),
        (Some(v), false) => format!(" ({v})"),
        (None, true) => format!(" ({times}\u{00D7})"),
        (None, false) => String::new(),
    }
}

fn replace_word_exact(text: &str, needle: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find(needle) {
        let before_ok = pos == 0 || !rest[..pos].ends_with(|c: char| c.is_ascii_alphanumeric());
        let after_idx = pos + needle.len();
        let after_ok = after_idx == rest.len()
            || !rest[after_idx..].starts_with(|c: char| c.is_ascii_alphanumeric());
        if before_ok && after_ok {
            out.push_str(&rest[..pos]);
            out.push_str(replacement);
        } else {
            out.push_str(&rest[..after_idx]);
        }
        rest = &rest[after_idx..];
    }
    out.push_str(rest);
    out
}

fn replace_word_case_insensitive(text: &str, needle: &str, replacement: &str) -> String {
    let lower_text = text.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    while let Some(rel) = lower_text[cursor..].find(&lower_needle) {
        let pos = cursor + rel;
        let end = pos + lower_needle.len();
        let before_ok = pos == 0 || !text[..pos].ends_with(|c: char| c.is_ascii_alphanumeric());
        let after_ok =
            end == text.len() || !text[end..].starts_with(|c: char| c.is_ascii_alphanumeric());
        if before_ok && after_ok {
            out.push_str(&text[cursor..pos]);
            out.push_str(replacement);
        } else {
            out.push_str(&text[cursor..end]);
        }
        cursor = end;
    }
    out.push_str(&text[cursor..]);
    out
}
