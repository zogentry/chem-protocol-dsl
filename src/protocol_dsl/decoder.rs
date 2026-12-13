//! Thesis/SI-quality Protocol DSL v5.5 -> prose compiler.

use super::parser::{
    classify_purification_loading, classify_purification_method, parse_dsl, parse_duration_spec,
    parse_purification, parse_reaction_steps, parse_setup, parse_stock_bracket, parse_workup_op,
    parse_workup_steps, DslStepKind, DurationSpec, ParsedReagentEntry, PurificationInfo,
    PurificationLoading, PurificationMethod, SetupInfo, WorkupOp,
};
use super::phrases::{
    apply_subscripts, capitalize, format_minutes, format_solvent_name, format_temperature,
    format_vessel_size, format_volume_token, indefinite_article, is_known_insoluble,
    lookup_atmosphere, lookup_drying_agent, lookup_product_form, lookup_quench_reagent,
    lookup_vessel_phrase, number_to_word, serialize_list,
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
                    let setup = current_setup.take().unwrap_or_else(|| SetupInfo {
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
                    if let Some(setup) = current_setup.take() {
                        if has_vessel_context(&setup) || setup.atmosphere.is_some() {
                            emit_first_reaction(
                                &setup,
                                &reaction_steps,
                                &parsed.reagents,
                                &effective_table,
                                include_amounts,
                                &mut paragraphs,
                            );
                            continue;
                        }
                    }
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
                let sents = generate_workup_prose(
                    &workup_steps,
                    &parsed.reagents,
                    &effective_table,
                    include_amounts,
                );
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

#[derive(Debug, Clone)]
enum SonicateSpec {
    Generic,
    Minutes(u64),
    DecimalMinutes(f64),
    Until(String),
}

impl SonicateSpec {
    fn format_clause(&self) -> String {
        match self {
            Self::Generic => "sonicated until homogeneous".to_owned(),
            Self::Minutes(m) => format!("sonicated for {}", format_minutes(*m)),
            Self::DecimalMinutes(m) => format!("sonicated for {m} min"),
            Self::Until(ep) => format!("sonicated until {ep}"),
        }
    }
}

fn parse_sonicate_segment(seg: &str) -> Option<SonicateSpec> {
    let lower = seg.to_ascii_lowercase();
    let rest = lower.strip_prefix("sonicate")?;
    if rest.is_empty() || rest == "-homog" {
        return Some(SonicateSpec::Generic);
    }
    if rest.starts_with("-until-") {
        let raw_rest = &seg["sonicate-until-".len()..];
        let ep = raw_rest
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .map_or_else(|| raw_rest.replace('-', " "), str::to_owned);
        return Some(SonicateSpec::Until(ep));
    }
    let num_part = rest.strip_suffix("min").unwrap_or(rest);
    if let Ok(m) = num_part.parse::<u64>() {
        return Some(SonicateSpec::Minutes(m));
    }
    if let Ok(m) = num_part.parse::<f64>() {
        if m.is_finite() {
            return Some(SonicateSpec::DecimalMinutes(m));
        }
    }
    Some(SonicateSpec::Generic)
}

#[derive(Debug, Default)]
struct ReactionModifiers {
    phase: Option<&'static str>,
    temp: Option<String>,
    temp_change: Option<String>,
    delivery: Option<String>,
    microwave_temp: Option<String>,
    sonicate: Option<SonicateSpec>,
    duration: Option<DurationSpec>,
    until_endpoint: Option<String>,
}

impl ReactionModifiers {
    fn feed(&mut self, seg: &str) -> bool {
        let lower = seg.to_ascii_lowercase();
        if lower == "soln" {
            self.phase = Some("soln");
            return true;
        }
        if lower == "susp" {
            self.phase = Some("susp");
            return true;
        }
        if seg.starts_with("cool-to-") || seg.starts_with("warm-to-") {
            self.temp_change = Some(seg.to_owned());
            return true;
        }
        if let Some(mw) = lower.strip_prefix("microwave") {
            self.microwave_temp = Some(mw.to_owned());
            return true;
        }
        if let Some(son) = parse_sonicate_segment(seg) {
            self.sonicate = Some(son);
            return true;
        }
        if let Some(ep) = parse_until_endpoint(seg) {
            self.until_endpoint = Some(ep);
            return true;
        }
        if let Some(deliv) = format_delivery_modifier(seg) {
            self.delivery = Some(deliv);
            return true;
        }
        if let Some(dur) = parse_duration_spec(seg) {
            self.duration = Some(dur);
            return true;
        }
        if let Some(t) = extract_temp_from_segment(seg) {
            self.temp = Some(t);
            return true;
        }
        false
    }
}

fn has_vessel_context(setup: &SetupInfo) -> bool {
    setup.dried
        || setup.sealed
        || setup.vessel_size.is_some()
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
        )
}

fn has_unmergeable_modifier(step: &str) -> bool {
    let tail = if step.starts_with('[') {
        match step.find(']') {
            Some(close) => step[close + 1..].trim_start_matches('_'),
            None => "",
        }
    } else {
        match step.find('_') {
            Some(idx) => &step[idx + 1..],
            None => "",
        }
    };
    tail.split('_').filter(|s| !s.is_empty()).any(|seg| {
        let lower = seg.to_ascii_lowercase();
        lower.starts_with("temp")
            || matches!(lower.as_str(), "roomtemp" | "rt" | "reflux")
            || lower.starts_with("microwave")
            || lower.starts_with("sonicate")
            || lower.starts_with("until-")
            || lower.starts_with("cool-to-")
            || lower.starts_with("warm-to-")
    })
}

fn expand_stock_bracket_item(
    bare: &str,
    dry: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
    mods: &mut ReactionModifiers,
) -> Option<String> {
    let close = bare.find(']')?;
    let inside = &bare[1..close];
    let tail = bare[close + 1..].trim_start_matches('_');
    for seg in tail.split('_').filter(|s| !s.is_empty()) {
        mods.feed(seg);
    }
    let spec = parse_stock_bracket(inside)?;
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
    Some(format!("{dry}{label}"))
}

fn emit_first_reaction(
    setup: &SetupInfo,
    reaction_steps: &[String],
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
    paragraphs: &mut Vec<String>,
) {
    let first_step = reaction_steps.first().map(String::as_str).unwrap_or("");
    let mut mods = ReactionModifiers::default();
    let mut solvent: Option<String> = None;
    let mut reagent_names: Vec<String> = Vec::new();

    for part in first_step
        .split('+')
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let is_dry = part.starts_with('~');
        let bare = part.trim_start_matches('~');
        let dry = if is_dry { "anhydrous " } else { "" };

        if bare.starts_with('[') {
            if let Some(stock_item) = expand_stock_bracket_item(
                bare,
                dry,
                reagents,
                reagent_table,
                include_amounts,
                &mut mods,
            ) {
                reagent_names.push(stock_item);
            }
            continue;
        }

        let mut segs = bare.split('_');
        let base = segs.next().unwrap_or("");
        for seg in segs {
            mods.feed(seg);
        }

        if base == "solv" || base.strip_prefix("solv").is_some_and(is_digits) {
            let solv_name =
                expand_solvent_with_amount(base, reagents, reagent_table, include_amounts);
            solvent = Some(format!("{dry}{solv_name}"));
        } else if base.contains('/')
            && base
                .split('/')
                .all(|s| s == "solv" || s.strip_prefix("solv").is_some_and(is_digits))
        {
            let joined = base
                .split('/')
                .map(|s| expand_solvent(s, reagents, Some(reagent_table)))
                .collect::<Vec<_>>()
                .join("/");
            solvent = Some(format!("{dry}{joined}"));
        } else if base == "crude" {
            reagent_names.push("the crude material".to_owned());
        } else if base.strip_prefix('R').is_some_and(is_digits) {
            let expanded =
                expand_reagent_with_amount(base, reagents, reagent_table, include_amounts);
            reagent_names.push(format!("{dry}{expanded}"));
        }
    }

    let atmos = setup.atmosphere.as_deref();
    let second_step = reaction_steps.get(1).map(String::as_str);
    let vessel_clean = is_clean_vessel(setup);
    let vessel_adds_context = has_vessel_context(setup);
    let compound_focused =
        !reagent_names.is_empty() && solvent.is_some() && !(vessel_clean && vessel_adds_context);
    let first_has_action = mods.duration.is_some()
        || mods.microwave_temp.is_some()
        || mods.sonicate.is_some()
        || mods.temp_change.is_some()
        || mods.until_endpoint.is_some();

    let should_merge_stock = second_step
        .is_some_and(|s| is_stock_solution_addition(s) && !has_unmergeable_modifier(s))
        && compound_focused
        && !first_has_action;
    let should_merge_simple = !should_merge_stock
        && second_step
            .is_some_and(|s| is_simple_reagent_addition(s) && !has_unmergeable_modifier(s))
        && compound_focused
        && !first_has_action;

    let mut skip_second = false;

    if should_merge_stock {
        let first_part = generate_first_sentence(
            setup,
            &reagent_names,
            solvent.as_deref(),
            mods.temp.as_deref(),
            atmos,
            mods.phase,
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
            mods.temp.as_deref(),
            atmos,
            mods.phase,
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
        let mut first = generate_first_sentence(
            setup,
            &reagent_names,
            solvent.as_deref(),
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

    if let Some(tc) = &mods.temp_change {
        paragraphs.push(format_temp_change_sentence(tc, "The solution"));
    }

    // Emit pressure / sparge / freeze-pump-thaw / evacuation / azeotrope setup sentences
    if let Some(press) = &setup.pressure {
        paragraphs.push(format_pressure_sentence(press));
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
        if matches!(s, "O2" | "H2" | "N2" | "Ar") {
            let gas = lookup_atmosphere(s).unwrap_or(s);
            sentences.push(format!("The reaction vessel was purged with {gas}."));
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
        if matches!(s, "conc" | "con" | "concentrate" | "concentrated") {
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
                if d == "overnight" {
                    sent.push_str(" and stirred overnight");
                } else {
                    sent.push_str(&format!(" and stirred for {d}"));
                }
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
            let mut dur: Option<String> = None;
            let mut until_ep: Option<String> = None;
            for p in parts {
                if let Some(ep) = parse_until_endpoint(p) {
                    until_ep = Some(ep);
                } else if dur.is_none() {
                    dur = parse_duration_token(p);
                }
            }
            let mut sent = format!(
                "The reaction mixture was heated under microwave irradiation at {}",
                format_temperature(temp_raw)
            );
            if let Some(d) = dur {
                if d == "overnight" {
                    sent.push_str(" overnight");
                } else {
                    sent.push_str(&format!(" for {d}"));
                }
            }
            if let Some(ep) = until_ep {
                sent.push_str(&format!(" until {ep}"));
            }
            sent.push('.');
            sentences.push(sent);
            continue;
        }

        // Sonication standalone: _sonicate15 / sonicate30 / sonicate-until-dissolved
        if mw_trimmed.starts_with("sonicate") {
            if let Some(spec) = parse_sonicate_segment(mw_trimmed) {
                sentences.push(format!("The mixture was {}.", spec.format_clause()));
                continue;
            }
        }

        // Treatment / load / store / dilute / conc-##C in reaction
        if let Some(rest) = s.strip_prefix("treat-") {
            sentences.push(format_treat_sentence(
                rest,
                reagents,
                reagent_table,
                include_amounts,
            ));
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
            let temp = format_temperature(rest);
            sentences.push(format!("The mixture was stored at {temp}."));
            continue;
        }
        if let Some(rest) = s.strip_prefix("dilute-") {
            let diluent = expand_solvent(rest, reagents, Some(reagent_table));
            sentences.push(format!("The mixture was diluted with {diluent}."));
            continue;
        }
        if let Some(rest) = s.strip_prefix("conc-") {
            let temp = format_temperature(rest);
            sentences.push(format!("The mixture was concentrated at {temp}."));
            continue;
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

        // Leading-underscore compound modifiers: `_temp0_stir30`, `_stir60`, `_overnight`, etc.
        if let Some(mod_body) = s.strip_prefix('_') {
            let mut mods = ReactionModifiers::default();
            for seg in mod_body.split('_').filter(|seg| !seg.is_empty()) {
                mods.feed(seg);
            }
            if let Some(son) = mods.sonicate {
                sentences.push(format!("The mixture was {}.", son.format_clause()));
            } else if let Some(dur) = mods.duration {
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
            continue;
        }

        // Duration only without leading underscore: stir60 / overnight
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
            if let Some(stock_sents) =
                format_stock_solution_standalone(s, reagents, reagent_table, include_amounts)
            {
                sentences.extend(stock_sents);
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

fn split_partition_phases(rest: &str) -> Option<(&str, &str)> {
    const HYPHENATED_SOLVENTS: &[&str] = &[
        "t-buoh",
        "1,4-dioxane",
        "2-methf",
        "n-hexanes",
        "n-hexane",
        "n-pentane",
        "i-proh",
        "s-buoh",
        "n-buoh",
    ];
    let lower = rest.to_ascii_lowercase();
    for solv in HYPHENATED_SOLVENTS {
        if lower.ends_with(solv) {
            let cut = rest.len() - solv.len();
            if cut > 1 && rest.as_bytes()[cut - 1] == b'-' {
                return Some((&rest[..cut - 1], &rest[cut..]));
            }
        }
    }
    rest.rsplit_once('-')
}

fn format_azeotrope_op(rest: &str, reagents: &BTreeMap<String, ParsedReagentEntry>) -> String {
    let (before_x, times) = split_trailing_repeat(rest);
    let (solv_raw, temp_str) = match before_x.rsplit_once('-') {
        Some((s, t))
            if t.ends_with(['C', 'c'])
                && t[..t.len() - 1]
                    .trim_start_matches('-')
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '.') =>
        {
            (s, format!(" at {}", format_temperature(t)))
        }
        _ => (before_x, String::new()),
    };
    let solv = expand_solvent(solv_raw, reagents, None);
    let rep = if times > 1 {
        format!(" ({times}\u{00D7})")
    } else {
        String::new()
    };
    format!("concentrated and azeotroped with {solv}{temp_str}{rep}")
}

fn generate_workup_prose(
    steps: &[String],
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

    for raw_step in steps {
        let step = raw_step.trim();
        if step.is_empty() {
            continue;
        }
        match parse_workup_op(step) {
            WorkupOp::None => continue,
            WorkupOp::TempChange { .. } => {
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
                sentences.push(format_temp_change_sentence(step, "The mixture"));
            }
            WorkupOp::Quench(rest) => {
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
                    if d == "overnight" {
                        sent.push_str(" and stirred overnight");
                    } else {
                        sent.push_str(&format!(" and stirred for {d}"));
                    }
                }
                sent.push('.');
                sentences.push(sent);
            }
            WorkupOp::Dilute(rest) => {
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
                let (solv_tok, vol_opt) = split_trailing_volume(&rest);
                let solv = expand_solvent(solv_tok, reagents, None);
                let vol = vol_opt.map(|v| format!(" ({v})")).unwrap_or_default();
                sentences.push(format!("The mixture was diluted with {solv}{vol}."));
            }
            WorkupOp::Treat(rest) => {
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
                if rest == "charcoal" {
                    sentences.push("The mixture was treated with activated charcoal.".to_owned());
                } else {
                    sentences.push(format_treat_sentence(
                        &rest,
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
            WorkupOp::Transfer(rest) => {
                flush_final_ops(
                    &mut final_ops,
                    extract_count,
                    had_transfer_or_wash,
                    &mut sentences,
                );
                let (dest, vol_opt) = split_trailing_volume(&rest);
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
            }
            WorkupOp::Store(rest) => {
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
                let (place_raw, dur) = split_first_duration(&rest);
                let place = if place_raw.ends_with(['C', 'c'])
                    || matches!(place_raw.to_ascii_lowercase().as_str(), "rt" | "roomtemp")
                {
                    format_temperature(place_raw)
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
            }
            WorkupOp::Extract(opt_rest) => {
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
                match opt_rest {
                    None => {
                        extract_count = extract_count.max(1);
                        in_sep_funnel = true;
                        sentences.push("The reaction mixture was extracted.".to_owned());
                    }
                    Some(rest) => {
                        let (before_x, times) = split_trailing_repeat(&rest);
                        let (solv_tok, vol_opt) = split_trailing_volume(before_x);
                        let solv = expand_solvent(solv_tok, reagents, None);
                        extract_count = times;
                        in_sep_funnel = true;
                        let vol_phrase = format_vol_and_repeat(vol_opt.as_deref(), times);
                        sentences.push(format!(
                            "The reaction mixture was extracted with {solv}{vol_phrase}."
                        ));
                    }
                }
            }
            WorkupOp::Partition(rest) => {
                if let Some((aq_raw, org_raw)) = split_partition_phases(&rest) {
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
                    let org = expand_solvent(org_raw, reagents, None);
                    sentences.push(format!(
                        "The reaction mixture was partitioned between {aq} and {org}."
                    ));
                    extract_count = 1;
                    in_sep_funnel = true;
                }
            }
            WorkupOp::Wash(rest) => {
                flush_final_ops(
                    &mut final_ops,
                    extract_count,
                    had_transfer_or_wash,
                    &mut sentences,
                );
                let (before_x, times) = split_trailing_repeat(&rest);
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
            }
            WorkupOp::Dry(opt_agent) => {
                flush_transfer_and_washes(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut sentences,
                );
                let agent_raw = opt_agent.as_deref().unwrap_or("");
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
            WorkupOp::Concentrate(opt_rest) => {
                flush_transfer_and_washes(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut sentences,
                );
                match opt_rest {
                    None => final_ops.push("concentrated".to_owned()),
                    Some(rest) => {
                        if let Some(az) = rest.strip_prefix("azeotrope-") {
                            final_ops.push(format_azeotrope_op(az, reagents));
                        } else {
                            final_ops
                                .push(format!("concentrated at {}", format_temperature(&rest)));
                        }
                    }
                }
            }
            WorkupOp::Azeotrope(rest) => {
                flush_transfer_and_washes(
                    &mut has_transfer,
                    &mut transfer_solvent,
                    &mut transfer_volume,
                    &mut wash_ops,
                    &mut sentences,
                );
                final_ops.push(format_azeotrope_op(&rest, reagents));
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
                let solv = expand_solvent(&solv_raw, reagents, None);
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
                let solv = expand_solvent(&solv_raw, reagents, None);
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

fn format_distillation_spec(method: &str) -> String {
    let lower = method.to_ascii_lowercase();
    let is_vac = lower.contains("vacuum")
        || lower.contains("vac")
        || lower.contains("mmhg")
        || lower.contains("torr")
        || lower.contains("mbar");
    let mut base = if is_vac {
        "Purification was accomplished by vacuum distillation".to_owned()
    } else {
        "Purification was accomplished by distillation".to_owned()
    };

    if let Some(bp_pos) = method.find("-bp") {
        let bp = format_bp_range(&method[bp_pos + 3..]);
        base.push_str(&format!(" (bp {bp} \u{00B0}C)"));
        return base;
    }

    let mut temp_opt: Option<String> = None;
    let mut press_opt: Option<String> = None;
    for seg in method.split('-').skip(1) {
        let seg_l = seg.to_ascii_lowercase();
        if matches!(
            seg_l.as_str(),
            "vacuum" | "vac" | "simple" | "fractional" | "shortpath" | "kugelrohr"
        ) {
            continue;
        }
        if let Some(unit) = ["mmhg", "torr", "mbar", "pa"]
            .iter()
            .find(|&&u| seg_l.ends_with(u) && seg_l.len() > u.len())
        {
            let num = &seg[..seg.len() - unit.len()];
            let unit_disp = match *unit {
                "mmhg" => "mmHg",
                "pa" => "Pa",
                other => other,
            };
            press_opt = Some(format!("{num} {unit_disp}"));
            continue;
        }
        if seg.ends_with(['C', 'c'])
            && seg.len() >= 2
            && seg[..seg.len() - 1].chars().any(|c| c.is_ascii_digit())
        {
            temp_opt = Some(format_temperature(seg));
        }
    }

    match (temp_opt, press_opt) {
        (Some(t), Some(p)) => base.push_str(&format!(" (bp {t}, {p})")),
        (Some(t), None) => base.push_str(&format!(" (bp {t})")),
        (None, Some(p)) => base.push_str(&format!(" ({p})")),
        (None, None) => {}
    }
    base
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
    {
        return Vec::new();
    }

    let mut phrase = String::new();
    if let Some(method) = &purif.method {
        phrase = match classify_purification_method(method) {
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
                let expanded = expand_solvent(&solv, reagents, None);
                format!("Trituration with {expanded}")
            }
            PurificationMethod::Distill(m) => format_distillation_spec(&m),
            PurificationMethod::Telescope(_) => {
                return vec![
                    "The crude product was carried forward directly to the next step without further purification.".to_owned(),
                ];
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
    let loading = purif.loading.as_deref().map(classify_purification_loading);

    if let Some(formatted) = formatted_eluent {
        if phrase.is_empty() {
            phrase = match &loading {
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

    if let Some(load) = loading {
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
                    let solv_fmt = expand_solvent(&solv, reagents, None);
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

    if let Some(yld) = &options.product_yield {
        product_parts.push(format!("({yld})"));
    }

    if let Some(app) = &purif.appearance {
        if app != "unknown" {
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

    let vessel_desc = parts.join(" ");
    let mut phrase = format!("{} {vessel_desc}", indefinite_article(&vessel_desc));
    let mut equip = vec!["a stir bar".to_owned()];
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

fn format_treat_sentence(
    rest: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> String {
    let mut sonicate: Option<SonicateSpec> = None;
    let mut until_endpoint: Option<String> = None;
    let mut duration: Option<DurationSpec> = None;
    let mut base_parts = Vec::new();

    for seg in rest.split('_') {
        if let Some(s) = parse_sonicate_segment(seg) {
            sonicate = Some(s);
            continue;
        }
        if let Some(clean) = parse_until_endpoint(seg) {
            until_endpoint = Some(clean);
            continue;
        }
        if let Some(dur) = parse_duration_spec(seg) {
            duration = Some(dur);
            continue;
        }
        base_parts.push(seg);
    }

    let base = base_parts.join("_");
    let reagent = if base == "charcoal" {
        "activated charcoal".to_owned()
    } else if base.strip_prefix('R').is_some_and(is_digits) {
        expand_reagent_with_amount(&base, reagents, reagent_table, include_amounts)
    } else if let Some(known) = lookup_quench_reagent(&base) {
        known.to_owned()
    } else {
        let aq = expand_aqueous_token(&base, reagents);
        if aq != base && aq != apply_subscripts(&base) {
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

    if let Some(tc) = &mods.temp_change {
        sentences.push(format_temp_change_sentence(tc, "The reaction mixture"));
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
    step: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> (String, Option<String>) {
    let Some((label, mods)) =
        parse_stock_solution_step(step, reagents, reagent_table, include_amounts)
    else {
        return (String::new(), None);
    };
    let mut text = format!("was added {label}");
    if let Some(m) = mods.delivery {
        text.push_str(&format!(" {m}"));
    }
    text.push('.');
    (text, mods.duration.map(|d| d.format_prose()))
}

fn format_stock_solution_standalone(
    step: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> Option<Vec<String>> {
    let (label, mods) = parse_stock_solution_step(step, reagents, reagent_table, include_amounts)?;
    let base = format!("{} was added", capitalize(&label));
    let mut out = Vec::new();
    emit_reaction_addition_tail(base, &mods, &mut out);
    Some(out)
}

fn parse_stock_solution_step(
    step: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
    reagent_table: &BTreeMap<String, ReagentTableEntry>,
    include_amounts: bool,
) -> Option<(String, ReactionModifiers)> {
    let close = step.find(']')?;
    let inside = &step[1..close];
    let tail = step[close + 1..].trim_start_matches('_');
    let spec = parse_stock_bracket(inside)?;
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

    let mut mods = ReactionModifiers::default();
    for seg in tail.split('_').filter(|s| !s.is_empty()) {
        mods.feed(seg);
    }
    Some((label, mods))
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

    let mut mods = ReactionModifiers::default();
    for seg in parts {
        mods.feed(seg);
    }

    let mut text = format!("was added {name}");
    if let Some(m) = mods.delivery {
        text.push_str(&format!(" {m}"));
    }
    text.push('.');
    (text, mods.duration.map(|d| d.format_prose()))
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
    let mut mods = ReactionModifiers::default();

    for raw_part in step.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        let is_dry = raw_part.starts_with('~');
        let bare = raw_part.trim_start_matches('~');
        let dry = if is_dry { "anhydrous " } else { "" };

        if bare.starts_with('[') {
            if let Some(item) = expand_stock_bracket_item(
                bare,
                dry,
                reagents,
                reagent_table,
                include_amounts,
                &mut mods,
            ) {
                solutes.push(item.clone());
                all_items.push(item);
            }
            continue;
        }

        let mut segs = bare.split('_');
        let base = segs.next().unwrap_or("");
        for seg in segs {
            mods.feed(seg);
        }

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
    }

    let sent = if !solvents.is_empty() && !solutes.is_empty() {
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
    emit_reaction_addition_tail(sent, &mods, sentences);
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
            expand_solvent_with_amount(base, reagents, reagent_table, include_amounts)
        )
    };

    let mut mods = ReactionModifiers::default();
    for seg in segs {
        mods.feed(seg);
    }

    let sent = format!("{} was added", capitalize(&name));
    emit_reaction_addition_tail(sent, &mods, sentences);
}

fn format_delivery_modifier(seg: &str) -> Option<String> {
    let lower_owned = seg.to_ascii_lowercase();
    let lower = lower_owned.strip_prefix("add-").unwrap_or(&lower_owned);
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
    parse_duration_spec(seg).map(|d| d.format_prose())
}

fn split_first_duration(s: &str) -> (&str, Option<String>) {
    let mut offset = 0usize;
    for seg in s.split('_') {
        if let Some(spec) = parse_duration_spec(seg) {
            let prefix = if offset > 0 { &s[..offset - 1] } else { "" };
            return (prefix, Some(spec.format_prose()));
        }
        offset += seg.len() + 1;
    }
    (s, None)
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
        let rest = unquoted[pct_idx + 1..].trim_start_matches('-');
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
