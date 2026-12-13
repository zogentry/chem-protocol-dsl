//! Deterministic Protocol DSL v5.5 structural, token, and chemistry validator.

use super::parser::{clean_dsl_response, compact_dsl_to_protocol_ir, is_pressure_token, parse_dsl};
use crate::validator::{validate_protocol, ValidationSeverity};
use serde::{Deserialize, Serialize};

/// Severity of a Protocol DSL v5.5 validation finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DslIssueSeverity {
    Error,
    Warning,
}

/// One structural, token, or chemical validation finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DslValidationIssue {
    pub section: String,
    pub severity: DslIssueSeverity,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
}

/// Result of validating a Protocol DSL v5.5 string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DslValidationResult {
    pub valid: bool,
    pub issues: Vec<DslValidationIssue>,
}

/// Configuration knobs for [`validate_dsl`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ValidatorOptions {
    pub allow_missing_workup: bool,
    pub allow_missing_purification: bool,
    pub partial: bool,
    /// When true (default via [`validate_dsl_with_chemistry`]), also runs
    /// deterministic stoichiometry, boiling-point, and yield checks on numeric
    /// header amounts.
    pub check_chemistry: bool,
}

/// Validate a complete Protocol DSL v5.5 string (structural + token grammar).
pub fn validate_dsl(dsl: &str, options: ValidatorOptions) -> Result<DslValidationResult, String> {
    if dsl.trim().is_empty() {
        return Err("DSL input must be a non-empty string".to_owned());
    }

    let mut issues = Vec::new();
    let cleaned = clean_dsl_response(dsl);

    let mut setup_lines = Vec::new();
    let mut reaction_lines = Vec::new();
    let mut workup_lines = Vec::new();
    let mut purification_lines = Vec::new();

    for raw in cleaned.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with("SETUP_") {
            setup_lines.push(line);
        } else if line.starts_with("REACTION_") {
            reaction_lines.push(line);
        } else if line.starts_with("WORKUP_") {
            workup_lines.push(line);
        } else if line.starts_with("PURIFICATION_") {
            purification_lines.push(line);
        }
    }

    if setup_lines.is_empty() {
        if !options.partial {
            push_issue(
                &mut issues,
                "SETUP_",
                DslIssueSeverity::Error,
                "Missing SETUP_ section",
                None,
                Some("Add a SETUP_ line such as SETUP_rbf|=TLC;"),
            );
        }
    } else {
        for line in &setup_lines {
            validate_setup(line, &mut issues);
        }
    }

    if reaction_lines.is_empty() {
        if !options.partial {
            push_issue(
                &mut issues,
                "REACTION_",
                DslIssueSeverity::Error,
                "Missing REACTION_ section",
                None,
                Some("Add a REACTION_ line such as REACTION_solv1+R1_roomtemp | R2_stir60;"),
            );
        }
    } else {
        for line in &reaction_lines {
            validate_reaction(line, &mut issues, options.partial);
        }
    }

    if !options.partial {
        if !options.allow_missing_workup && workup_lines.is_empty() {
            push_issue(
                &mut issues,
                "WORKUP_",
                DslIssueSeverity::Warning,
                "Missing WORKUP_ section",
                None,
                Some("Use WORKUP_none; if loaded directly onto a column"),
            );
        }
        if !options.allow_missing_purification && purification_lines.is_empty() {
            push_issue(
                &mut issues,
                "PURIFICATION_",
                DslIssueSeverity::Warning,
                "Missing PURIFICATION_ section",
                None,
                Some("Add PURIFICATION_|product-unknown if crude"),
            );
        }
    }

    for line in &workup_lines {
        validate_workup(line, &mut issues, options.partial);
    }
    for line in &purification_lines {
        validate_purification(line, &mut issues, options.partial);
    }

    // Verify reagent table sanity and references used in REACTION_ when REAGENTS: header is present
    let parsed = parse_dsl(&cleaned);
    if cleaned.contains("REAGENTS:") {
        validate_reagents_section(&cleaned, &mut issues);
    }
    if cleaned.contains("REAGENTS:") && !options.partial {
        if parsed.product.is_empty() {
            push_issue(
                &mut issues,
                "REAGENTS:",
                DslIssueSeverity::Warning,
                "Missing PRODUCT = line in REAGENTS: section",
                None,
                Some("List PRODUCT = <target compound> first in REAGENTS:"),
            );
        }
        for line in &reaction_lines {
            check_declared_refs(line, &parsed.reagents, &mut issues);
        }
    }

    if options.check_chemistry && !options.partial {
        let ir = compact_dsl_to_protocol_ir(&parsed);
        let chem_report = validate_protocol(&ir);
        for ci in chem_report.issues {
            // Only forward substantive physical/stoichiometric findings (skip generic
            // IR-level notices when the DSL header omitted optional masses/MWs).
            if matches!(
                ci.code,
                crate::validator::ValidationCode::SolventBoilingPointExceeded
                    | crate::validator::ValidationCode::YieldOutOfRange
                    | crate::validator::ValidationCode::MassMmolMwMismatch
                    | crate::validator::ValidationCode::EquivalenceMismatch
                    | crate::validator::ValidationCode::NonFiniteOrNegativeQuantity
            ) {
                issues.push(DslValidationIssue {
                    section: "CHEMISTRY".to_owned(),
                    severity: match ci.severity {
                        ValidationSeverity::Error => DslIssueSeverity::Error,
                        ValidationSeverity::Warning => DslIssueSeverity::Warning,
                    },
                    message: ci.message,
                    detail: Some(ci.path),
                    suggestion: (!ci.suggestion.is_empty()).then_some(ci.suggestion),
                });
            }
        }
    }

    let valid = !issues.iter().any(|i| i.severity == DslIssueSeverity::Error);
    Ok(DslValidationResult { valid, issues })
}

