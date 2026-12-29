use crate::catalog::{lookup_solvent, parse_formula_mw, SOLVENT_CATALOG};
use crate::ir::{
    Atmosphere, ConditionSpec, ProtocolDocument, ProtocolIr, ProtocolNote, ProtocolSection,
    ReagentSpec, StepOp, StepSpec, YieldSpec, PROTOCOL_SECTION_ORDER, SCHEMA_VERSION,
};
use crate::units::format_compact_f64;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DslParseError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for DslParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for DslParseError {}

/// Encodes a [`ProtocolIr`] into the deterministic, human-readable canonical `.dsl` representation.
pub fn encode_dsl(ir: &ProtocolIr) -> String {
    let mut out = String::new();
    out.push_str(&format!("# {}\n", ir.title.trim()));
    out.push_str(&format!("@version {}\n", ir.schema_version));
    if let Some(vessel) = ir
        .vessel
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        out.push_str(&format!("@vessel \"{}\"\n", escape_quoted(vessel)));
    }
    if has_any_condition(&ir.conditions) {
        out.push_str("@conditions");
        if let Some(t) = ir.conditions.temperature_c {
            out.push_str(&format!(" temp={}C", format_compact_f64(t)));
        }
        if let Some(d) = ir.conditions.duration_min {
            out.push_str(&format!(" duration={}min", format_compact_f64(d)));
        }
        if let Some(atm) = ir.conditions.atmosphere {
            out.push_str(&format!(" atmosphere={}", atm.as_str()));
        }
        if let Some(sol) = ir.conditions.solvent.as_deref().filter(|s| !s.is_empty()) {
            out.push_str(&format!(" solvent={}", format_atom(sol)));
        }
        if ir.conditions.neat {
            out.push_str(" neat=true");
        }
        if ir.conditions.reflux {
            out.push_str(" reflux=true");
        }
        if ir.conditions.sealed {
            out.push_str(" sealed=true");
        }
        out.push('\n');
    }

    if !ir.reagents.is_empty() {
        out.push('\n');
    }
    for r in &ir.reagents {
        out.push_str(&format!(
            "@reagent {} name={} role={}",
            r.id.trim(),
            format_atom(&r.name),
            r.role.as_str()
        ));
        if let Some(f) = r.formula.as_deref().filter(|s| !s.is_empty()) {
            out.push_str(&format!(" formula={}", format_atom(f)));
        }
        if let Some(cas) = r.cas.as_deref().filter(|s| !s.is_empty()) {
            out.push_str(&format!(" cas={}", cas.trim()));
        }
        if let Some(mw) = r.mw_g_mol {
            out.push_str(&format!(" mw={}", format_compact_f64(mw)));
        }
        if let Some(eq) = r.equivalents {
            out.push_str(&format!(" equiv={}", format_compact_f64(eq)));
        }
        if let Some(mp) = r.mol_pct {
            out.push_str(&format!(" mol_pct={}%", format_compact_f64(mp)));
        }
        if let Some(mass) = r.mass_mg {
            out.push_str(&format!(" mass={}mg", format_compact_f64(mass)));
        }
        if let Some(vol) = r.volume_ml {
            out.push_str(&format!(" volume={}mL", format_compact_f64(vol)));
        }
        if let Some(mmol) = r.mmol {
            out.push_str(&format!(" mmol={}", format_compact_f64(mmol)));
        }
        if let Some(m) = r.molarity_m {
            out.push_str(&format!(" molarity={}M", format_compact_f64(m)));
        }
        if let Some(d) = r.density_g_ml {
            out.push_str(&format!(" density={}", format_compact_f64(d)));
        }
        if r.limiting {
            out.push_str(" limiting=true");
        }
        out.push('\n');
    }

    let mut current_section: Option<ProtocolSection> = None;
    for step in &ir.steps {
        if current_section != Some(step.section) {
            out.push_str(&format!("\n[{}]\n", step.section.title()));
            current_section = Some(step.section);
        }
        out.push_str(step.op.as_str());
        for r in &step.refs {
            out.push_str(&format!(" @{}", r.trim()));
        }
        if let Some(sol) = step.solvent.as_deref().filter(|s| !s.is_empty()) {
            out.push_str(&format!(" solvent={}", format_atom(sol)));
        }
        if let Some(t) = step.temperature_c {
            out.push_str(&format!(" temp={}C", format_compact_f64(t)));
        }
        if let Some(d) = step.duration_min {
            out.push_str(&format!(" duration={}min", format_compact_f64(d)));
        }
        if let Some(det) = step
            .details
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            out.push_str(&format!(" :: \"{}\"", escape_quoted(det)));
        }
        out.push('\n');
    }

    if let Some(y) = &ir.isolated_yield {
        out.push_str("\n@yield");
        if let Some(pid) = y.product_id.as_deref().filter(|s| !s.is_empty()) {
            out.push_str(&format!(" product={}", format_atom(pid)));
        }
        if let Some(mg) = y.isolated_mg {
            out.push_str(&format!(" mass={}mg", format_compact_f64(mg)));
        }
        if let Some(pct) = y.isolated_pct {
            out.push_str(&format!(" pct={}", format_compact_f64(pct)));
        }
        if let Some(pur) = y.purity_pct {
            out.push_str(&format!(" purity={}", format_compact_f64(pur)));
        }
        out.push('\n');
    }

    out
}

