//! Thesis/SI-quality Protocol DSL v5.5 -> prose compiler.

use super::parser::{
    parse_dsl, parse_purification, parse_reaction_steps, parse_setup, parse_workup_steps,
    DslStepKind, ParsedReagentEntry, PurificationInfo, SetupInfo,
};
use super::phrases::{
    apply_subscripts, capitalize, format_minutes, format_solvent_name, format_temperature,
    format_vessel_size, format_volume_token, is_known_insoluble, lookup_atmosphere,
    lookup_drying_agent, lookup_product_form, lookup_quench_reagent, lookup_vessel_phrase,
    number_to_word, serialize_list,
};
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

/// Decode a Protocol DSL v5.5 string into thesis/SI-quality experimental prose.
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

/// Decode a Protocol DSL v5.5 string, automatically extracting amounts from either
/// the supplied reagent table OR parenthesized amounts in the `REAGENTS:` header.
pub fn decode_dsl_with_table(
    dsl: &str,
    table_entries: &[ReagentTableEntry],
    options: &DecoderOptions,
) -> Result<String, String> {
    let mut table = BTreeMap::new();
    let parsed = parse_dsl(dsl);

    // Seed from DSL header amounts (self-contained Protocol DSL v5.5 mode)
    for (ref_key, entry) in &parsed.reagents {
        let is_solv = ref_key.starts_with("solv");
        let te = ReagentTableEntry {
            name: entry.name.clone(),
            amount: entry.amount.clone().or_else(|| entry.volume.clone()),
            mmol: entry.mmol.as_deref().and_then(|s| s.parse::<f64>().ok()),
            equiv: entry.equiv.as_deref().and_then(|s| s.parse::<f64>().ok()),
            concentration: entry.concentration.clone(),
            role: is_solv.then(|| "solvent".to_owned()),
            phase: None,
        };
        if te.amount.is_some()
            || te.mmol.is_some()
            || te.equiv.is_some()
            || te.concentration.is_some()
        {
            table.insert(ref_key.clone(), te.clone());
            table.insert(entry.name.clone(), te);
        }
    }

    // Overlay caller-supplied reagent table rows
    for (idx, entry) in table_entries.iter().enumerate() {
        if entry.name.is_empty() {
            continue;
        }
        let key = if entry.role.as_deref() == Some("solvent") {
            format!("solv{}", idx + 1)
        } else {
            format!("R{}", idx + 1)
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
            (Some(amt), Some(yld)) => Some(format!("{amt}, {yld} yield")),
            (Some(amt), None) => Some(amt.clone()),
            (None, Some(yld)) => Some(format!("{yld} yield")),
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
    if let Some(resolved_pdt) = resolve_marker(&parsed.product, reagent_table) {
        parsed.product = resolved_pdt;
    }

    // Build merged lookup table (header amounts + caller table)
    let mut effective_table = reagent_table.clone();
    let mut header_had_amounts = false;
    for (ref_key, entry) in &parsed.reagents {
        if entry.amount.is_some()
            || entry.volume.is_some()
            || entry.mmol.is_some()
            || entry.equiv.is_some()
            || entry.concentration.is_some()
        {
            header_had_amounts = true;
            effective_table
                .entry(ref_key.clone())
                .or_insert_with(|| ReagentTableEntry {
                    name: entry.name.clone(),
                    amount: entry.amount.clone().or_else(|| entry.volume.clone()),
                    mmol: entry.mmol.as_deref().and_then(|s| s.parse::<f64>().ok()),
                    equiv: entry.equiv.as_deref().and_then(|s| s.parse::<f64>().ok()),
                    concentration: entry.concentration.clone(),
                    role: ref_key.starts_with("solv").then(|| "solvent".to_owned()),
                    phase: None,
                });
        }
    }
    let include_amounts = options.include_amounts || header_had_amounts;

    let mut eff_options = options.clone();
    if eff_options.product_yield.is_none() {
        eff_options.product_yield = match (&parsed.product_amount, &parsed.product_yield) {
            (Some(amt), Some(yld)) => Some(format!("{amt}, {yld} yield")),
            (Some(amt), None) => Some(amt.clone()),
            (None, Some(yld)) => Some(format!("{yld} yield")),
            (None, None) => None,
        };
    }

    let mut paragraphs: Vec<String> = Vec::new();
    let mut current_setup: Option<SetupInfo> = None;
    let mut is_first_reaction = true;

    for step in &parsed.steps {
        match step.kind {
            DslStepKind::Setup => {
                current_setup = Some(parse_setup(&step.content));
            }
            DslStepKind::Reaction => {
                let reaction_steps = parse_reaction_steps(&step.content);
                if is_first_reaction {
                    let setup = current_setup.clone().unwrap_or_else(|| SetupInfo {
                        vessel: "vessel".to_owned(),
                        ..SetupInfo::default()
                    });
                    emit_first_reaction(
                        &setup,
                        &reaction_steps,
                        &parsed.reagents,
                        &effective_table,
                        include_amounts,
                        &mut paragraphs,
                    );
                    is_first_reaction = false;
                } else {
                    paragraphs.push("\u{00B6}".to_owned());
                    let sents = generate_reaction_prose(
                        &reaction_steps,
                        &parsed.reagents,
                        &effective_table,
                        include_amounts,
                        0,
                    );
                    paragraphs.extend(sents);
                }
            }
            DslStepKind::Workup => {
                let workup_steps = parse_workup_steps(&step.content);
                let sents = generate_workup_prose(&workup_steps, &parsed.reagents);
                paragraphs.extend(sents);
            }
            DslStepKind::Purification => {
                let purif = parse_purification(&step.content);
                let sents = generate_purification_prose(
                    &purif,
                    &parsed.reagents,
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

fn emit_first_reaction(
    setup: &SetupInfo,
    reaction_steps: &[String],
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
    paragraphs: &mut Vec<String>,
) {
    let mut first_step = reaction_steps.first().cloned().unwrap_or_default();

    let mut phase_mod: Option<&'static str> = None;
    if first_step.contains("_soln") {
        phase_mod = Some("soln");
        first_step = first_step.replace("_soln", "");
    } else if first_step.contains("_susp") {
        phase_mod = Some("susp");
        first_step = first_step.replace("_susp", "");
    }

    let (sonicate_seen, sonicate_mins, cleaned) = strip_sonicate_modifier(&first_step);
    first_step = cleaned;

    let mut overnight = false;
    if first_step.contains("_overnight") {
        overnight = true;
        first_step = first_step.replace("_overnight", "");
    }

    let (microwave_temp, cleaned) = strip_microwave_modifier(&first_step);
    first_step = cleaned;

    let (first_stir_mins, cleaned) = strip_stir_modifier(&first_step);
    first_step = cleaned;

    let mut solvent: Option<String> = None;
    let mut reagent_names: Vec<String> = Vec::new();
    let mut temp: Option<String> = None;

    for part in first_step
        .split('+')
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        if let Some(t) = extract_temp_from_part(part) {
            temp = Some(t);
        }
        let is_dry = part.starts_with('~');
        let bare = part.trim_start_matches('~');
        let base = bare.split('_').next().unwrap_or("");
        if base == "solv" || base.strip_prefix("solv").is_some_and(is_digits) {
            let dry = if is_dry { "anhydrous " } else { "" };
            let solv_name =
                expand_solvent_with_amount(base, reagents, reagent_table, include_amounts);
            solvent = Some(format!("{dry}{solv_name}"));
        } else if base.contains('/')
            && base
                .split('/')
                .all(|s| s == "solv" || s.strip_prefix("solv").is_some_and(is_digits))
        {
            let dry = if is_dry { "anhydrous " } else { "" };
            let joined = base
                .split('/')
                .map(|s| expand_solvent(s, reagents, Some(reagent_table)))
                .collect::<Vec<_>>()
                .join("/");
            solvent = Some(format!("{dry}{joined}"));
        } else if base.strip_prefix('R').is_some_and(is_digits) {
            let dry = if is_dry { "anhydrous " } else { "" };
            let expanded =
                expand_reagent_with_amount(base, reagents, reagent_table, include_amounts);
            reagent_names.push(format!("{dry}{expanded}"));
        }
    }

    let atmos = setup.atmosphere.as_deref();
    let second_step = reaction_steps.get(1).map(String::as_str);
    let vessel_clean = is_clean_vessel(setup);
    let vessel_adds_context = setup.dried
        || setup.vessel_size.is_some()
        || !setup.extras.is_empty()
        || !setup.descriptors.is_empty()
        || setup.pressure.is_some();
    let compound_focused =
        !reagent_names.is_empty() && solvent.is_some() && !(vessel_clean && vessel_adds_context);
    let first_has_duration = overnight || first_stir_mins.is_some() || microwave_temp.is_some();

    let should_merge_stock = second_step.is_some_and(is_stock_solution_addition)
        && compound_focused
        && !first_has_duration;
    let should_merge_simple = !should_merge_stock
        && second_step.is_some_and(is_simple_reagent_addition)
        && compound_focused
        && !first_has_duration;

    let mut skip_second = false;

    if should_merge_stock {
        let first_part = generate_first_sentence(
            setup,
            &reagent_names,
            solvent.as_deref(),
            temp.as_deref(),
            atmos,
            phase_mod,
            reagent_table,
            false,
            false,
        );
        let (stock_text, dur) = format_stock_solution_for_merge(
            second_step.unwrap_or(""),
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
            temp.as_deref(),
            atmos,
            phase_mod,
            reagent_table,
            false,
            false,
        );
        let (simple_text, dur) = format_simple_reagent_for_merge(
            second_step.unwrap_or(""),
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
        paragraphs.push(generate_first_sentence(
            setup,
            &reagent_names,
            solvent.as_deref(),
            temp.as_deref(),
            atmos,
            phase_mod,
            reagent_table,
            true,
            compound_focused,
        ));
    }

    // Emit pressure / sparge / freeze-pump-thaw setup sentences
    if let Some(press) = &setup.pressure {
        paragraphs.push(format_pressure_sentence(press));
    }
    for extra in &setup.extras {
        if extra.starts_with("sparged") || extra.starts_with("degassed") {
            paragraphs.push(format!("The solution was {extra}."));
        }
    }

    if let Some(mins) = sonicate_mins {
        paragraphs.push(format!(
            "The mixture was sonicated for {}.",
            format_minutes(mins)
        ));
    } else if sonicate_seen {
        paragraphs.push("The mixture was sonicated until homogeneous.".to_owned());
    }

    if let Some(mw_temp) = microwave_temp {
        let mut s = format!(
            "The reaction mixture was heated under microwave irradiation at {}",
            format_temperature(&mw_temp)
        );
        if let Some(mins) = first_stir_mins {
            s.push_str(&format!(" for {}", format_minutes(mins)));
        } else if overnight {
            s.push_str(" overnight");
        }
        s.push('.');
        paragraphs.push(s);
    } else {
        if overnight {
            paragraphs.push("The reaction mixture was stirred overnight.".to_owned());
        }
        if let Some(mins) = first_stir_mins {
            paragraphs.push(format!(
                "The reaction mixture was stirred for {}.",
                format_minutes(mins)
            ));
        }
    }

    let skip = if skip_second { 2 } else { 1 };
    let remaining = generate_reaction_prose(
        reaction_steps,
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
    temp: Option<&str>,
    atmos: Option<&str>,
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
    let vessel_adds_context = setup.dried
        || setup.vessel_size.is_some()
        || !setup.extras.is_empty()
        || !setup.descriptors.is_empty()
        || setup.pressure.is_some();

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
        if vessel_clean && vessel_adds_context {
            format!("To {vessel_phrase} was added {list}")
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
        let a_fmt = lookup_atmosphere(a).unwrap_or(a);
        sentence.push_str(&format!(" under {a_fmt}"));
    }
    if add_period {
        sentence.push('.');
    }
    sentence
}

fn generate_reaction_prose(
    steps: &[String],
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
    skip_count: usize,
) -> Vec<String> {
    let mut sentences = Vec::new();
    let slice = if skip_count < steps.len() {
        &steps[skip_count..]
    } else {
        &[]
    };

    for step in slice {
        let s = step.trim();
        if s.is_empty() || s.starts_with("until-") {
            continue;
        }
        if s == "filter" || s == "filt" {
            sentences.push("The mixture was filtered.".to_owned());
            continue;
        }
        if s == "filter-celite" {
            sentences.push("The mixture was filtered through a pad of Celite.".to_owned());
            continue;
        }
        if matches!(s, "conc" | "concentrate" | "concentrated") {
            sentences.push("The mixture was concentrated.".to_owned());
            continue;
        }

        // Photochemistry: hv-400nm_sparge-O2_stir60, hv-blue_stir30, hv-365nm_overnight
        if let Some(rest) = s.strip_prefix("hv-") {
            sentences.push(format_photochem_sentence(rest));
            continue;
        }

        // Mid-reaction sparging: sparge-n2_stir5 or sparge-O3_until-"persistent blue color"
        if let Some(rest) = s.strip_prefix("sparge-") {
            let mut parts = rest.split('_');
            let gas_raw = parts.next().unwrap_or("");
            let gas = lookup_atmosphere(gas_raw).unwrap_or(gas_raw);
            let mut dur: Option<String> = None;
            let mut until_endpoint: Option<String> = None;
            for seg in parts {
                if let Some(ep) = parse_until_endpoint(seg) {
                    until_endpoint = Some(ep);
                } else if dur.is_none() {
                    dur = parse_duration_token(seg);
                }
            }
            let mut sent = format!("The reaction mixture was sparged with {gas}");
            if let Some(ep) = until_endpoint {
                sent.push_str(&format!(" until {ep}"));
            }
            if let Some(d) = dur {
                if d == "overnight" {
                    sent.push_str(" overnight");
                } else {
                    sent.push_str(&format!(" for {d}"));
                }
            }
            sent.push('.');
            sentences.push(sent);
            continue;
        }

        // Mid-reaction quench: quench-water, quench-satNH4Cl_stir60, quench-2MHCl_until-"pH2"
        if let Some(rest) = s.strip_prefix("quench-") {
            let mut until_endpoint: Option<String> = None;
            let mut core_parts = Vec::new();
            for seg in rest.split('_') {
                if let Some(clean) = parse_until_endpoint(seg) {
                    until_endpoint = Some(clean);
                } else {
                    core_parts.push(seg);
                }
            }
            let core = core_parts.join("_");
            let (base, dur) = split_first_duration(&core);
            let qname = expand_aqueous_token(base, reagents);
            let mut sent = format!("The reaction was quenched with {qname}");
            if let Some(ep) = until_endpoint {
                sent.push_str(&format!(" until {ep}"));
            }
            if let Some(d) = dur {
                sent.push_str(&format!(" and stirred for {d}"));
            }
            sent.push('.');
            sentences.push(sent);
            continue;
        }

        // Microwave standalone: microwave150_stir30 or _microwave150_stir30
        let mw_trimmed = s.strip_prefix('_').unwrap_or(s);
        if let Some(rest) = mw_trimmed.strip_prefix("microwave") {
            let mut parts = rest.split('_');
            let temp_raw = parts.next().unwrap_or("");
            let dur = parts.find_map(parse_duration_token);
            let mut sent = format!(
                "The reaction mixture was heated under microwave irradiation at {}",
                format_temperature(temp_raw)
            );
            if let Some(d) = dur {
                sent.push_str(&format!(" for {d}"));
            }
            sent.push('.');
            sentences.push(sent);
            continue;
        }

        // Sonication standalone: _sonicate15 / sonicate30
        if let Some(rest) = mw_trimmed.strip_prefix("sonicate") {
            if let Ok(mins) = rest.parse::<u64>() {
                sentences.push(format!(
                    "The mixture was sonicated for {}.",
                    format_minutes(mins)
                ));
                continue;
            }
        }

        // Treatment / load / store / dilute / conc-##C in reaction
        if let Some(rest) = s.strip_prefix("treat-") {
            sentences.push(format_treat_sentence(rest, reagents));
            continue;
        }
        if let Some(rest) = s.strip_prefix("load-") {
            let support = match rest.to_ascii_lowercase().as_str() {
                "celite" => "Celite".to_owned(),
                "silica" => "silica gel".to_owned(),
                other => other.to_owned(),
            };
            sentences.push(format!("The crude material was loaded onto {support}."));
            continue;
        }
        if let Some(rest) = s.strip_prefix("store-") {
            let temp = format_temperature(rest.trim_end_matches('C'));
            sentences.push(format!("The mixture was stored at {temp}."));
            continue;
        }
        if let Some(rest) = s.strip_prefix("dilute-") {
            let diluent = expand_solvent(rest, reagents, Some(reagent_table));
            sentences.push(format!("The mixture was diluted with {diluent}."));
            continue;
        }
        if let Some(rest) = s.strip_prefix("conc-") {
            if let Some(temp_num) = rest.strip_suffix('C') {
                let temp = format_temperature(temp_num);
                sentences.push(format!("The mixture was concentrated at {temp}."));
                continue;
            }
        }

        // Reflux standalone: reflux, reflux_stir120
        if s == "reflux" || s.starts_with("reflux_") {
            let dur = s.split('_').skip(1).find_map(parse_duration_token);
            match dur {
                Some(d) if d == "overnight" => {
                    sentences
                        .push("The reaction mixture was heated at reflux overnight.".to_owned());
                }
                Some(d) => {
                    sentences.push(format!(
                        "The reaction mixture was heated at reflux for {d}."
                    ));
                }
                None => {
                    sentences.push("The reaction mixture was heated at reflux.".to_owned());
                }
            }
            continue;
        }

        // Duration only: _stir60 / stir60 / _overnight / overnight
        if mw_trimmed == "overnight" {
            sentences.push("The reaction mixture was stirred overnight.".to_owned());
            continue;
        }
        if let Some(d) = parse_duration_token(mw_trimmed) {
            if d == "overnight" {
                sentences.push("The reaction mixture was stirred overnight.".to_owned());
            } else {
                sentences.push(format!("The reaction mixture was stirred for {d}."));
            }
            continue;
        }

        // Temperature change with optional duration: warm-to-60_stir16hr, cool-to--78, warm-to-roomtemp_overnight
        if s.starts_with("warm-to-") || s.starts_with("cool-to-") {
            sentences.push(format_temp_change_sentence(s, "The reaction mixture"));
            continue;
        }

        // Stock solution addition: [R2-THF-0.8M]_dropwise15_stir30
        if s.starts_with('[') {
            if let Some((sent, dur)) =
                format_stock_solution_standalone(s, reagents, reagent_table, include_amounts)
            {
                sentences.push(sent);
                if let Some(d) = dur {
                    if d == "overnight" {
                        sentences.push("The reaction mixture was stirred overnight.".to_owned());
                    } else {
                        sentences.push(format!("The reaction mixture was stirred for {d}."));
                    }
                }
                continue;
            }
        }

        // Multi-reagent simultaneous addition: R1+R2+R3_dropwise_stir60
        if s.contains('+') {
            emit_multi_reagent_addition(
                s,
                reagents,
                reagent_table,
                include_amounts,
                &mut sentences,
            );
            continue;
        }

        // Single reagent / solvent addition with modifiers: R2_temp0_dropwise15_stir30
        emit_single_reagent_addition(s, reagents, reagent_table, include_amounts, &mut sentences);
    }

    sentences
}

fn generate_workup_prose(
    steps: &[String],
    reagents: &BTreeMap<String, ParsedReagentEntry>,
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

    for raw_step in steps {
        let step = raw_step.trim();
        if step.is_empty() || step == "none" {
            continue;
        }

        if step.starts_with("warm-to-") || step.starts_with("cool-to-") {
            sentences.push(format_temp_change_sentence(step, "The mixture"));
            continue;
        }

        // Quench: quench-satNH4Cl, quench-"Rochelle's salt", quench-satNH4Cl_stir60, quench-2MHCl_until-"pH2"
        if let Some(rest) = step
            .strip_prefix("quench-")
            .or_else(|| step.strip_prefix("q-"))
        {
            let mut until_endpoint: Option<String> = None;
            let mut core_parts = Vec::new();
            for seg in rest.split('_') {
                if let Some(clean) = parse_until_endpoint(seg) {
                    until_endpoint = Some(clean);
                } else {
                    core_parts.push(seg);
                }
            }
            let core = core_parts.join("_");
            let (before_dur, dur) = split_first_duration(&core);
            let (q_tok, vol_opt) = split_trailing_volume(before_dur);
            let expanded = expand_aqueous_token(q_tok, reagents);
            let vol = vol_opt.map(|v| format!(" ({v})")).unwrap_or_default();
            let mut sent = format!("The reaction was quenched with {expanded}{vol}");
            if let Some(ep) = until_endpoint {
                sent.push_str(&format!(" until {ep}"));
            }
            if let Some(d) = dur {
                sent.push_str(&format!(" and stirred for {d}"));
            }
            sent.push('.');
            sentences.push(sent);
            continue;
        }

        // Dilute: dilute-Et2O-100ml, dilute-water
        if let Some(rest) = step.strip_prefix("dilute-") {
            let (solv_tok, vol_opt) = split_trailing_volume(rest);
            let solv = expand_solvent(solv_tok, reagents, None);
            let vol = vol_opt.map(|v| format!(" ({v})")).unwrap_or_default();
            sentences.push(format!("The mixture was diluted with {solv}{vol}."));
            continue;
        }

        // Treat: treat-thiourea_sonicate15, treat-charcoal, treat-R3_until-"pH2"
        if let Some(rest) = step.strip_prefix("treat-") {
            sentences.push(format_treat_sentence(rest, reagents));
            continue;
        }

        if step == "charcoal" {
            sentences.push("The mixture was treated with activated charcoal.".to_owned());
            continue;
        }

        // Transfer to separatory funnel
        if let Some(rest) = step.strip_prefix("transfer-") {
            let (dest, vol_opt) = split_trailing_volume(rest);
            has_transfer = true;
            had_transfer_or_wash = true;
            in_sep_funnel = true;
            if matches!(dest.to_ascii_lowercase().as_str(), "sepfunnel" | "sep") {
                transfer_solvent.clear();
                transfer_volume.clear();
            } else {
                transfer_solvent = expand_solvent(dest, reagents, None);
                transfer_volume = vol_opt.map(|v| format!(" ({v})")).unwrap_or_default();
            }
            continue;
        }

        // Storage: store-4C_overnight, store-freezer
        if let Some(rest) = step.strip_prefix("store-") {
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
            let (place_raw, dur) = split_first_duration(rest);
            let place = if let Some(num) = place_raw.strip_suffix('C') {
                format_temperature(num)
            } else {
                place_raw.replace('-', " ")
            };
            let mut sent = format!("The mixture was stored at {place}");
            if let Some(d) = dur {
                if d == "overnight" {
                    sent.push_str(" overnight");
                } else {
                    sent.push_str(&format!(" for {d}"));
                }
            }
            sent.push('.');
            sentences.push(sent);
            continue;
        }

        // Bare extract resilience when `extract` appears without a solvent segment
        if step == "extract" || step == "ext" {
            if has_transfer {
                flush_transfer_and_washes(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut sentences,
                );
            }
            extract_count = extract_count.max(1);
            in_sep_funnel = true;
            sentences.push("The reaction mixture was extracted.".to_owned());
            continue;
        }

        // Extract: extract-EtOAc-x3, extract-Et2O-50ml-x3
        if let Some(rest) = step
            .strip_prefix("extract-")
            .or_else(|| step.strip_prefix("ext-"))
        {
            if has_transfer {
                flush_transfer_and_washes(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut sentences,
                );
            }
            let (before_x, times) = split_trailing_repeat(rest);
            let (solv_tok, vol_opt) = split_trailing_volume(before_x);
            let solv = expand_solvent(solv_tok, reagents, None);
            extract_count = times;
            in_sep_funnel = true;
            let vol_phrase = format_vol_and_repeat(vol_opt.as_deref(), times);
            sentences.push(format!(
                "The reaction mixture was extracted with {solv}{vol_phrase}."
            ));
            continue;
        }

        // Partition (legacy): partition-satNH4Cl-EtOAc
        if let Some(rest) = step.strip_prefix("partition-") {
            let parts: Vec<&str> = rest.split('-').collect();
            if parts.len() >= 2 {
                if has_transfer {
                    flush_transfer_and_washes(
                        &mut has_transfer,
                        &mut transfer_solvent,
                        &mut transfer_volume,
                        &mut wash_ops,
                        &mut sentences,
                    );
                }
                let aq = expand_aqueous_token(parts[0], reagents);
                let org = expand_solvent(parts[parts.len() - 1], reagents, None);
                sentences.push(format!(
                    "The reaction mixture was partitioned between {aq} and {org}."
                ));
                extract_count = 1;
                in_sep_funnel = true;
            }
            continue;
        }

        // Wash: wash-brine, wash-H2O-x3, wash-10%CuSO4, wash-brine-50ml-x2
        if let Some(rest) = step
            .strip_prefix("wash-")
            .or_else(|| step.strip_prefix("w-"))
        {
            let (before_x, times) = split_trailing_repeat(rest);
            let (reag_tok, vol_opt) = split_trailing_volume(before_x);
            let expanded = expand_aqueous_token(reag_tok, reagents);
            let vol_phrase = format_vol_and_repeat(vol_opt.as_deref(), times);
            if in_sep_funnel {
                wash_ops.push(format!("washed with {expanded}{vol_phrase}"));
                had_transfer_or_wash = true;
            } else {
                sentences.push(format!(
                    "The mixture was washed with {expanded}{vol_phrase}."
                ));
            }
            continue;
        }

        // Dry: dry, dry-Na2SO4, dry-MgSO4
        if step == "dry" || step.starts_with("dry-") {
            let agent_raw = step.strip_prefix("dry-").unwrap_or("");
            let agent_clean = agent_raw.split('_').next().unwrap_or("");
            let agent = lookup_drying_agent(agent_clean)
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    if agent_clean.is_empty() {
                        "Na\u{2082}SO\u{2084}".to_owned()
                    } else {
                        apply_subscripts(agent_clean)
                    }
                });
            if in_sep_funnel {
                final_ops.push(format!("dried over {agent}"));
            } else {
                sentences.push(format!("The mixture was dried over {agent}."));
            }
            continue;
        }

        // Filter
        if step == "filter" || step == "filt" {
            if in_sep_funnel {
                final_ops.push("filtered".to_owned());
            } else {
                sentences.push("The mixture was filtered.".to_owned());
            }
            continue;
        }
        if let Some(medium) = step.strip_prefix("filter-") {
            let phrase = if medium.eq_ignore_ascii_case("celite") {
                "filtered through a pad of Celite".to_owned()
            } else {
                format!("filtered through {medium}")
            };
            if in_sep_funnel {
                final_ops.push(phrase);
            } else {
                sentences.push(format!("The mixture was {phrase}."));
            }
            continue;
        }

        // Concentrate (standard & non-standard spelling resilience)
        if matches!(step, "conc" | "con" | "concentrate" | "concentrated") {
            if in_sep_funnel {
                final_ops.push("concentrated".to_owned());
            } else {
                sentences.push("The mixture was concentrated.".to_owned());
            }
            continue;
        }

        // Azeotropic drying: conc-azeotrope-toluene-40C-x3
        if let Some(rest) = step
            .strip_prefix("conc-azeotrope-")
            .or_else(|| step.strip_prefix("azeotrope-"))
        {
            let (before_x, times) = split_trailing_repeat(rest);
            let (solv_raw, temp_str) = match before_x.rsplit_once('-') {
                Some((s, t))
                    if t.ends_with('C') && t[..t.len() - 1].chars().all(|c| c.is_ascii_digit()) =>
                {
                    (s, format!(" at {}", format_temperature(&t[..t.len() - 1])))
                }
                _ => (before_x, String::new()),
            };
            let solv = expand_solvent(solv_raw, reagents, None);
            let rep = if times > 1 {
                format!(" ({times}\u{00D7})")
            } else {
                String::new()
            };
            let op = format!("concentrated and azeotroped with {solv}{temp_str}{rep}");
            if in_sep_funnel {
                final_ops.push(op);
            } else {
                sentences.push(format!("The mixture was {op}."));
            }
            continue;
        }
    }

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

    sentences
}

fn generate_purification_prose(
    purif: &PurificationInfo,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    product_name: &str,
    options: &DecoderOptions,
) -> Vec<String> {
    if purif.method.is_none() && purif.appearance.is_none() {
        return Vec::new();
    }

    let mut phrase = String::new();
    if let Some(method) = &purif.method {
        if method.starts_with("flash-normal") {
            phrase = "Purification was accomplished by silica gel flash column chromatography"
                .to_owned();
        } else if method.starts_with("flash-reverse") {
            phrase =
                "Purification was accomplished by reverse-phase flash chromatography".to_owned();
        } else if method.starts_with("flash-vacuum") || method.starts_with("flash-vac") {
            phrase = "Purification was accomplished by silica gel vacuum column chromatography"
                .to_owned();
        } else if let Some(solv) = method.strip_prefix("recryst-") {
            let expanded = solv
                .split('/')
                .map(|s| expand_solvent(s, reagents, None))
                .collect::<Vec<_>>()
                .join("/");
            phrase = format!("Recrystallization from {expanded}");
        } else if let Some(solv) = method.strip_prefix("triturate-") {
            let expanded = expand_solvent(solv, reagents, None);
            phrase = format!("Trituration with {expanded}");
        } else if method.starts_with("distill") {
            phrase = if method.contains("vacuum") {
                "Purification was accomplished by vacuum distillation".to_owned()
            } else {
                "Purification was accomplished by distillation".to_owned()
            };
            if let Some(bp_pos) = method.find("-bp") {
                let bp = format_bp_range(&method[bp_pos + 3..]);
                phrase.push_str(&format!(" (bp {bp} \u{00B0}C)"));
            }
        }
    }

    if let Some(eluent) = &purif.eluent {
        if let Some(formatted) = format_eluent(eluent, reagents) {
            if phrase.is_empty() && purif.loading.as_deref() == Some("load-direct") {
                phrase = format!(
                    "The crude mixture was loaded directly onto a silica gel column and eluted with {formatted}"
                );
            } else {
                phrase.push_str(&format!(" ({formatted})"));
            }
        }
    }

    if let Some(load) = &purif.loading {
        if load == "load-direct"
            && !phrase.is_empty()
            && !phrase.starts_with("The crude mixture was loaded directly")
        {
            phrase = format!("The crude mixture was loaded directly onto the column. {phrase}");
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

    if let Some(yld) = &options.product_yield {
        product_parts.push(format!("({yld})"));
    }

    if let Some(app) = &purif.appearance {
        if app != "unknown" {
            let parts: Vec<&str> = app.split('-').collect();
            let last = parts.last().copied().unwrap_or(app);
            let form = lookup_product_form(last).unwrap_or(last);
            let color = if parts.len() > 1 {
                parts[..parts.len() - 1].join(" ")
            } else {
                String::new()
            };
            let article = if form.ends_with('s') { "" } else { "a " };
            if color.is_empty() {
                product_parts.push(format!("as {article}{form}"));
            } else {
                product_parts.push(format!("as {article}{color} {form}"));
            }
        }
    }

    if !phrase.is_empty() {
        let verb = if phrase.starts_with("Recrystallization") || phrase.starts_with("Trituration") {
            "afforded"
        } else {
            "affording"
        };
        phrase.push_str(&format!(" {verb} {}.", product_parts.join(" ")));
        vec![phrase]
    } else if purif.appearance.as_deref().is_some_and(|a| a != "unknown") {
        vec![format!(
            "The crude residue afforded {}.",
            product_parts.join(" ")
        )]
    } else {
        Vec::new()
    }
}

fn format_bp_range(raw: &str) -> String {
    let cleaned =
        if raw.ends_with('C') && raw.len() >= 2 && raw.as_bytes()[raw.len() - 2].is_ascii_digit() {
            &raw[..raw.len() - 1]
        } else {
            raw
        };
    let chars: Vec<char> = cleaned.chars().collect();
    let mut out = String::with_capacity(cleaned.len() + 4);
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '-'
            && i > 0
            && i + 1 < chars.len()
            && chars[i - 1].is_ascii_digit()
            && chars[i + 1].is_ascii_digit()
        {
            out.push('\u{2013}');
        } else {
            out.push(ch);
        }
    }
    out
}

// ============================================================================
// HELPER FORMATTERS
// ============================================================================

fn is_clean_vessel(setup: &SetupInfo) -> bool {
    if lookup_vessel_phrase(&setup.vessel).is_none() {
        return false;
    }
    if let Some(sz) = &setup.vessel_size {
        let lower = sz.to_ascii_lowercase();
        let ok = ["ml", "dram", "l"].iter().any(|u| {
            lower
                .strip_suffix(u)
                .is_some_and(|n| n.trim().parse::<f64>().is_ok())
        });
        if !ok {
            return false;
        }
    }
    true
}

fn generate_vessel_phrase(setup: &SetupInfo) -> String {
    let mut parts = Vec::new();
    if setup.dried {
        parts.push("flame-dried".to_owned());
    }
    if setup.sealed && !matches!(setup.vessel.as_str(), "bomb" | "parr" | "autoclave") {
        parts.push("sealed".to_owned());
    }
    if let Some(sz) = &setup.vessel_size {
        parts.push(format_vessel_size(sz));
    }
    for d in &setup.descriptors {
        parts.push(d.clone());
    }
    let vessel_name = lookup_vessel_phrase(&setup.vessel).unwrap_or(&setup.vessel);
    parts.push(vessel_name.to_owned());

    let mut phrase = format!("a {}", parts.join(" "));
    let mut equip = vec!["a stir bar".to_owned()];
    for e in &setup.extras {
        if !e.starts_with("sparged") && !e.starts_with("degassed") {
            equip.push(e.clone());
        }
    }
    if !equip.is_empty() {
        phrase.push_str(&format!(" equipped with {}", serialize_list(&equip)));
    }
    phrase
}

fn format_pressure_sentence(tok: &str) -> String {
    let parts: Vec<&str> = tok.split('-').collect();
    let gas = lookup_atmosphere(parts[0]).unwrap_or(parts[0]);
    let pressure = parts.get(1).copied().unwrap_or("");
    let pressure_fmt = pressure
        .replace("psi", " psi")
        .replace("bar", " bar")
        .replace("atm", " atm");
    let mut sent = format!("The vessel was pressurized with {gas} ({pressure_fmt})");
    if let Some(temp_raw) = parts.get(2) {
        let t = format_temperature(temp_raw.trim_end_matches('C'));
        sent.push_str(&format!(" at {t}"));
    }
    sent.push('.');
    sent
}

fn format_photochem_sentence(rest: &str) -> String {
    let mut parts = rest.split('_');
    let light_raw = parts.next().unwrap_or("");
    let light = if let Some(nm) = light_raw.strip_suffix("nm") {
        format!("{nm} nm light")
    } else {
        format!("{light_raw} light")
    };
    let mut sparge_gas: Option<String> = None;
    let mut duration: Option<String> = None;
    for p in parts {
        if let Some(g) = p.strip_prefix("sparge-") {
            sparge_gas = Some(lookup_atmosphere(g).unwrap_or(g).to_owned());
        } else if let Some(d) = parse_duration_token(p) {
            duration = Some(d);
        }
    }
    let mut sent = format!("The reaction mixture was irradiated with {light}");
    if let Some(gas) = sparge_gas {
        sent.push_str(&format!(" while sparging with {gas}"));
    }
    if let Some(dur) = duration {
        if dur == "overnight" {
            sent.push_str(" overnight");
        } else {
            sent.push_str(&format!(" for {dur}"));
        }
    }
    sent.push('.');
    sent
}

fn format_temp_change_sentence(step: &str, subject: &str) -> String {
    let is_warm = step.starts_with("warm-to-");
    let rest = step
        .strip_prefix("warm-to-")
        .or_else(|| step.strip_prefix("cool-to-"))
        .unwrap_or("");
    let (temp_raw, dur) = split_first_duration(rest);
    let temp_fmt = format_temperature(temp_raw);
    let is_rt = matches!(temp_raw.to_ascii_lowercase().as_str(), "roomtemp" | "rt");

    let base = if is_warm {
        if is_rt {
            format!("{subject} was allowed to warm to {temp_fmt}")
        } else {
            format!("{subject} was heated to {temp_fmt}")
        }
    } else {
        format!("{subject} was cooled to {temp_fmt}")
    };

    match dur {
        Some(d) if d == "overnight" => format!("{base} and stirred overnight."),
        Some(d) => format!("{base} and stirred for {d}."),
        None => format!("{base}."),
    }
}

fn parse_until_endpoint(seg: &str) -> Option<String> {
    let ep = seg.strip_prefix("until-")?;
    let raw = ep
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .map_or_else(|| ep.replace('-', " "), str::to_owned);
    if let Some(rest) = raw.strip_prefix("pH").or_else(|| raw.strip_prefix("ph")) {
        if rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            return Some(format!("pH {rest}"));
        }
    }
    Some(raw)
}

fn format_treat_sentence(rest: &str, reagents: &BTreeMap<String, ParsedReagentEntry>) -> String {
    let mut sonicate_mins: Option<u64> = None;
    let mut until_endpoint: Option<String> = None;
    let mut base_parts = Vec::new();

    for seg in rest.split('_') {
        if let Some(mins_str) = seg.strip_prefix("sonicate") {
            if let Ok(m) = mins_str.parse::<u64>() {
                sonicate_mins = Some(m);
                continue;
            }
        }
        if let Some(clean) = parse_until_endpoint(seg) {
            until_endpoint = Some(clean);
            continue;
        }
        base_parts.push(seg);
    }

    let base = base_parts.join("_");
    let reagent = if base == "charcoal" {
        "activated charcoal".to_owned()
    } else if base.strip_prefix('R').is_some_and(is_digits) {
        expand_solvent(&base, reagents, None)
    } else if let Some(known) = lookup_quench_reagent(&base) {
        known.to_owned()
    } else {
        base.replace('-', " ")
    };

    let mut sent = format!("The mixture was treated with {reagent}");
    if let Some(ep) = until_endpoint {
        sent.push_str(&format!(" until {ep}"));
    }
    if let Some(m) = sonicate_mins {
        sent.push_str(&format!(" and sonicated for {}", format_minutes(m)));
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

fn is_stock_solution_addition(step: &str) -> bool {
    step.starts_with('[') && step.contains(']')
}

fn is_simple_reagent_addition(step: &str) -> bool {
    let s = step.strip_prefix('~').unwrap_or(step);
    let mut parts = s.split('_');
    let Some(base) = parts.next() else {
        return false;
    };
    if !base.strip_prefix('R').is_some_and(is_digits) {
        return false;
    }
    parts.all(|p| {
        p.starts_with("dropwise")
            || p.starts_with("portions")
            || p == "overnight"
            || p.starts_with("stir")
    })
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

fn format_stock_solution_for_merge(
    step: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> (String, Option<String>) {
    let Some((reag_name, conc, solv_fmt, manner, dur)) =
        parse_stock_solution_step(step, reagents, reagent_table, include_amounts)
    else {
        return (String::new(), None);
    };
    let label = format_stock_label(&reag_name, conc.as_deref(), &solv_fmt);
    let mut text = format!("was added {label}");
    if let Some(m) = manner {
        text.push_str(&format!(" {m}"));
    }
    text.push('.');
    (text, dur)
}

fn format_stock_solution_standalone(
    step: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> Option<(String, Option<String>)> {
    let (reag_name, conc, solv_fmt, manner, dur) =
        parse_stock_solution_step(step, reagents, reagent_table, include_amounts)?;
    let label = format_stock_label(&reag_name, conc.as_deref(), &solv_fmt);
    let mut text = format!("{} was added", capitalize(&label));
    if let Some(m) = manner {
        text.push_str(&format!(" {m}"));
    }
    text.push('.');
    Some((text, dur))
}

#[allow(clippy::type_complexity)]
fn parse_stock_solution_step(
    step: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> Option<(
    String,
    Option<String>,
    String,
    Option<String>,
    Option<String>,
)> {
    let close = step.find(']')?;
    let inside = &step[1..close];
    let tail = step[close + 1..].trim_start_matches('_');
    let parts: Vec<&str> = inside.split('-').collect();
    if parts.len() < 2 {
        return None;
    }
    let reag_ref = parts[0];
    let solv_raw = parts[1].trim_start_matches('~');
    let conc = parts
        .get(2)
        .filter(|c| !c.eq_ignore_ascii_case("unspec"))
        .map(|s| (*s).to_owned());

    let reag_name = expand_reagent_with_amount(reag_ref, reagents, reagent_table, include_amounts);
    let solv_fmt = solv_raw
        .split('/')
        .map(|s| expand_solvent(s, reagents, Some(reagent_table)))
        .collect::<Vec<_>>()
        .join("/");

    let mut manner = None;
    let mut dur = None;
    for seg in tail.split('_').filter(|s| !s.is_empty()) {
        if let Some(m) = format_delivery_modifier(seg) {
            manner = Some(m);
        } else if let Some(d) = parse_duration_token(seg) {
            dur = Some(d);
        }
    }
    Some((reag_name, conc, solv_fmt, manner, dur))
}

fn format_simple_reagent_for_merge(
    step: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> (String, Option<String>) {
    let is_dry = step.starts_with('~');
    let bare = step.trim_start_matches('~');
    let mut parts = bare.split('_');
    let base = parts.next().unwrap_or("");
    let dry = if is_dry { "anhydrous " } else { "" };
    let name = format!(
        "{dry}{}",
        expand_reagent_with_amount(base, reagents, reagent_table, include_amounts)
    );

    let mut manner = None;
    let mut dur = None;
    for seg in parts {
        if let Some(m) = format_delivery_modifier(seg) {
            manner = Some(m);
        } else if let Some(d) = parse_duration_token(seg) {
            dur = Some(d);
        }
    }

    let mut text = format!("was added {name}");
    if let Some(m) = manner {
        text.push_str(&format!(" {m}"));
    }
    text.push('.');
    (text, dur)
}

fn emit_multi_reagent_addition(
    step: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
    sentences: &mut Vec<String>,
) {
    let mut all_items = Vec::new();
    let mut solvents = Vec::new();
    let mut solutes = Vec::new();
    let mut manner: Option<String> = None;
    let mut dur: Option<String> = None;
    let mut temp: Option<String> = None;

    for raw_part in step.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        let is_dry = raw_part.starts_with('~');
        let bare = raw_part.trim_start_matches('~');
        let mut segs = bare.split('_');
        let base = segs.next().unwrap_or("");
        let dry = if is_dry { "anhydrous " } else { "" };
        if base == "solv" || base.strip_prefix("solv").is_some_and(is_digits) {
            let item = format!(
                "{dry}{}",
                expand_solvent_with_amount(base, reagents, reagent_table, include_amounts)
            );
            solvents.push(item.clone());
            all_items.push(item);
        } else if base.contains('/')
            && base.split('/').all(|s| {
                let p = s.trim_start_matches('~');
                p == "solv" || p.strip_prefix("solv").is_some_and(is_digits)
            })
        {
            let joined = base
                .split('/')
                .map(|s| {
                    let part_dry = if s.starts_with('~') { "anhydrous " } else { "" };
                    format!(
                        "{part_dry}{}",
                        expand_solvent(s.trim_start_matches('~'), reagents, Some(reagent_table))
                    )
                })
                .collect::<Vec<_>>()
                .join("/");
            let item = format!("{dry}{joined}");
            solvents.push(item.clone());
            all_items.push(item);
        } else if base == "crude" {
            let item = "the crude material".to_owned();
            solutes.push(item.clone());
            all_items.push(item);
        } else if base.strip_prefix('R').is_some_and(is_digits) {
            let item = format!(
                "{dry}{}",
                expand_reagent_with_amount(base, reagents, reagent_table, include_amounts)
            );
            solutes.push(item.clone());
            all_items.push(item);
        } else {
            let item = format!(
                "{dry}{}",
                expand_solvent(base, reagents, Some(reagent_table))
            );
            solutes.push(item.clone());
            all_items.push(item);
        }
        for seg in segs {
            if let Some(m) = format_delivery_modifier(seg) {
                manner = Some(m);
            } else if let Some(d) = parse_duration_token(seg) {
                dur = Some(d);
            } else if let Some(t) = extract_temp_from_segment(seg) {
                temp = Some(t);
            }
        }
    }

    let mut sent = if !solvents.is_empty() && !solutes.is_empty() {
        let verb = if solutes.len() > 1 { "were" } else { "was" };
        format!(
            "{} {verb} dissolved in {}",
            capitalize(&serialize_list(&solutes)),
            serialize_list(&solvents)
        )
    } else {
        let verb = if all_items.len() > 1 { "were" } else { "was" };
        format!("{} {verb} added", capitalize(&serialize_list(&all_items)))
    };
    if let Some(m) = manner {
        sent.push_str(&format!(" {m}"));
    }
    if let Some(ref t) = temp {
        sent.push_str(&format!(" at {t}"));
    }
    sent.push('.');
    sentences.push(sent);

    if let Some(d) = dur {
        let tp = temp.map(|t| format!(" at {t}")).unwrap_or_default();
        if d == "overnight" {
            sentences.push(format!("The reaction mixture was stirred{tp} overnight."));
        } else {
            sentences.push(format!("The reaction mixture was stirred{tp} for {d}."));
        }
    }
}

fn emit_single_reagent_addition(
    step: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
    sentences: &mut Vec<String>,
) {
    let is_dry = step.starts_with('~');
    let bare = step.trim_start_matches('~');
    let mut segs = bare.split('_');
    let base = segs.next().unwrap_or("");
    if !(base.strip_prefix('R').is_some_and(is_digits)
        || base == "solv"
        || base.strip_prefix("solv").is_some_and(is_digits)
        || base == "crude")
    {
        return;
    }

    let dry = if is_dry { "anhydrous " } else { "" };
    let name = if base.strip_prefix('R').is_some_and(is_digits) {
        format!(
            "{dry}{}",
            expand_reagent_with_amount(base, reagents, reagent_table, include_amounts)
        )
    } else if base == "crude" {
        "the crude material".to_owned()
    } else {
        format!(
            "{dry}{}",
            expand_solvent(base, reagents, Some(reagent_table))
        )
    };

    let mut temp: Option<String> = None;
    let mut manner: Option<String> = None;
    let mut dur: Option<String> = None;

    for seg in segs {
        if let Some(t) = extract_temp_from_segment(seg) {
            temp = Some(t);
        } else if let Some(m) = format_delivery_modifier(seg) {
            manner = Some(m);
        } else if let Some(d) = parse_duration_token(seg) {
            dur = Some(d);
        }
    }

    let mut sent = format!("{} was added", capitalize(&name));
    if let Some(m) = manner {
        sent.push_str(&format!(" {m}"));
    }
    if let Some(ref t) = temp {
        sent.push_str(&format!(" at {t}"));
    }
    sent.push('.');
    sentences.push(sent);

    if let Some(d) = dur {
        let tp = temp.map(|t| format!(" at {t}")).unwrap_or_default();
        if d == "overnight" {
            sentences.push(format!("The reaction mixture was stirred{tp} overnight."));
        } else {
            sentences.push(format!("The reaction mixture was stirred{tp} for {d}."));
        }
    }
}

fn format_delivery_modifier(seg: &str) -> Option<String> {
    let lower = seg.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("dropwise") {
        if rest.is_empty() {
            return Some("dropwise".to_owned());
        }
        if let Ok(mins) = rest.parse::<u64>() {
            return Some(format!("dropwise over {}", format_minutes(mins)));
        }
    }
    if let Some(rest) = lower.strip_prefix("portions") {
        if rest.is_empty() || rest == "-unspec" {
            return Some("portionwise".to_owned());
        }
        if let Some((n_str, t_str)) = rest.split_once('-') {
            if let (Ok(n), Some(m_str)) = (n_str.parse::<usize>(), t_str.strip_suffix("min")) {
                if let Ok(mins) = m_str.parse::<u64>() {
                    return Some(format!(
                        "in {} portions over {}",
                        number_to_word(n),
                        format_minutes(mins)
                    ));
                }
            }
        }
        if let Ok(n) = rest.parse::<usize>() {
            return Some(format!("in {} portions", number_to_word(n)));
        }
    }
    None
}

fn parse_duration_token(seg: &str) -> Option<String> {
    let lower = seg.to_ascii_lowercase();
    if lower == "overnight" {
        return Some("overnight".to_owned());
    }
    if let Some(rest) = lower.strip_prefix("stir") {
        if let Some(h) = rest.strip_suffix("hr") {
            let v: u64 = h.parse().ok()?;
            return Some(format_minutes(v * 60));
        }
        if let Some(d) = rest.strip_suffix("days") {
            let v: u64 = d.parse().ok()?;
            return Some(if v == 1 {
                "1 day".to_owned()
            } else {
                format!("{v} days")
            });
        }
        let m = rest.strip_suffix("min").unwrap_or(rest);
        let v: u64 = m.parse().ok()?;
        return Some(format_minutes(v));
    }
    None
}

fn split_first_duration(s: &str) -> (&str, Option<String>) {
    if let Some(idx) = s.find("_stir").or_else(|| s.find("_overnight")) {
        let dur = parse_duration_token(&s[idx + 1..]);
        return (&s[..idx], dur);
    }
    (s, None)
}

fn extract_temp_from_part(part: &str) -> Option<String> {
    for seg in part.split('_').skip(1) {
        if let Some(t) = extract_temp_from_segment(seg) {
            return Some(t);
        }
    }
    None
}

fn extract_temp_from_segment(seg: &str) -> Option<String> {
    let lower = seg.to_ascii_lowercase();
    if matches!(lower.as_str(), "roomtemp" | "rt" | "reflux") {
        return Some(format_temperature(&lower));
    }
    if let Some(rest) = lower.strip_prefix("temp") {
        return Some(format_temperature(rest));
    }
    None
}

fn strip_sonicate_modifier(s: &str) -> (bool, Option<u64>, String) {
    let mut seen = false;
    let mut mins = None;
    let mut kept = Vec::new();
    for part in s.split('+') {
        let mut segs = Vec::new();
        for seg in part.split('_') {
            let lower = seg.to_ascii_lowercase();
            if let Some(rest) = lower.strip_prefix("sonicate") {
                seen = true;
                let digits = rest.trim_end_matches("-homog");
                if let Ok(m) = digits.parse::<u64>() {
                    mins = Some(m);
                }
            } else {
                segs.push(seg);
            }
        }
        kept.push(segs.join("_"));
    }
    (seen, mins, kept.join("+"))
}

fn strip_microwave_modifier(s: &str) -> (Option<String>, String) {
    let mut mw = None;
    let mut kept = Vec::new();
    for part in s.split('+') {
        let mut segs = Vec::new();
        for seg in part.split('_') {
            if let Some(t) = seg.to_ascii_lowercase().strip_prefix("microwave") {
                mw = Some(t.to_owned());
            } else {
                segs.push(seg);
            }
        }
        kept.push(segs.join("_"));
    }
    (mw, kept.join("+"))
}

fn strip_stir_modifier(s: &str) -> (Option<u64>, String) {
    let mut mins = None;
    let mut kept = Vec::new();
    for part in s.split('+') {
        let mut segs = Vec::new();
        for seg in part.split('_') {
            let lower = seg.to_ascii_lowercase();
            if let Some(rest) = lower.strip_prefix("stir") {
                if let Some(h) = rest.strip_suffix("hr") {
                    if let Ok(v) = h.parse::<u64>() {
                        mins = Some(v * 60);
                        continue;
                    }
                } else if let Some(d) = rest.strip_suffix("days") {
                    if let Ok(v) = d.parse::<u64>() {
                        mins = Some(v * 1440);
                        continue;
                    }
                } else {
                    let m = rest.strip_suffix("min").unwrap_or(rest);
                    if let Ok(v) = m.parse::<u64>() {
                        mins = Some(v);
                        continue;
                    }
                }
            }
            segs.push(seg);
        }
        kept.push(segs.join("_"));
    }
    (mins, kept.join("+"))
}

fn expand_solvent(
    name: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: Option<&BTreeMap<String, ReagentTableEntry>>,
) -> String {
    let mut resolved = if name == "solv"
        || name.strip_prefix("solv").is_some_and(is_digits)
        || name.strip_prefix('R').is_some_and(is_digits)
    {
        reagents
            .get(name)
            .map(|e| e.name.clone())
            .unwrap_or_else(|| name.to_owned())
    } else {
        name.to_owned()
    };

    if let Some(table) = reagent_table {
        if let Some(expanded) = resolve_marker(&resolved, table) {
            resolved = expanded;
        }
    }
    format_solvent_name(&resolved)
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
            parts.push(v.clone());
        } else if let Some(a) = &entry.amount {
            parts.push(a.clone());
        }
        if let Some(c) = &entry.concentration {
            parts.push(c.clone());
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
        let has_unit = ["mg", "g", "kg", "\u{00B5}g", "ml", "l", "\u{00B5}l"]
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
    parts.join(", ")
}

fn expand_aqueous_token(tok: &str, reagents: &BTreeMap<String, ParsedReagentEntry>) -> String {
    let unquoted = tok.trim().trim_matches('"');
    if let Some(q) = lookup_quench_reagent(unquoted) {
        return q.to_owned();
    }
    if unquoted.contains('+') {
        let parts: Vec<String> = unquoted
            .split('+')
            .map(|p| expand_aqueous_token(p, reagents))
            .collect();
        return serialize_list(&parts);
    }
    if let Some(pct_idx) = unquoted.find('%') {
        let pct = &unquoted[..=pct_idx];
        let rest = &unquoted[pct_idx + 1..];
        if !rest.is_empty() {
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

fn split_trailing_repeat(s: &str) -> (&str, u64) {
    if let Some((head, tail)) = s.rsplit_once("-x") {
        if let Ok(n) = tail.parse::<u64>() {
            return (head, n);
        }
    }
    (s, 1)
}

fn split_trailing_volume(s: &str) -> (&str, Option<String>) {
    if let Some((head, tail)) = s.rsplit_once('-') {
        let lower = tail.to_ascii_lowercase();
        let is_vol = ["ml", "\u{00B5}l", "ul", "l"].iter().any(|u| {
            lower
                .strip_suffix(u)
                .is_some_and(|n| !n.is_empty() && n.parse::<f64>().is_ok())
        });
        if is_vol {
            return (head, Some(format_volume_token(tail)));
        }
    }
    (s, None)
}

fn format_vol_and_repeat(volume: Option<&str>, times: u64) -> String {
    match (volume, times > 1) {
        (Some(v), true) => format!(" ({times} \u{00D7} {v})"),
        (Some(v), false) => format!(" ({v})"),
        (None, true) => format!(" ({times}\u{00D7})"),
        (None, false) => String::new(),
    }
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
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