/// Validate a Protocol DSL v5.5 document with both grammar/token checks AND
/// deterministic physical chemistry checks (boiling point, yield bounds, stoichiometry).
pub fn validate_dsl_with_chemistry(dsl: &str) -> Result<DslValidationResult, String> {
    validate_dsl(
        dsl,
        ValidatorOptions {
            check_chemistry: true,
            ..ValidatorOptions::default()
        },
    )
}

/// Validate a partial/streaming Protocol DSL v5.5 fragment.
pub fn validate_partial_dsl(partial_dsl: &str) -> Result<DslValidationResult, String> {
    validate_dsl(
        partial_dsl,
        ValidatorOptions {
            partial: true,
            allow_missing_workup: true,
            allow_missing_purification: true,
            check_chemistry: false,
        },
    )
}

/// Format validation issues as a bullet list suitable for feeding into [`super::build_correction_prompt`].
#[must_use]
pub fn format_issues(issues: &[DslValidationIssue]) -> String {
    issues
        .iter()
        .map(|i| {
            let sev = match i.severity {
                DslIssueSeverity::Error => "ERROR",
                DslIssueSeverity::Warning => "WARNING",
            };
            match &i.detail {
                Some(d) => format!("- [{}] {sev}: {} ({d})", i.section, i.message),
                None => format!("- [{}] {sev}: {}", i.section, i.message),
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn push_issue(
    issues: &mut Vec<DslValidationIssue>,
    section: &str,
    severity: DslIssueSeverity,
    message: impl Into<String>,
    detail: Option<&str>,
    suggestion: Option<&str>,
) {
    issues.push(DslValidationIssue {
        section: section.to_owned(),
        severity,
        message: message.into(),
        detail: detail.map(str::to_owned),
        suggestion: suggestion.map(str::to_owned),
    });
}

fn validate_setup(line: &str, issues: &mut Vec<DslValidationIssue>) {
    let Some(rest) = line
        .strip_prefix("SETUP_")
        .and_then(|s| s.strip_suffix(';'))
    else {
        push_issue(
            issues,
            "SETUP_",
            DslIssueSeverity::Error,
            "Invalid SETUP_ format (must end with ';')",
            Some(line),
            None,
        );
        return;
    };

    let (body, monitor) = match rest.rsplit_once("|=") {
        Some((b, m)) => (b, Some(m.trim())),
        None => (rest, None),
    };

    if let Some(mon) = monitor {
        if !matches!(
            mon.to_ascii_uppercase().as_str(),
            "TLC" | "LCMS" | "HPLC" | "GC" | "NMR" | "IR" | "MS"
        ) {
            push_issue(
                issues,
                "SETUP_",
                DslIssueSeverity::Warning,
                format!("Monitoring method \"{mon}\" is unusual. Common: TLC, LCMS, HPLC, GC."),
                Some(mon),
                None,
            );
        }
    }

    if body.trim().is_empty() {
        return;
    }

    for tok in body.split('|').map(str::trim).filter(|t| !t.is_empty()) {
        if !is_valid_setup_token(tok) {
            push_issue(
                issues,
                "SETUP_",
                DslIssueSeverity::Warning,
                format!("Setup token \"{tok}\" doesn't match known patterns."),
                Some(tok),
                None,
            );
        }
    }
}

fn validate_reaction(line: &str, issues: &mut Vec<DslValidationIssue>, partial: bool) {
    let Some(raw_body) = line
        .strip_prefix("REACTION_")
        .and_then(|s| s.strip_suffix(';'))
    else {
        push_issue(
            issues,
            "REACTION_",
            DslIssueSeverity::Error,
            "Invalid REACTION_ format (must end with ';')",
            Some(line),
            None,
        );
        return;
    };

    let body = strip_inline_monitoring(raw_body);
    let phases: Vec<&str> = body
        .split('|')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();

    if !partial && phases.is_empty() {
        push_issue(
            issues,
            "REACTION_",
            DslIssueSeverity::Error,
            "REACTION_ section has no phases",
            None,
            None,
        );
        return;
    }

    for phase in phases {
        validate_phase_tokens(phase, issues);
    }
}

fn validate_phase_tokens(phase: &str, issues: &mut Vec<DslValidationIssue>) {
    for raw_tok in phase.split('+').map(str::trim).filter(|t| !t.is_empty()) {
        let tok: String = if raw_tok.contains('"') {
            raw_tok.to_owned()
        } else {
            raw_tok.chars().filter(|c| !c.is_whitespace()).collect()
        };

        if !tok.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(
                    c,
                    '~' | '_'
                        | '*'
                        | '.'
                        | '-'
                        | '/'
                        | '['
                        | ']'
                        | ':'
                        | '('
                        | ')'
                        | ','
                        | '='
                        | '"'
                        | '\''
                        | ' '
                )
        }) {
            push_issue(
                issues,
                "REACTION_",
                DslIssueSeverity::Error,
                "Invalid characters in reaction token",
                Some(&tok),
                None,
            );
            continue;
        }

        let base = tok.split('_').next().unwrap_or("");
        if is_decimal_number(base) {
            push_issue(
                issues,
                "REACTION_",
                DslIssueSeverity::Error,
                format!(
                    "Stray decimal number \"{base}\" found. Use reagent references (R1, R2, R3, ...) instead."
                ),
                Some(&tok),
                None,
            );
            continue;
        }
        if !base.is_empty() && base.chars().all(|c| c.is_ascii_digit()) {
            push_issue(
                issues,
                "REACTION_",
                DslIssueSeverity::Error,
                format!("Bare number \"{base}\" found. Reagents must use R# format."),
                Some(&tok),
                None,
            );
            continue;
        }
        if tok == "conc" || tok.starts_with("conc-") {
            push_issue(
                issues,
                "REACTION_",
                DslIssueSeverity::Error,
                format!("Concentration token \"{tok}\" belongs in WORKUP_, not REACTION_."),
                Some(&tok),
                Some("Close REACTION_; and start a WORKUP_conc; line instead"),
            );
            continue;
        }

        if !is_valid_reaction_token(&tok) {
            push_issue(
                issues,
                "REACTION_",
                DslIssueSeverity::Warning,
                format!("Reaction token \"{tok}\" doesn't match known patterns."),
                Some(&tok),
                None,
            );
        }
    }
}

fn validate_workup(line: &str, issues: &mut Vec<DslValidationIssue>, partial: bool) {
    let Some(body) = line
        .strip_prefix("WORKUP_")
        .and_then(|s| s.strip_suffix(';'))
    else {
        push_issue(
            issues,
            "WORKUP_",
            DslIssueSeverity::Error,
            "Invalid WORKUP_ format (must end with ';')",
            Some(line),
            None,
        );
        return;
    };

    let tokens: Vec<&str> = body
        .split('|')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();

    if !partial && tokens.is_empty() {
        push_issue(
            issues,
            "WORKUP_",
            DslIssueSeverity::Warning,
            "WORKUP_ section is empty",
            None,
            Some("Use WORKUP_none; when there is no workup"),
        );
        return;
    }

    for tok in tokens {
        if !tok.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(
                    c,
                    '~' | '_'
                        | '.'
                        | '-'
                        | '/'
                        | '['
                        | ']'
                        | '%'
                        | ','
                        | '+'
                        | '"'
                        | '\''
                        | ':'
                        | ' '
                )
        }) {
            push_issue(
                issues,
                "WORKUP_",
                DslIssueSeverity::Error,
                "Invalid characters in workup token",
                Some(tok),
                None,
            );
            continue;
        }

        if is_bare_digits(tok) || is_r_ref(tok) {
            push_issue(
                issues,
                "WORKUP_",
                DslIssueSeverity::Error,
                format!(
                    "Reagent reference \"{tok}\" found in workup section. Use workup tokens only."
                ),
                Some(tok),
                None,
            );
            continue;
        }

        let trimmed_dry = tok.strip_prefix('~').unwrap_or(tok);
        if let Some((prefix, _)) = trimmed_dry.split_once('_') {
            if is_r_ref(prefix) || is_solv_ref(prefix) {
                push_issue(
                    issues,
                    "WORKUP_",
                    DslIssueSeverity::Error,
                    format!(
                        "Reagent addition \"{tok}\" found in workup section. Move to REACTION_."
                    ),
                    Some(tok),
                    None,
                );
                continue;
            }
        }

        if ["dil-", "add-", "heat-", "stir-", "mix-", "pour-"]
            .iter()
            .any(|bad| tok.starts_with(bad))
        {
            push_issue(
                issues,
                "WORKUP_",
                DslIssueSeverity::Error,
                format!("Invented workup token \"{tok}\". Use valid tokens."),
                Some(tok),
                Some("Use dilute-X, quench-X, extract-X, wash-X, dry-X, filter, or conc"),
            );
            continue;
        }

        if !is_valid_workup_token(tok) && !partial {
            push_issue(
                issues,
                "WORKUP_",
                DslIssueSeverity::Warning,
                format!("Workup token \"{tok}\" doesn't match known patterns."),
                Some(tok),
                None,
            );
        }
    }
}