/// Parses a canonical `.dsl` document into a [`ProtocolIr`].
pub fn parse_dsl(input: &str) -> Result<ProtocolIr, DslParseError> {
    let mut title: Option<String> = None;
    let mut schema_version = SCHEMA_VERSION.to_string();
    let mut vessel: Option<String> = None;
    let mut conditions = ConditionSpec::default();
    let mut reagents = Vec::new();
    let mut steps = Vec::new();
    let mut notes = Vec::new();
    let mut isolated_yield: Option<YieldSpec> = None;
    let mut section = ProtocolSection::Setup;

    for (idx, raw_line) in input.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if let Some(heading) = line.strip_prefix('#') {
            if title.is_none() {
                let t = heading.trim();
                if !t.is_empty() {
                    title = Some(t.to_string());
                }
            }
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let sec_name = &line[1..line.len() - 1];
            section = ProtocolSection::parse(sec_name).ok_or_else(|| DslParseError {
                line: line_no,
                message: format!("unknown section [{sec_name}]"),
            })?;
            continue;
        }
        if let Some(rest) = line.strip_prefix("@version") {
            let v = unquote(rest.trim());
            if v.is_empty() {
                return Err(DslParseError {
                    line: line_no,
                    message: "@version requires value".into(),
                });
            }
            schema_version = v;
            continue;
        }
        if let Some(rest) = line.strip_prefix("@vessel") {
            vessel = Some(unquote(rest.trim()));
            continue;
        }
        if let Some(rest) = line.strip_prefix("@conditions") {
            let tokens = tokenize_kv(rest.trim(), line_no)?;
            for tok in tokens {
                let (k, v) = split_kv(&tok, line_no)?;
                match k {
                    "temp" => conditions.temperature_c = Some(parse_temp_token(&v, line_no)?),
                    "duration" => {
                        conditions.duration_min = Some(parse_duration_token(&v, line_no)?)
                    }
                    "atmosphere" => {
                        conditions.atmosphere =
                            Some(Atmosphere::parse(&v).ok_or_else(|| DslParseError {
                                line: line_no,
                                message: format!("unknown atmosphere '{v}'"),
                            })?);
                    }
                    "solvent" => conditions.solvent = Some(v),
                    "neat" => conditions.neat = parse_bool_token(&v, line_no)?,
                    "reflux" => conditions.reflux = parse_bool_token(&v, line_no)?,
                    "sealed" => conditions.sealed = parse_bool_token(&v, line_no)?,
                    other => {
                        return Err(DslParseError {
                            line: line_no,
                            message: format!("unknown @conditions key '{other}'"),
                        });
                    }
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("@reagent") {
            let tokens = tokenize_kv(rest.trim(), line_no)?;
            if tokens.is_empty() {
                return Err(DslParseError {
                    line: line_no,
                    message: "@reagent requires id".into(),
                });
            }
            let id = tokens[0].clone();
            let mut spec = ReagentSpec {
                id,
                name: String::new(),
                role: crate::ir::ReactionRole::Reagent,
                formula: None,
                cas: None,
                mw_g_mol: None,
                equivalents: None,
                mol_pct: None,
                mass_mg: None,
                volume_ml: None,
                mmol: None,
                molarity_m: None,
                density_g_ml: None,
                limiting: false,
            };
            for tok in &tokens[1..] {
                let (k, v) = split_kv(tok, line_no)?;
                match k {
                    "name" => spec.name = v,
                    "role" => {
                        spec.role =
                            crate::ir::ReactionRole::parse(&v).ok_or_else(|| DslParseError {
                                line: line_no,
                                message: format!("unknown reagent role '{v}'"),
                            })?;
                    }
                    "formula" => spec.formula = Some(v),
                    "cas" => spec.cas = Some(v),
                    "mw" => spec.mw_g_mol = Some(parse_f64_token(&v, "mw", line_no)?),
                    "equiv" => spec.equivalents = Some(parse_f64_token(&v, "equiv", line_no)?),
                    "mol_pct" => spec.mol_pct = Some(parse_pct_token(&v, line_no)?),
                    "mass" => spec.mass_mg = Some(parse_mass_mg_token(&v, line_no)?),
                    "volume" => spec.volume_ml = Some(parse_vol_ml_token(&v, line_no)?),
                    "mmol" => spec.mmol = Some(parse_mmol_token(&v, line_no)?),
                    "molarity" => spec.molarity_m = Some(parse_molarity_token(&v, line_no)?),
                    "density" => spec.density_g_ml = Some(parse_f64_token(&v, "density", line_no)?),
                    "limiting" => spec.limiting = parse_bool_token(&v, line_no)?,
                    other => {
                        return Err(DslParseError {
                            line: line_no,
                            message: format!("unknown @reagent key '{other}'"),
                        });
                    }
                }
            }
            if spec.name.is_empty() {
                spec.name = spec.id.clone();
            }
            reagents.push(spec);
            continue;
        }
        if let Some(rest) = line.strip_prefix("@yield") {
            let tokens = tokenize_kv(rest.trim(), line_no)?;
            let mut y = YieldSpec {
                product_id: None,
                isolated_mg: None,
                isolated_pct: None,
                purity_pct: None,
            };
            for tok in tokens {
                let (k, v) = split_kv(&tok, line_no)?;
                match k {
                    "product" => y.product_id = Some(v),
                    "mass" => y.isolated_mg = Some(parse_mass_mg_token(&v, line_no)?),
                    "pct" => y.isolated_pct = Some(parse_pct_token(&v, line_no)?),
                    "purity" => y.purity_pct = Some(parse_pct_token(&v, line_no)?),
                    other => {
                        return Err(DslParseError {
                            line: line_no,
                            message: format!("unknown @yield key '{other}'"),
                        });
                    }
                }
            }
            isolated_yield = Some(y);
            continue;
        }

        // Otherwise parse a step statement: `op [@R1 ...] [key=val ...] [:: "details"]`
        let (head, details) = match line.split_once("::") {
            Some((h, d)) => (h.trim(), Some(unquote(d.trim()))),
            None => (line, None),
        };
        let tokens = tokenize_kv(head, line_no)?;
        if tokens.is_empty() {
            return Err(DslParseError {
                line: line_no,
                message: "empty step".into(),
            });
        }
        let op = StepOp::parse(&tokens[0]).ok_or_else(|| DslParseError {
            line: line_no,
            message: format!("unknown step op '{}'", tokens[0]),
        })?;
        let mut step = StepSpec {
            section,
            op,
            refs: Vec::new(),
            solvent: None,
            temperature_c: None,
            duration_min: None,
            details,
        };
        for tok in &tokens[1..] {
            if let Some(r) = tok.strip_prefix('@') {
                if r.is_empty() {
                    return Err(DslParseError {
                        line: line_no,
                        message: "empty reagent reference '@'".into(),
                    });
                }
                step.refs.push(r.to_string());
            } else {
                let (k, v) = split_kv(tok, line_no)?;
                match k {
                    "solvent" => step.solvent = Some(v),
                    "temp" => step.temperature_c = Some(parse_temp_token(&v, line_no)?),
                    "duration" => step.duration_min = Some(parse_duration_token(&v, line_no)?),
                    other => {
                        return Err(DslParseError {
                            line: line_no,
                            message: format!("unknown step key '{other}'"),
                        });
                    }
                }
            }
        }
        if step.op == StepOp::Note {
            if let Some(text) = step
                .details
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                notes.push(ProtocolNote {
                    index: notes.len(),
                    step_index: steps.len(),
                    section,
                    text: text.to_string(),
                });
            }
        }
        steps.push(step);
    }

    Ok(ProtocolIr {
        schema_version,
        title: title.unwrap_or_else(|| "Untitled Procedure".to_string()),
        vessel,
        conditions,
        reagents,
        steps,
        notes,
        isolated_yield,
    })
}

/// Checks whether encoding and re-parsing preserves the IR structurally.
pub fn validate_canonical_roundtrip(ir: &ProtocolIr) -> Result<bool, DslParseError> {
    let encoded_once = encode_dsl(ir);
    let reparsed = parse_dsl(&encoded_once)?;
    let encoded_twice = encode_dsl(&reparsed);
    Ok(encoded_once == encoded_twice && reparsed == *ir)
}

/// Renders a notebook-ready Markdown view of the compiled protocol.
pub fn render_markdown(ir: &ProtocolIr) -> ProtocolDocument {
    let mut md = String::new();
    let indexed_note_steps: std::collections::HashSet<usize> =
        ir.notes.iter().map(|n| n.step_index).collect();
    md.push_str(&format!("# {}\n\n", ir.title.trim()));
    if let Some(v) = ir.vessel.as_deref().filter(|s| !s.is_empty()) {
        md.push_str(&format!("- **Vessel:** {v}\n"));
    }
    if has_any_condition(&ir.conditions) {
        let mut conds = Vec::new();
        if let Some(t) = ir.conditions.temperature_c {
            conds.push(format!("{} °C", format_compact_f64(t)));
        }
        if let Some(d) = ir.conditions.duration_min {
            conds.push(format!("{} min", format_compact_f64(d)));
        }
        if let Some(atm) = ir.conditions.atmosphere {
            conds.push(atm.as_str().to_string());
        }
        if ir.conditions.neat {
            conds.push("neat".to_string());
        } else if let Some(sol) = &ir.conditions.solvent {
            conds.push(format!("in {sol}"));
        }
        if ir.conditions.reflux {
            conds.push("reflux".to_string());
        }
        if ir.conditions.sealed {
            conds.push("sealed".to_string());
        }
        md.push_str(&format!("- **Conditions:** {}\n", conds.join(", ")));
    }
    if !ir.reagents.is_empty() {
        md.push_str("\n## Stoichiometry\n\n");
        md.push_str("| ID | Reagent | Role | Equiv | Amount | mmol |\n");
        md.push_str("| --- | --- | --- | ---: | ---: | ---: |\n");
        for r in &ir.reagents {
            let eq = r
                .equivalents
                .map(format_compact_f64)
                .unwrap_or_else(|| "-".into());
            let amt = match (r.mass_mg, r.volume_ml) {
                (Some(mg), _) => format!("{} mg", format_compact_f64(mg)),
                (None, Some(ml)) => format!("{} mL", format_compact_f64(ml)),
                (None, None) => "-".into(),
            };
            let mm = r.mmol.map(format_compact_f64).unwrap_or_else(|| "-".into());
            md.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} |\n",
                r.id,
                r.name,
                r.role.as_str(),
                eq,
                amt,
                mm
            ));
        }
    }

    for section_title in PROTOCOL_SECTION_ORDER {
        let sec = ProtocolSection::parse(section_title).unwrap();
        let matching: Vec<(usize, &StepSpec)> = ir
            .steps
            .iter()
            .enumerate()
            .filter(|(_, s)| s.section == sec)
            .collect();
        if matching.is_empty() {
            continue;
        }
        md.push_str(&format!("\n### {section_title}\n\n"));
        for (i, (step_idx, step)) in matching.iter().enumerate() {
            if step.op == StepOp::Note && indexed_note_steps.contains(step_idx) {
                let raw_note = step.details.as_deref().map(str::trim).unwrap_or("");
                let clean = clean_raw_note_text(raw_note);
                md.push_str(&format!("{}. **Note:** {clean}\n", i + 1));
                continue;
            }
            let text = step
                .details
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| {
                    let mut meta = Vec::new();
                    if !step.refs.is_empty() {
                        meta.push(step.refs.join(", "));
                    }
                    if let Some(t) = step.temperature_c {
                        meta.push(format!("{} °C", format_compact_f64(t)));
                    }
                    if let Some(d) = step.duration_min {
                        meta.push(format!("{} min", format_compact_f64(d)));
                    }
                    if let Some(sol) = step.solvent.as_deref().filter(|s| !s.is_empty()) {
                        meta.push(format!("in {sol}"));
                    }
                    let op = step.op.as_str();
                    let mut chars = op.chars();
                    let verb = match chars.next() {
                        Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                        None => op.to_string(),
                    };
                    if meta.is_empty() {
                        verb
                    } else {
                        format!("{verb} ({})", meta.join(", "))
                    }
                });
            md.push_str(&format!("{}. {}\n", i + 1, text));
        }
    }

    if !ir.notes.is_empty() {
        md.push_str("\n## Notes\n\n");
        for note in &ir.notes {
            let clean = clean_raw_note_text(&note.text);
            md.push_str(&format!(
                "{}. **{}** (step {}): {clean}\n",
                note.index + 1,
                note.section.title(),
                note.step_index + 1
            ));
        }
    }

    if let Some(y) = &ir.isolated_yield {
        md.push_str("\n## Outcome\n\n");
        let mut parts = Vec::new();
        if let Some(mg) = y.isolated_mg {
            parts.push(format!("{} mg", format_compact_f64(mg)));
        }
        if let Some(pct) = y.isolated_pct {
            parts.push(format!("{}% yield", format_compact_f64(pct)));
        }
        if let Some(pur) = y.purity_pct {
            parts.push(format!("{}% purity", format_compact_f64(pur)));
        }
        md.push_str(&format!("- **Isolated:** {}\n", parts.join(", ")));
    }

    ProtocolDocument {
        title: ir.title.clone(),
        markdown: md,
    }
}