fn validate_purification(line: &str, issues: &mut Vec<DslValidationIssue>, partial: bool) {
    let Some(rest) = line.strip_prefix("PURIFICATION_") else {
        push_issue(
            issues,
            "PURIFICATION_",
            DslIssueSeverity::Error,
            "Invalid PURIFICATION_ format",
            Some(line),
            None,
        );
        return;
    };
    let body = rest.split(';').next().unwrap_or(rest);
    let tokens: Vec<&str> = body
        .split('|')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();

    for tok in tokens {
        if !tok.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(
                    c,
                    '~' | '_' | '.' | '-' | '/' | '[' | ']' | '%' | ':' | ',' | '"' | ' ' | '+'
                )
        }) {
            push_issue(
                issues,
                "PURIFICATION_",
                DslIssueSeverity::Error,
                "Invalid characters in purification token",
                Some(tok),
                None,
            );
            continue;
        }

        if !tok.starts_with("product-")
            && [
                "concentrate",
                "quench-",
                "extract-",
                "wash-",
                "dry-",
                "filter",
                "partition-",
            ]
            .iter()
            .any(|bad| tok.starts_with(bad))
        {
            push_issue(
                issues,
                "PURIFICATION_",
                DslIssueSeverity::Error,
                format!("Workup token \"{tok}\" found in purification. Move to WORKUP_."),
                Some(tok),
                None,
            );
            continue;
        }

        if !is_valid_purification_token(tok) && !partial {
            push_issue(
                issues,
                "PURIFICATION_",
                DslIssueSeverity::Warning,
                format!("Purification token \"{tok}\" doesn't match known patterns."),
                Some(tok),
                None,
            );
        }
    }
}

fn check_declared_refs(
    reaction_line: &str,
    declared: &std::collections::BTreeMap<String, super::parser::ParsedReagentEntry>,
    issues: &mut Vec<DslValidationIssue>,
) {
    let body = reaction_line
        .strip_prefix("REACTION_")
        .unwrap_or(reaction_line)
        .trim_end_matches(';');
    for phase in body.split('|') {
        for part in phase.split('+') {
            let trimmed = part.trim().trim_start_matches('~');
            let candidate = if let Some(inner) = trimmed.strip_prefix('[') {
                inner.split('-').next().unwrap_or("")
            } else {
                trimmed.split('_').next().unwrap_or("")
            };
            if is_r_ref(candidate) && !declared.contains_key(candidate) {
                push_issue(
                    issues,
                    "REACTION_",
                    DslIssueSeverity::Error,
                    format!("Undeclared reagent reference \"{candidate}\" used in REACTION_."),
                    Some(candidate),
                    Some("Declare every R# used in REACTION_ inside REAGENTS:"),
                );
            }
        }
    }
}

// ============================================================================
// TOKEN MATCHERS (zero-dependency, deterministic Rust equivalents of v5.5 regexes)
// ============================================================================

fn is_valid_setup_token(tok: &str) -> bool {
    if tok.is_empty()
        || matches!(
            tok,
            "FPT"
                | "condenser"
                | "photoreactor"
                | "sonicate"
                | "stirbar"
                | "magnetic-stir"
                | "mechanical-stir"
                | "overhead-stir"
                | "septum"
                | "rubber-septum"
                | "teflon-septum"
                | "teflon-cap"
                | "screw-cap"
                | "stopper"
                | "glass-stopper"
        )
    {
        return true;
    }
    if is_pressure_token(tok) {
        return true;
    }
    if let Some(gas) = tok.strip_suffix("-balloon") {
        if matches!(
            gas.to_ascii_lowercase().as_str(),
            "o2" | "h2" | "n2" | "ar" | "co"
        ) {
            return true;
        }
    }
    if let Some(gas) = tok.strip_prefix("sparge-") {
        if matches!(
            gas.to_ascii_lowercase().as_str(),
            "ar" | "n2" | "o2" | "o3" | "co" | "h2"
        ) {
            return true;
        }
    }
    if let Some(gas) = tok.strip_prefix("degas-") {
        if matches!(gas.to_ascii_lowercase().as_str(), "ar" | "n2" | "o2") {
            return true;
        }
    }
    if let Some(n) = tok.strip_prefix("fpt-") {
        if is_bare_digits(n) {
            return true;
        }
    }
    if let Some(rest) = tok.strip_prefix("vac-fill-") {
        if let Some((gas, times)) = rest.split_once("-x") {
            if matches!(gas.to_ascii_lowercase().as_str(), "ar" | "n2" | "o2")
                && is_bare_digits(times)
            {
                return true;
            }
        }
    }
    if let Some(solv) = tok.strip_prefix("azeotrope-") {
        if !solv.is_empty() && solv.chars().all(|c| c.is_ascii_alphanumeric()) {
            return true;
        }
    }
    is_valid_vessel_token(tok)
}