fn clean_raw_note_text(raw: &str) -> String {
    let trimmed = raw.trim();
    let stripped = trimmed.strip_prefix("note-").unwrap_or(trimmed).trim();
    if stripped.len() >= 2 && stripped.starts_with('"') && stripped.ends_with('"') {
        stripped[1..stripped.len() - 1]
            .replace("\\\"", "\"")
            .trim()
            .to_string()
    } else {
        stripped.to_string()
    }
}

/// Best-effort deterministic parser turning free-form synthetic procedure prose into [`ProtocolIr`].
/// If input looks like canonical `.dsl` (has `@reagent` or `[Setup]`), delegates to `parse_dsl`.
pub fn decode_freeform(text: &str) -> ProtocolIr {
    let trimmed = text.trim();
    if trimmed.contains("@reagent")
        || trimmed.contains("[Setup]")
        || trimmed.contains("@conditions")
    {
        if let Ok(ir) = parse_dsl(trimmed) {
            return ir;
        }
    }

    let mut lines = trimmed.lines().map(str::trim).filter(|l| !l.is_empty());
    let first_line = lines.next().unwrap_or("Extracted Procedure");
    let title = first_line.trim_start_matches('#').trim().to_string();

    let mut ir = ProtocolIr::new(if title.is_empty() {
        "Extracted Procedure".to_string()
    } else {
        title
    });

    let lower = trimmed.to_ascii_lowercase();
    ir.conditions.atmosphere = if lower.contains("under argon") || lower.contains("ar atmosphere") {
        Some(Atmosphere::Argon)
    } else if lower.contains("under nitrogen") || lower.contains("n2 atmosphere") {
        Some(Atmosphere::Nitrogen)
    } else if lower.contains("hydrogen balloon") || lower.contains("h2 atmosphere") {
        Some(Atmosphere::Hydrogen)
    } else if lower.contains("under oxygen") {
        Some(Atmosphere::Oxygen)
    } else if lower.contains("sealed tube") || lower.contains("sealed vial") {
        ir.conditions.sealed = true;
        Some(Atmosphere::Nitrogen)
    } else {
        None
    };
    if lower.contains("reflux") {
        ir.conditions.reflux = true;
    }

    // Extract earliest-mentioned catalog solvent (reaction solvent precedes workup solvents)
    ir.conditions.solvent = lookup_solvent_in_sentence(&lower);

    ir.conditions.temperature_c = extract_temperature_c(trimmed);
    ir.conditions.duration_min = extract_duration_min(trimmed);

    // Extract parenthesized reagent specs like `4-bromoanisole (187 mg, 1.0 mmol, 1.0 equiv)`
    extract_reagents_from_prose(trimmed, &mut ir.reagents);

    // Split prose sentences into structured steps
    let body = if first_line.starts_with('#') {
        trimmed.lines().skip(1).collect::<Vec<_>>().join(" ")
    } else {
        trimmed.to_string()
    };
    for raw_sent in body.split('.') {
        let sent = raw_sent.trim();
        if sent.is_empty() {
            continue;
        }
        let s_lower = sent.to_ascii_lowercase();
        let op = infer_step_op(&s_lower);
        let section = op.default_section();
        let solvent = lookup_solvent_in_sentence(&s_lower);
        let temp = extract_temperature_c(sent);
        let dur = extract_duration_min(sent);
        let refs = ir
            .reagents
            .iter()
            .filter(|r| s_lower.contains(&r.name.to_ascii_lowercase()))
            .map(|r| r.id.clone())
            .collect();
        ir.steps.push(StepSpec {
            section,
            op,
            refs,
            solvent,
            temperature_c: temp,
            duration_min: dur,
            details: Some(format!("{sent}.")),
        });
    }

    if ir.steps.is_empty() {
        ir.steps.push(StepSpec {
            section: ProtocolSection::Reaction,
            op: StepOp::Stir,
            refs: Vec::new(),
            solvent: ir.conditions.solvent.clone(),
            temperature_c: ir.conditions.temperature_c,
            duration_min: ir.conditions.duration_min,
            details: Some(trimmed.to_string()),
        });
    }

    if let Some((mg, pct)) = extract_yield_from_prose(&lower) {
        let product_id = ir
            .reagents
            .iter()
            .find(|r| r.role == crate::ir::ReactionRole::Product)
            .map(|r| r.id.clone());
        ir.isolated_yield = Some(YieldSpec {
            product_id,
            isolated_mg: mg,
            isolated_pct: pct,
            purity_pct: None,
        });
    }

    ir
}

fn find_word_pos(haystack: &str, needle: &str) -> Option<usize> {
    if needle.len() < 3 {
        return None;
    }
    for (idx, _) in haystack.match_indices(needle) {
        let before_ok = idx == 0 || !haystack.as_bytes()[idx - 1].is_ascii_alphanumeric();
        let after = idx + needle.len();
        let after_ok =
            after >= haystack.len() || !haystack.as_bytes()[after].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return Some(idx);
        }
    }
    None
}

fn contains_word(haystack: &str, needle: &str) -> bool {
    find_word_pos(haystack, needle).is_some()
}

fn lookup_solvent_in_sentence(lower: &str) -> Option<String> {
    let mut best: Option<(usize, &str)> = None;
    for entry in SOLVENT_CATALOG {
        let pos = find_word_pos(lower, entry.name).or_else(|| {
            entry
                .aliases
                .iter()
                .filter_map(|a| find_word_pos(lower, a))
                .min()
        });
        if let Some(p) = pos {
            if best.is_none_or(|(bp, _)| p < bp) {
                best = Some((p, entry.name));
            }
        }
    }
    best.map(|(_, name)| name.to_string())
}

fn infer_step_op(lower: &str) -> StepOp {
    if lower.contains("quench") {
        StepOp::Quench
    } else if lower.contains("extract") {
        StepOp::Extract
    } else if lower.contains("wash") {
        StepOp::Wash
    } else if lower.contains("dried")
        || lower.contains("dry over")
        || lower.contains("na2so4")
        || lower.contains("mgso4")
    {
        StepOp::Dry
    } else if lower.contains("filter") || lower.contains("celite") {
        StepOp::Filter
    } else if lower.contains("concentrat")
        || lower.contains("evaporat")
        || lower.contains("in vacuo")
    {
        StepOp::Concentrate
    } else if lower.contains("purif")
        || lower.contains("chromatography")
        || lower.contains("recrystall")
        || lower.contains("flash column")
    {
        StepOp::Purify
    } else if lower.contains("afford") || lower.contains("isolat") || lower.contains("yield") {
        StepOp::Isolate
    } else if lower.contains("cooled") || lower.contains("cool to") {
        StepOp::Cool
    } else if lower.contains("heated") || lower.contains("heat to") || lower.contains("reflux") {
        StepOp::Heat
    } else if lower.contains("stir") {
        StepOp::Stir
    } else if lower.contains("charged")
        || lower.contains("added")
        || lower.contains("dissolved")
        || lower.contains("suspended")
    {
        StepOp::Charge
    } else {
        StepOp::Note
    }
}