fn is_valid_vessel_token(raw: &str) -> bool {
    let mut s = raw.strip_prefix('~').unwrap_or(raw).to_owned();
    // Strip optional trailing atmosphere `_(ar|n2|o2)`
    if let Some(idx) = s.find("_(") {
        if let Some(end_rel) = s[idx + 2..].find(')') {
            let gas = s[idx + 2..idx + 2 + end_rel].to_ascii_lowercase();
            if !matches!(gas.as_str(), "ar" | "n2" | "o2") {
                return false;
            }
            s.replace_range(idx..idx + 2 + end_rel + 1, "");
        }
    }
    // Strip optional outer parens `(v-20ml)` and allow `~` inside parens e.g. `(~v-20ml)`
    if s.starts_with('(') && s.ends_with(')') && s.len() >= 2 {
        s = s[1..s.len() - 1].to_owned();
        if let Some(stripped) = s.strip_prefix('~') {
            s = stripped.to_owned();
        }
    }
    // Strip descriptor prefixes
    const PREFIXES: &[&str] = &[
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
        let mut hit = false;
        for p in PREFIXES {
            if let Some(rest) = s.strip_prefix(p) {
                s = rest.to_owned();
                hit = true;
                break;
            }
        }
        if !hit {
            break;
        }
    }
    // Strip optional condenser `-/water/`, `-/air/`, `-/dry-ice/`, `-/liq-n2/`
    for cond in ["-/water/", "-/air/", "-/dry-ice/", "-/liq-n2/"] {
        if let Some(stripped) = s.strip_suffix(cond) {
            s = stripped.to_owned();
            break;
        }
    }
    if let Some(stripped) = s.strip_suffix("-@") {
        s = stripped.to_owned();
    }
    // Strip optional size suffix `-250ml`, `-1L`, `-8dram`
    if let Some(pos) = s.rfind('-') {
        let tail = &s[pos + 1..];
        let tail_lower = tail.to_ascii_lowercase();
        let is_size = ["ml", "dram", "l"]
            .iter()
            .any(|u| tail_lower.strip_suffix(u).is_some_and(is_number));
        if is_size {
            s.truncate(pos);
        }
    }
    matches!(
        s.as_str(),
        "v" | "vial"
            | "rbf"
            | "2nf"
            | "3nf"
            | "vessel"
            | "tube"
            | "beaker"
            | "erlenmeyer"
            | "pressure-flask"
            | "test-tube"
            | "bomb"
            | "autoclave"
            | "parr"
            | "schlenk"
            | "microcentrifuge"
            | "NMRtube"
            | "nmr-tube"
    )
}

fn is_valid_reaction_token(tok: &str) -> bool {
    if matches!(tok, "O2" | "H2" | "N2" | "Ar") {
        return true;
    }
    if let Some(mon) = tok.strip_prefix('=') {
        return matches!(mon, "TLC" | "LCMS" | "HPLC" | "GC" | "NMR" | "IR" | "MS");
    }
    // Photochemistry: hv-blue, hv-400nm_sparge-O2_stir60
    if let Some(rest) = tok.strip_prefix("hv-") {
        let mut parts = rest.split('_');
        let Some(light) = parts.next() else {
            return false;
        };
        let valid_light = (!light.is_empty() && light.chars().all(|c| c.is_ascii_lowercase()))
            || light.strip_suffix("nm").is_some_and(is_bare_digits);
        if !valid_light {
            return false;
        }
        return parts.all(|p| is_sparge_part(p) || is_duration_modifier(p));
    }
    // Mid-reaction sparge
    if tok.starts_with("sparge-") {
        let mut parts = tok.split('_');
        let Some(first) = parts.next() else {
            return false;
        };
        return is_sparge_part(first) && parts.all(is_duration_modifier);
    }
    // Temp change: cool-to--78, warm-to-roomtemp_stir120
    if tok.starts_with("cool-to-") || tok.starts_with("warm-to-") {
        let mut parts = tok.split('_');
        let Some(head) = parts.next() else {
            return false;
        };
        let target = head
            .strip_prefix("cool-to-")
            .or_else(|| head.strip_prefix("warm-to-"))
            .unwrap_or("");
        let valid_target = matches!(target, "roomtemp" | "reflux" | "rt")
            || is_signed_number(target)
            || target.strip_prefix('-').is_some_and(is_signed_number);
        return valid_target && parts.all(|p| p == "conc" || is_duration_modifier(p));
    }
    // Quench in reaction
    if let Some(rest) = tok.strip_prefix("quench-") {
        return !rest.is_empty();
    }
    // Dilute / treat / reflux
    if tok.starts_with("dilute-") || tok.starts_with("treat-") {
        return true;
    }
    if tok == "reflux" || tok.starts_with("reflux_") {
        return tok
            .split('_')
            .skip(1)
            .all(|p| is_temp_modifier(p) || is_duration_modifier(p));
    }
    // Leading underscore modifiers (`_stir60`, `_overnight`, `_microwave150_stir30`, `_temp0_stir30`)
    if let Some(rest) = tok.strip_prefix('_') {
        return rest
            .split('_')
            .all(|p| is_temp_modifier(p) || is_duration_modifier(p));
    }
    // Stock solution `[R2-THF-1.0M]_dropwise15_stir30` or `[R1-solv1/solv2-0.5M]`
    if tok.starts_with('[') {
        let Some(close) = tok.find(']') else {
            return false;
        };
        let inside = &tok[1..close];
        let tail = &tok[close + 1..];
        let mut dash_parts = inside.split('-');
        let Some(first) = dash_parts.next() else {
            return false;
        };
        if !(is_r_ref(first) || is_solv_ref(first)) {
            return false;
        }
        if dash_parts.next().is_none() {
            return false;
        }
        if tail.is_empty() {
            return true;
        }
        return tail
            .strip_prefix('_')
            .is_some_and(|r| r.split('_').all(is_reaction_modifier));
    }
    // Reagent / solvent / mixed solvent / crude with optional `~` and modifiers
    let s = tok.strip_prefix('~').unwrap_or(tok);
    let mut parts = s.split('_');
    let Some(base) = parts.next() else {
        return false;
    };
    let valid_base = is_r_ref(base)
        || is_solv_ref(base)
        || base == "crude"
        || base
            .split_once('/')
            .is_some_and(|(a, b)| is_solv_ref(a) && is_solv_ref(b));
    if !valid_base {
        return false;
    }
    parts.all(is_reaction_modifier)
}