fn extract_temperature_c(text: &str) -> Option<f64> {
    let lower = text.to_ascii_lowercase();
    for marker in ["°c", " c ", " c.", " c,", " c)", "° c"] {
        if let Some(pos) = lower.find(marker) {
            let prefix = text[..pos].trim_end();
            if let Some(num) = trailing_signed_number(prefix) {
                return Some(num);
            }
        }
    }
    if lower.contains("room temperature") || contains_word(&lower, "ambient") {
        return Some(23.0);
    }
    None
}

fn extract_duration_min(text: &str) -> Option<f64> {
    let lower = text.to_ascii_lowercase();
    for (unit, mult) in [
        (" h ", 60.0),
        (" h.", 60.0),
        (" h,", 60.0),
        (" hr", 60.0),
        (" hour", 60.0),
        (" min", 1.0),
    ] {
        if let Some(pos) = lower.find(unit) {
            let prefix = text[..pos].trim_end();
            if let Some(num) = trailing_positive_number(prefix) {
                return Some(num * mult);
            }
        }
    }
    if lower.contains("overnight") {
        return Some(960.0);
    }
    None
}

fn trailing_signed_number(s: &str) -> Option<f64> {
    let bytes = s.as_bytes();
    let mut i = bytes.len();
    while i > 0 && (bytes[i - 1].is_ascii_digit() || bytes[i - 1] == b'.' || bytes[i - 1] == b'-') {
        i -= 1;
    }
    s[i..].parse::<f64>().ok()
}