fn is_valid_workup_token(tok: &str) -> bool {
    if matches!(
        tok,
        "none"
            | "conc"
            | "con"
            | "concentrate"
            | "concentrated"
            | "dry"
            | "filter"
            | "filt"
            | "extract"
            | "saltNaCl"
            | "charcoal"
    ) {
        return true;
    }
    if tok.starts_with("cool-to-") || tok.starts_with("warm-to-") {
        return true;
    }
    if tok.starts_with("conc-")
        || tok.starts_with("quench-")
        || tok.starts_with("q-")
        || tok.starts_with("transfer-")
        || tok.starts_with("dilute-")
        || tok.starts_with("partition-")
        || tok.starts_with("extract-")
        || tok.starts_with("ext-")
        || tok.starts_with("wash-")
        || tok.starts_with("w-")
        || tok.starts_with("dry-")
        || tok.starts_with("filter-")
        || tok.starts_with("pHAdj-")
        || tok.starts_with("treat-")
        || tok.starts_with("azeotrope-")
        || tok.starts_with("triturate-")
        || tok.starts_with("precipitate-")
        || tok.starts_with("store-")
    {
        return true;
    }
    false
}

fn is_valid_purification_token(tok: &str) -> bool {
    if tok.starts_with("flash-")
        || tok.starts_with("cc-")
        || tok.starts_with("gravity-")
        || tok.starts_with("load-")
        || tok.starts_with("ptlc-")
        || tok.starts_with("recryst-")
        || tok.starts_with("triturate-")
        || tok.starts_with("distill")
        || tok.starts_with("dist-")
        || tok.starts_with("telescope-")
        || tok.starts_with("product-")
        || tok.starts_with("HPLC")
        || tok.starts_with("prepHPLC")
    {
        return true;
    }
    // Eluent: A/B-10%, A/B-0to50%, [hex-0.5%NEt3]/EtOAc-10%, "Polar Express"/hex-10%
    if tok.contains('/') && tok.ends_with('%') {
        return true;
    }
    false
}

fn is_reaction_modifier(p: &str) -> bool {
    is_temp_modifier(p)
        || is_delivery_modifier(p)
        || is_duration_modifier(p)
        || matches!(p, "soln" | "susp")
}

fn is_temp_modifier(p: &str) -> bool {
    if matches!(p, "roomtemp" | "reflux" | "rt") {
        return true;
    }
    if let Some(rest) = p.strip_prefix("temp") {
        return is_signed_number(rest) || rest.strip_prefix('-').is_some_and(is_signed_number);
    }
    if let Some(rest) = p.strip_prefix("microwave") {
        return is_bare_digits(rest);
    }
    false
}

fn is_delivery_modifier(p: &str) -> bool {
    if let Some(rest) = p.strip_prefix("dropwise") {
        return rest.is_empty() || is_bare_digits(rest);
    }
    if let Some(rest) = p.strip_prefix("portions") {
        if rest.is_empty() || rest == "-unspec" || is_bare_digits(rest) {
            return true;
        }
        if let Some((n, t)) = rest.split_once('-') {
            return is_bare_digits(n) && t.strip_suffix("min").is_some_and(is_bare_digits);
        }
    }
    false
}