fn trailing_positive_number(s: &str) -> Option<f64> {
    let bytes = s.as_bytes();
    let mut i = bytes.len();
    while i > 0 && (bytes[i - 1].is_ascii_digit() || bytes[i - 1] == b'.') {
        i -= 1;
    }
    s[i..].parse::<f64>().ok().filter(|&v| v > 0.0)
}

fn extract_reagents_from_prose(text: &str, out: &mut Vec<ReagentSpec>) {
    // Parse segments with `Name (quantity, ...)` patterns
    let mut scan = text;
    let mut idx = 1usize;
    while let Some(open) = scan.find('(') {
        let before = &scan[..open];
        let after = &scan[open + 1..];
        let Some(close) = after.find(')') else { break };
        let inside = &after[..close];
        scan = &after[close + 1..];

        let mass_mg = find_unit_value(inside, &["mg", "g"]);
        let vol_ml = find_vol_value(inside);
        let mmol = find_unit_value_exact(inside, "mmol");
        let equiv = find_unit_value_exact(inside, "equiv");

        if mass_mg.is_none() && vol_ml.is_none() && mmol.is_none() {
            continue;
        }

        let name = extract_candidate_name(before);
        if name.is_empty() {
            continue;
        }
        let lower_name = name.to_ascii_lowercase();
        let lower_inside = inside.to_ascii_lowercase();
        if lower_name.contains("yield") || lower_inside.contains("yield") {
            continue;
        }

        let role = if lower_inside.contains("mol%")
            || lower_name.contains("pd")
            || lower_name.contains("cat")
        {
            crate::ir::ReactionRole::Catalyst
        } else if lookup_solvent(&name).is_some() && mass_mg.is_none() {
            crate::ir::ReactionRole::Solvent
        } else if !out
            .iter()
            .any(|r| r.role == crate::ir::ReactionRole::Starting)
            && !lower_name.contains("base")
        {
            crate::ir::ReactionRole::Starting
        } else {
            crate::ir::ReactionRole::Reagent
        };

        let limiting = role == crate::ir::ReactionRole::Starting;
        let id = match role {
            crate::ir::ReactionRole::Catalyst => format!("C{idx}"),
            crate::ir::ReactionRole::Solvent => format!("S{idx}"),
            _ => format!("R{idx}"),
        };
        idx += 1;

        let mw_g_mol = match (mass_mg, mmol) {
            (Some(mg), Some(mm)) if mm > 0.0 => Some(((mg / mm) * 1000.0).round() / 1000.0),
            _ => parse_formula_mw(&name),
        };
        out.push(ReagentSpec {
            id,
            name,
            role,
            formula: None,
            cas: None,
            mw_g_mol,
            equivalents: equiv.or(if limiting { Some(1.0) } else { None }),
            mol_pct: None,
            mass_mg,
            volume_ml: vol_ml,
            mmol,
            molarity_m: None,
            density_g_ml: None,
            limiting,
        });
    }
}

fn extract_candidate_name(before: &str) -> String {
    let trimmed = before.trim_end();
    let split = trimmed
        .rfind([',', ';', '.', ':'])
        .map(|i| i + 1)
        .unwrap_or(0);
    let mut chunk = trimmed[split..].trim();
    for prep in [
        "of ",
        "with ",
        "to ",
        "charged with ",
        "added ",
        "and ",
        "a solution of ",
        "in ",
    ] {
        if let Some(pos) = chunk.to_ascii_lowercase().rfind(prep) {
            chunk = chunk[pos + prep.len()..].trim();
        }
    }
    chunk
        .trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, ')' | ']' | '+' | '-'))
        .to_string()
}

fn find_unit_value(inside: &str, units: &[&str]) -> Option<f64> {
    for part in inside.split([',', ';']) {
        let p = part.trim().to_ascii_lowercase();
        for &u in units {
            if let Some(prefix) = p.strip_suffix(u) {
                if let Ok(v) = prefix.trim().parse::<f64>() {
                    return Some(if u == "g" { v * 1000.0 } else { v });
                }
            }
        }
    }
    None
}

fn find_vol_value(inside: &str) -> Option<f64> {
    for part in inside.split([',', ';']) {
        let p = part.trim().to_ascii_lowercase();
        if let Some(prefix) = p.strip_suffix("ml") {
            if let Ok(v) = prefix.trim().parse::<f64>() {
                return Some(v);
            }
        } else if let Some(prefix) = p.strip_suffix("ul") {
            if let Ok(v) = prefix.trim().parse::<f64>() {
                return Some(v * 0.001);
            }
        }
    }
    None
}

fn find_unit_value_exact(inside: &str, unit: &str) -> Option<f64> {
    for part in inside.split([',', ';']) {
        let p = part.trim().to_ascii_lowercase();
        if let Some(prefix) = p.strip_suffix(unit) {
            if let Ok(v) = prefix.trim().parse::<f64>() {
                return Some(v);
            }
        }
    }
    None
}

fn extract_yield_from_prose(lower: &str) -> Option<(Option<f64>, Option<f64>)> {
    for kw in ["yield", "afford", "isolat"] {
        if let Some(pos) = lower.find(kw) {
            let tail = &lower[pos..lower.len().min(pos + 96)];
            let pct = tail
                .find('%')
                .and_then(|p| trailing_positive_number(tail[..p].trim_end()));
            let mg = find_unit_in_span(tail, "mg")
                .or_else(|| find_unit_in_span(tail, "g").map(|g| g * 1000.0));
            if pct.is_some() || mg.is_some() {
                return Some((mg, pct));
            }
        }
    }
    None
}

fn find_unit_in_span(span: &str, unit: &str) -> Option<f64> {
    for tok in span.split(['(', ')', ',', ';']) {
        if let Some(prefix) = tok.trim().strip_suffix(unit) {
            if let Some(num) = trailing_positive_number(prefix.trim_end()) {
                return Some(num);
            }
        }
    }
    None
}