fn is_duration_modifier(p: &str) -> bool {
    if p == "overnight" {
        return true;
    }
    if let Some(rest) = p.strip_prefix("stir") {
        let num = rest
            .strip_suffix("min")
            .or_else(|| rest.strip_suffix("hr"))
            .or_else(|| rest.strip_suffix("days"))
            .or_else(|| rest.strip_suffix("day"))
            .unwrap_or(rest);
        return is_bare_digits(num) || is_decimal_number(num);
    }
    if let Some(rest) = p.strip_prefix("sonicate") {
        if rest.is_empty() || rest.starts_with("-until-") || rest == "-homog" {
            return true;
        }
        let num = rest.strip_suffix("min").unwrap_or(rest);
        return is_bare_digits(num) || is_decimal_number(num);
    }
    if let Some(rest) = p.strip_prefix("until-") {
        return !rest.is_empty();
    }
    false
}

fn is_sparge_part(p: &str) -> bool {
    p.strip_prefix("sparge-").is_some_and(|gas| {
        matches!(
            gas.to_ascii_lowercase().as_str(),
            "ar" | "n2" | "o2" | "o3" | "co" | "h2"
        )
    })
}

fn strip_inline_monitoring(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(idx) = rest.find("|=") {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + 2..];
        let skip = after
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(after.len());
        rest = &after[skip..];
    }
    out.push_str(rest);
    out.trim().to_owned()
}

fn is_r_ref(s: &str) -> bool {
    s.strip_prefix('R').is_some_and(is_bare_digits)
}

fn is_solv_ref(s: &str) -> bool {
    s == "solv" || s.strip_prefix("solv").is_some_and(is_bare_digits)
}

fn is_bare_digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

fn is_signed_number(s: &str) -> bool {
    let rest = s.strip_prefix('-').unwrap_or(s);
    is_bare_digits(rest) || is_decimal_number(rest)
}

fn is_number(s: &str) -> bool {
    !s.is_empty() && s.parse::<f64>().is_ok()
}

fn is_decimal_number(s: &str) -> bool {
    s.split_once('.')
        .is_some_and(|(a, b)| is_bare_digits(a) && is_bare_digits(b))
}

fn validate_reagents_section(cleaned: &str, issues: &mut Vec<DslValidationIssue>) {
    let mut in_reagents = false;
    let mut seen_keys = std::collections::BTreeSet::new();

    for raw in cleaned.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "REAGENTS:" {
            in_reagents = true;
            continue;
        }
        if line.starts_with("SETUP_")
            || line.starts_with("REACTION_")
            || line.starts_with("WORKUP_")
            || line.starts_with("PURIFICATION_")
            || line.starts_with("NOTES_")
        {
            in_reagents = false;
            continue;
        }
        if !in_reagents {
            continue;
        }

        let Some((raw_key, raw_val)) = line.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        if !super::parser::is_reagent_header_key(key) {
            continue;
        }
        if !seen_keys.insert(key.to_owned()) {
            push_issue(
                issues,
                "REAGENTS:",
                DslIssueSeverity::Error,
                format!("Duplicate key \"{key}\" in REAGENTS: section"),
                Some(line),
                Some("Give each reagent or solvent a unique key (e.g., R1, R2, solv1, solv2)"),
            );
        }

        let val = raw_val.trim();
        let (_name, amounts_opt) = super::parser::split_trailing_amounts(val);
        let Some(amounts) = amounts_opt else {
            continue;
        };
        let inner = amounts
            .trim()
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .unwrap_or(amounts.trim());
        for part in inner.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let is_neg = part.starts_with('-');
            let abs_part = part.strip_prefix('-').unwrap_or(part).trim();
            if let Some((num_str, unit)) = super::parser::split_num_and_rest(abs_part) {
                if let Ok(mag) = num_str.parse::<f64>() {
                    let signed = if is_neg { -mag } else { mag };
                    let is_pct = unit == "%" || unit.starts_with("% ");
                    if (is_pct && signed < 0.0) || (!is_pct && signed <= 0.0) {
                        push_issue(
                            issues,
                            "REAGENTS:",
                            DslIssueSeverity::Error,
                            format!(
                                "Non-positive quantity \"{part}\" for {key}; expected a positive value"
                            ),
                            Some(line),
                            Some("Provide positive quantities or omit optional parenthesized amounts"),
                        );
                    }
                }
            }
        }
    }
}