fn has_any_condition(c: &ConditionSpec) -> bool {
    c.temperature_c.is_some()
        || c.duration_min.is_some()
        || c.atmosphere.is_some()
        || c.solvent.is_some()
        || c.neat
        || c.reflux
        || c.sealed
}

fn format_atom(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.is_empty()
        || trimmed.contains(char::is_whitespace)
        || trimmed.contains('"')
        || trimmed.contains('=')
    {
        format!("\"{}\"", escape_quoted(trimmed))
    } else {
        trimmed.to_string()
    }
}

fn escape_quoted(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn unquote(s: &str) -> String {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        s[1..s.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\")
    } else {
        s.to_string()
    }
}

fn tokenize_kv(input: &str, line_no: usize) -> Result<Vec<String>, DslParseError> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut escaped = false;

    for ch in input.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if ch.is_whitespace() && !in_quotes {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            continue;
        }
        cur.push(ch);
    }
    if in_quotes {
        return Err(DslParseError {
            line: line_no,
            message: "unterminated quote".into(),
        });
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    Ok(tokens)
}

fn split_kv(tok: &str, line_no: usize) -> Result<(&str, String), DslParseError> {
    let (k, v) = tok.split_once('=').ok_or_else(|| DslParseError {
        line: line_no,
        message: format!("expected key=value token, got '{tok}'"),
    })?;
    Ok((k.trim(), v.trim().to_string()))
}

fn parse_bool_token(v: &str, line_no: usize) -> Result<bool, DslParseError> {
    match v.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Ok(true),
        "false" | "0" | "no" => Ok(false),
        _ => Err(DslParseError {
            line: line_no,
            message: format!("invalid boolean '{v}'"),
        }),
    }
}

fn parse_f64_token(v: &str, key: &str, line_no: usize) -> Result<f64, DslParseError> {
    v.parse::<f64>().map_err(|_| DslParseError {
        line: line_no,
        message: format!("invalid number for {key}: '{v}'"),
    })
}

fn parse_temp_token(v: &str, line_no: usize) -> Result<f64, DslParseError> {
    let num = v.trim_end_matches(['C', 'c', '°']);
    parse_f64_token(num, "temp", line_no)
}

fn parse_duration_token(v: &str, line_no: usize) -> Result<f64, DslParseError> {
    let lower = v.to_ascii_lowercase();
    if let Some(s) = lower.strip_suffix("min") {
        parse_f64_token(s, "duration", line_no)
    } else if let Some(s) = lower.strip_suffix('h') {
        Ok(parse_f64_token(s, "duration", line_no)? * 60.0)
    } else {
        parse_f64_token(&lower, "duration", line_no)
    }
}

fn parse_mass_mg_token(v: &str, line_no: usize) -> Result<f64, DslParseError> {
    let lower = v.to_ascii_lowercase();
    if let Some(s) = lower.strip_suffix("mg") {
        parse_f64_token(s, "mass", line_no)
    } else if let Some(s) = lower.strip_suffix("kg") {
        Ok(parse_f64_token(s, "mass", line_no)? * 1_000_000.0)
    } else if let Some(s) = lower.strip_suffix('g') {
        Ok(parse_f64_token(s, "mass", line_no)? * 1000.0)
    } else {
        parse_f64_token(&lower, "mass", line_no)
    }
}

fn parse_vol_ml_token(v: &str, line_no: usize) -> Result<f64, DslParseError> {
    let lower = v.to_ascii_lowercase();
    if let Some(s) = lower.strip_suffix("ml") {
        parse_f64_token(s, "volume", line_no)
    } else if let Some(s) = lower.strip_suffix("ul") {
        Ok(parse_f64_token(s, "volume", line_no)? * 0.001)
    } else if let Some(s) = lower.strip_suffix('l') {
        Ok(parse_f64_token(s, "volume", line_no)? * 1000.0)
    } else {
        parse_f64_token(&lower, "volume", line_no)
    }
}

fn parse_mmol_token(v: &str, line_no: usize) -> Result<f64, DslParseError> {
    let lower = v.to_ascii_lowercase();
    if let Some(s) = lower.strip_suffix("mmol") {
        parse_f64_token(s, "mmol", line_no)
    } else if let Some(s) = lower.strip_suffix("mol") {
        Ok(parse_f64_token(s, "mmol", line_no)? * 1000.0)
    } else {
        parse_f64_token(&lower, "mmol", line_no)
    }
}

fn parse_molarity_token(v: &str, line_no: usize) -> Result<f64, DslParseError> {
    let s = v.trim_end_matches(['M', 'm']);
    parse_f64_token(s, "molarity", line_no)
}

fn parse_pct_token(v: &str, line_no: usize) -> Result<f64, DslParseError> {
    let s = v.trim_end_matches('%');
    parse_f64_token(s, "pct", line_no)
}
