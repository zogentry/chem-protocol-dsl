//! Deterministic Protocol DSL v5.5 structural, token, and chemistry validator.

use super::parser::{
    clean_dsl_response, compact_dsl_to_protocol_ir, is_allowed_purification_char,
    is_allowed_workup_char, is_bare_digits, is_r_ref, is_solv_ref, is_workup_token_in_purification,
    parse_dsl_with_diagnostics, parse_percent_raw_f64, DslStepTokens, ParsedPurificationStep,
    ParsedReactionStep, ParsedSetupStep, ParsedValue, ParsedWorkupStep, PurificationToken,
    ReactionModifier, ReactionToken, ReagentHeaderRow, SetupToken, WorkupOp,
};
use crate::units::{Equivalence, MassMg, MolarityM, MolesMmol, VolumeMl};
use crate::validator::{validate_protocol, ValidationCode, ValidationSeverity};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Severity of a Protocol DSL v5.5/v5.6 validation finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DslIssueSeverity {
    Error,
    Warning,
}

/// Protocol DSL v5.5/v5.6 section associated with a [`DslValidationIssue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DslIssueSection {
    Reagents,
    Setup,
    Reaction,
    Workup,
    Purification,
    Chemistry,
}

impl DslIssueSection {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Reagents => "REAGENTS:",
            Self::Setup => "SETUP_",
            Self::Reaction => "REACTION_",
            Self::Workup => "WORKUP_",
            Self::Purification => "PURIFICATION_",
            Self::Chemistry => "CHEMISTRY",
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reagents => "reagents",
            Self::Setup => "setup",
            Self::Reaction => "reaction",
            Self::Workup => "workup",
            Self::Purification => "purification",
            Self::Chemistry => "chemistry",
        }
    }
}

impl fmt::Display for DslIssueSection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Programmatic validation code parallel to [`ValidationCode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DslIssueCode {
    MissingSetup,
    MissingReaction,
    MissingWorkup,
    MissingPurification,
    MissingProduct,
    InvalidSectionFormat,
    EmptyReactionPhases,
    EmptyWorkup,
    DuplicateReagentKey,
    NonPositiveQuantity,
    UnusualMonitoringMethod,
    UnknownSetupToken,
    InvalidTokenCharacters,
    StrayDecimalNumber,
    BareNumberInReaction,
    ConcentrationInReaction,
    UndeclaredReagentReference,
    UnknownReactionToken,
    ReagentReferenceInWorkup,
    ReagentAdditionInWorkup,
    InventedWorkupToken,
    UnknownWorkupToken,
    WorkupTokenInPurification,
    UnknownPurificationToken,
    SolventBoilingPointExceeded,
    PressurizedSuperheatedMissingSafetyNote,
    PyrophoricMissingSafetyNote,
    IncompatibleHazardMissingSafetyNote,
    ToxicGasMissingSafetyNote,
    #[serde(rename = "yield_over_100")]
    YieldOver100,
    YieldOutOfRange,
    MassMmolMwMismatch,
    EquivalenceMismatch,
    NonFiniteOrNegativeQuantity,
}

/// One structural, token, or chemical validation finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DslValidationIssue {
    pub section: DslIssueSection,
    pub code: DslIssueCode,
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

impl DslValidationResult {
    #[must_use]
    pub fn has_code(&self, code: DslIssueCode) -> bool {
        self.issues.iter().any(|issue| issue.code == code)
    }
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
    let parsed_diag = parse_dsl_with_diagnostics(&cleaned);
    let parsed = &parsed_diag.dsl;

    let mut setup_steps: Vec<(&str, &ParsedSetupStep)> = Vec::new();
    let mut reaction_steps: Vec<(&str, &ParsedReactionStep)> = Vec::new();
    let mut workup_steps: Vec<(&str, &ParsedWorkupStep)> = Vec::new();
    let mut purification_steps: Vec<(&str, &ParsedPurificationStep)> = Vec::new();

    for step in &parsed.steps {
        match &step.tokens {
            DslStepTokens::Setup(s) => setup_steps.push((&step.content, s)),
            DslStepTokens::Reaction(r) => reaction_steps.push((&step.content, r)),
            DslStepTokens::Workup(w) => workup_steps.push((&step.content, w)),
            DslStepTokens::Purification(p) => purification_steps.push((&step.content, p)),
            DslStepTokens::Notes(_) => {}
        }
    }

    if setup_steps.is_empty() {
        if !options.partial {
            push_issue(
                &mut issues,
                DslIssueSection::Setup,
                DslIssueCode::MissingSetup,
                DslIssueSeverity::Error,
                "Missing SETUP_ section",
                None,
                Some("Add a SETUP_ line such as SETUP_rbf|=TLC;"),
            );
        }
    } else {
        for (raw_line, step) in &setup_steps {
            validate_setup(raw_line, step, &mut issues);
        }
    }

    if reaction_steps.is_empty() {
        if !options.partial {
            push_issue(
                &mut issues,
                DslIssueSection::Reaction,
                DslIssueCode::MissingReaction,
                DslIssueSeverity::Error,
                "Missing REACTION_ section",
                None,
                Some("Add a REACTION_ line such as REACTION_solv1+R1_roomtemp | R2_stir60;"),
            );
        }
    } else {
        for (raw_line, step) in &reaction_steps {
            validate_reaction(raw_line, step, &mut issues, options.partial);
        }
    }

    if !options.partial {
        if !options.allow_missing_workup && workup_steps.is_empty() {
            push_issue(
                &mut issues,
                DslIssueSection::Workup,
                DslIssueCode::MissingWorkup,
                DslIssueSeverity::Warning,
                "Missing WORKUP_ section",
                None,
                Some("Use WORKUP_none; if loaded directly onto a column"),
            );
        }
        if !options.allow_missing_purification && purification_steps.is_empty() {
            push_issue(
                &mut issues,
                DslIssueSection::Purification,
                DslIssueCode::MissingPurification,
                DslIssueSeverity::Warning,
                "Missing PURIFICATION_ section",
                None,
                Some("Add PURIFICATION_|product-unknown if crude"),
            );
        }
    }

    for (raw_line, step) in &workup_steps {
        validate_workup(raw_line, step, &mut issues, options.partial);
    }
    for (_raw_line, step) in &purification_steps {
        validate_purification(step, &mut issues, options.partial);
    }

    if parsed_diag.has_reagents_header {
        validate_reagents_section(&parsed_diag.reagent_rows, &mut issues);
    }
    if parsed_diag.has_reagents_header && !options.partial {
        if parsed.product.is_empty() {
            push_issue(
                &mut issues,
                DslIssueSection::Reagents,
                DslIssueCode::MissingProduct,
                DslIssueSeverity::Warning,
                "Missing PRODUCT = line in REAGENTS: section",
                None,
                Some("List PRODUCT = <target compound> first in REAGENTS:"),
            );
        }
        for (_raw_line, step) in &reaction_steps {
            check_declared_refs(step, &parsed.reagents, &parsed.intermediates, &mut issues);
        }
    }

    if options.check_chemistry && !options.partial {
        let ir = compact_dsl_to_protocol_ir(parsed);
        let chem_report = validate_protocol(&ir);
        for ci in chem_report.issues {
            let code = match ci.code {
                ValidationCode::SolventBoilingPointExceeded => {
                    DslIssueCode::SolventBoilingPointExceeded
                }
                ValidationCode::PressurizedSuperheatedMissingSafetyNote => {
                    DslIssueCode::PressurizedSuperheatedMissingSafetyNote
                }
                ValidationCode::PyrophoricMissingSafetyNote => {
                    DslIssueCode::PyrophoricMissingSafetyNote
                }
                ValidationCode::IncompatibleHazardMissingSafetyNote => {
                    DslIssueCode::IncompatibleHazardMissingSafetyNote
                }
                ValidationCode::ToxicGasMissingSafetyNote => {
                    DslIssueCode::ToxicGasMissingSafetyNote
                }
                ValidationCode::YieldOutOfRange => DslIssueCode::YieldOutOfRange,
                ValidationCode::MassMmolMwMismatch => DslIssueCode::MassMmolMwMismatch,
                ValidationCode::EquivalenceMismatch => DslIssueCode::EquivalenceMismatch,
                ValidationCode::NonFiniteOrNegativeQuantity => {
                    DslIssueCode::NonFiniteOrNegativeQuantity
                }
                _ => continue,
            };
            issues.push(DslValidationIssue {
                section: DslIssueSection::Chemistry,
                code,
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
    section: DslIssueSection,
    code: DslIssueCode,
    severity: DslIssueSeverity,
    message: impl Into<String>,
    detail: Option<&str>,
    suggestion: Option<&str>,
) {
    issues.push(DslValidationIssue {
        section,
        code,
        severity,
        message: message.into(),
        detail: detail.map(str::to_owned),
        suggestion: suggestion.map(str::to_owned),
    });
}

fn validate_setup(raw_line: &str, step: &ParsedSetupStep, issues: &mut Vec<DslValidationIssue>) {
    if !step.has_semicolon {
        push_issue(
            issues,
            DslIssueSection::Setup,
            DslIssueCode::InvalidSectionFormat,
            DslIssueSeverity::Error,
            "Invalid SETUP_ format (must end with ';')",
            Some(raw_line),
            None,
        );
        return;
    }

    if step.monitor_present {
        if let Some(mon) = &step.monitor {
            if !mon.is_standard() {
                let raw_mon = mon.as_str();
                push_issue(
                    issues,
                    DslIssueSection::Setup,
                    DslIssueCode::UnusualMonitoringMethod,
                    DslIssueSeverity::Warning,
                    format!(
                        "Monitoring method \"{raw_mon}\" is unusual. Common: TLC, LCMS, HPLC, GC."
                    ),
                    Some(raw_mon),
                    None,
                );
            }
        }
    }

    for tok in &step.tokens {
        if let SetupToken::Raw(raw_tok) = tok {
            push_issue(
                issues,
                DslIssueSection::Setup,
                DslIssueCode::UnknownSetupToken,
                DslIssueSeverity::Warning,
                format!("Setup token \"{raw_tok}\" doesn't match known patterns."),
                Some(raw_tok),
                None,
            );
        }
    }
}

fn validate_reaction(
    raw_line: &str,
    step: &ParsedReactionStep,
    issues: &mut Vec<DslValidationIssue>,
    partial: bool,
) {
    if !step.has_semicolon {
        push_issue(
            issues,
            DslIssueSection::Reaction,
            DslIssueCode::InvalidSectionFormat,
            DslIssueSeverity::Error,
            "Invalid REACTION_ format (must end with ';')",
            Some(raw_line),
            None,
        );
        return;
    }

    if !partial && step.has_empty_phases {
        push_issue(
            issues,
            DslIssueSection::Reaction,
            DslIssueCode::EmptyReactionPhases,
            DslIssueSeverity::Error,
            "REACTION_ section has no phases",
            None,
            None,
        );
        return;
    }

    for phase in &step.phases {
        for tok in &phase.tokens {
            validate_reaction_token(tok, issues);
        }
    }
}

fn validate_reaction_token(tok: &ReactionToken, issues: &mut Vec<DslValidationIssue>) {
    match tok {
        ReactionToken::InvalidChars(raw) => {
            push_issue(
                issues,
                DslIssueSection::Reaction,
                DslIssueCode::InvalidTokenCharacters,
                DslIssueSeverity::Error,
                "Invalid characters in reaction token",
                Some(raw),
                None,
            );
        }
        ReactionToken::StrayNumber {
            raw,
            base,
            is_decimal: true,
        } => {
            push_issue(
                issues,
                DslIssueSection::Reaction,
                DslIssueCode::StrayDecimalNumber,
                DslIssueSeverity::Error,
                format!(
                    "Stray decimal number \"{base}\" found. Use reagent references (R1, R2, R3, ...) instead."
                ),
                Some(raw),
                None,
            );
        }
        ReactionToken::StrayNumber {
            raw,
            base,
            is_decimal: false,
        } => {
            push_issue(
                issues,
                DslIssueSection::Reaction,
                DslIssueCode::BareNumberInReaction,
                DslIssueSeverity::Error,
                format!("Bare number \"{base}\" found. Reagents must use R# format."),
                Some(raw),
                None,
            );
        }
        ReactionToken::Concentration { raw, .. } => {
            push_issue(
                issues,
                DslIssueSection::Reaction,
                DslIssueCode::ConcentrationInReaction,
                DslIssueSeverity::Error,
                format!("Concentration token \"{raw}\" belongs in WORKUP_, not REACTION_."),
                Some(raw),
                Some("Close REACTION_; and start a WORKUP_conc; line instead"),
            );
        }
        ReactionToken::Note { .. }
        | ReactionToken::PurgeGas { .. }
        | ReactionToken::Dilute { .. }
        | ReactionToken::Treat { .. }
        | ReactionToken::Quench { .. } => {}
        ReactionToken::Monitor { raw, method } => {
            if !method.is_standard() {
                warn_unknown_reaction_token(raw, issues);
            }
        }
        ReactionToken::Photochem { raw, valid, .. }
        | ReactionToken::Electrochem { raw, valid, .. }
        | ReactionToken::Sparge { raw, valid, .. }
        | ReactionToken::TempChange { raw, valid, .. }
        | ReactionToken::ModifiersOnly { raw, valid, .. }
        | ReactionToken::Stock { raw, valid, .. } => {
            if !valid {
                warn_unknown_reaction_token(raw, issues);
            }
        }
        ReactionToken::Reflux { raw, modifiers } => {
            if !modifiers
                .iter()
                .all(ReactionModifier::is_valid_temp_or_duration)
            {
                warn_unknown_reaction_token(raw, issues);
            }
        }
        ReactionToken::ReagentRef { raw, modifiers, .. }
        | ReactionToken::IntermediateRef { raw, modifiers, .. }
        | ReactionToken::Neat { raw, modifiers }
        | ReactionToken::Crude { raw, modifiers, .. } => {
            if !modifiers.iter().all(ReactionModifier::is_valid_inline) {
                warn_unknown_reaction_token(raw, issues);
            }
        }
        ReactionToken::SolventRef {
            raw,
            modifiers,
            valid,
            ..
        } => {
            if !valid || !modifiers.iter().all(ReactionModifier::is_valid_inline) {
                warn_unknown_reaction_token(raw, issues);
            }
        }
        ReactionToken::Filter { raw, .. }
        | ReactionToken::Load { raw, .. }
        | ReactionToken::Store { raw, .. }
        | ReactionToken::NamedReagent { raw, .. }
        | ReactionToken::Raw(raw) => {
            warn_unknown_reaction_token(raw, issues);
        }
    }
}

fn warn_unknown_reaction_token(raw: &str, issues: &mut Vec<DslValidationIssue>) {
    push_issue(
        issues,
        DslIssueSection::Reaction,
        DslIssueCode::UnknownReactionToken,
        DslIssueSeverity::Warning,
        format!("Reaction token \"{raw}\" doesn't match known patterns."),
        Some(raw),
        None,
    );
}

fn validate_workup(
    raw_line: &str,
    step: &ParsedWorkupStep,
    issues: &mut Vec<DslValidationIssue>,
    partial: bool,
) {
    if !step.has_semicolon {
        push_issue(
            issues,
            DslIssueSection::Workup,
            DslIssueCode::InvalidSectionFormat,
            DslIssueSeverity::Error,
            "Invalid WORKUP_ format (must end with ';')",
            Some(raw_line),
            None,
        );
        return;
    }

    if !partial && step.tokens.is_empty() {
        push_issue(
            issues,
            DslIssueSection::Workup,
            DslIssueCode::EmptyWorkup,
            DslIssueSeverity::Warning,
            "WORKUP_ section is empty",
            None,
            Some("Use WORKUP_none; when there is no workup"),
        );
        return;
    }

    for tok in &step.tokens {
        if let WorkupOp::Raw(raw_tok) = &tok.op {
            if !raw_tok.chars().all(is_allowed_workup_char) {
                push_issue(
                    issues,
                    DslIssueSection::Workup,
                    DslIssueCode::InvalidTokenCharacters,
                    DslIssueSeverity::Error,
                    "Invalid characters in workup token",
                    Some(raw_tok),
                    None,
                );
                continue;
            }

            if is_bare_digits(raw_tok) || is_r_ref(raw_tok) {
                push_issue(
                    issues,
                    DslIssueSection::Workup,
                    DslIssueCode::ReagentReferenceInWorkup,
                    DslIssueSeverity::Error,
                    format!(
                        "Reagent reference \"{raw_tok}\" found in workup section. Use workup tokens only."
                    ),
                    Some(raw_tok),
                    None,
                );
                continue;
            }

            let trimmed_dry = raw_tok.strip_prefix('~').unwrap_or(raw_tok);
            if let Some((prefix, _)) = trimmed_dry.split_once('_') {
                if is_r_ref(prefix) || is_solv_ref(prefix) {
                    push_issue(
                        issues,
                        DslIssueSection::Workup,
                        DslIssueCode::ReagentAdditionInWorkup,
                        DslIssueSeverity::Error,
                        format!(
                            "Reagent addition \"{raw_tok}\" found in workup section. Move to REACTION_."
                        ),
                        Some(raw_tok),
                        None,
                    );
                    continue;
                }
            }

            if ["dil-", "add-", "heat-", "stir-", "mix-", "pour-"]
                .iter()
                .any(|bad| raw_tok.starts_with(bad))
            {
                push_issue(
                    issues,
                    DslIssueSection::Workup,
                    DslIssueCode::InventedWorkupToken,
                    DslIssueSeverity::Error,
                    format!("Invented workup token \"{raw_tok}\". Use valid tokens."),
                    Some(raw_tok),
                    Some("Use dilute-X, quench-X, extract-X, wash-X, dry-X, filter, or conc"),
                );
                continue;
            }

            if !partial {
                push_issue(
                    issues,
                    DslIssueSection::Workup,
                    DslIssueCode::UnknownWorkupToken,
                    DslIssueSeverity::Warning,
                    format!("Workup token \"{raw_tok}\" doesn't match known patterns."),
                    Some(raw_tok),
                    None,
                );
            }
        }
    }
}

fn validate_purification(
    step: &ParsedPurificationStep,
    issues: &mut Vec<DslValidationIssue>,
    partial: bool,
) {
    for tok in &step.tokens {
        match tok {
            PurificationToken::Yield(pv) => {
                if let Some(val) = parse_percent_raw_f64(&pv.raw) {
                    if val > 100.0 {
                        push_issue(
                            issues,
                            DslIssueSection::Purification,
                            DslIssueCode::YieldOver100,
                            DslIssueSeverity::Error,
                            format!("Isolated yield \"{}\" exceeds 100%.", pv.raw),
                            Some(&pv.raw),
                            Some("Verify isolated mass and theoretical yield (must be > 0% and <= 100%)"),
                        );
                    } else if val <= 0.0 {
                        push_issue(
                            issues,
                            DslIssueSection::Purification,
                            DslIssueCode::NonPositiveQuantity,
                            DslIssueSeverity::Error,
                            format!(
                                "Non-positive isolated yield \"{}\"; expected a positive percentage (<= 100%).",
                                pv.raw
                            ),
                            Some(&pv.raw),
                            Some("Provide a positive isolated yield percentage (<= 100%) or omit yield-X%"),
                        );
                    }
                }
            }
            PurificationToken::Raw(raw_tok) => {
                if !raw_tok.chars().all(is_allowed_purification_char) {
                    push_issue(
                        issues,
                        DslIssueSection::Purification,
                        DslIssueCode::InvalidTokenCharacters,
                        DslIssueSeverity::Error,
                        "Invalid characters in purification token",
                        Some(raw_tok),
                        None,
                    );
                    continue;
                }

                if is_workup_token_in_purification(raw_tok) {
                    push_issue(
                        issues,
                        DslIssueSection::Purification,
                        DslIssueCode::WorkupTokenInPurification,
                        DslIssueSeverity::Error,
                        format!(
                            "Workup token \"{raw_tok}\" found in purification. Move to WORKUP_."
                        ),
                        Some(raw_tok),
                        None,
                    );
                    continue;
                }

                if !partial {
                    push_issue(
                        issues,
                        DslIssueSection::Purification,
                        DslIssueCode::UnknownPurificationToken,
                        DslIssueSeverity::Warning,
                        format!("Purification token \"{raw_tok}\" doesn't match known patterns."),
                        Some(raw_tok),
                        None,
                    );
                }
            }
            _ => {}
        }
    }
}

fn check_declared_refs(
    step: &ParsedReactionStep,
    declared: &BTreeMap<String, super::parser::ParsedReagentEntry>,
    intermediates: &BTreeMap<String, super::parser::ParsedReagentEntry>,
    issues: &mut Vec<DslValidationIssue>,
) {
    for phase in &step.phases {
        for tok in &phase.tokens {
            let candidate = match tok {
                ReactionToken::ReagentRef { reagent_ref, .. } => Some(reagent_ref.as_str()),
                ReactionToken::IntermediateRef {
                    intermediate_ref, ..
                } => Some(intermediate_ref.as_str()),
                ReactionToken::Stock { reagent_ref, .. } => reagent_ref.as_deref(),
                _ => None,
            };
            if let Some(cand) = candidate {
                if !declared.contains_key(cand) && !intermediates.contains_key(cand) {
                    push_issue(
                        issues,
                        DslIssueSection::Reaction,
                        DslIssueCode::UndeclaredReagentReference,
                        DslIssueSeverity::Error,
                        format!("Undeclared reagent reference \"{cand}\" used in REACTION_."),
                        Some(cand),
                        Some("Declare every R# or INTERMEDIATE used in REACTION_ inside REAGENTS:"),
                    );
                }
            }
        }
    }
}

fn validate_reagents_section(rows: &[ReagentHeaderRow], issues: &mut Vec<DslValidationIssue>) {
    let mut seen_keys = BTreeSet::new();

    for row in rows {
        if !seen_keys.insert(row.key.clone()) {
            push_issue(
                issues,
                DslIssueSection::Reagents,
                DslIssueCode::DuplicateReagentKey,
                DslIssueSeverity::Error,
                format!("Duplicate key \"{}\" in REAGENTS: section", row.key),
                Some(&row.raw_line),
                Some("Give each reagent or solvent a unique key (e.g., R1, R2, solv1, solv2)"),
            );
        }

        if let Some(prod_yield) = &row.product_yield {
            if let Some(val) = parse_percent_raw_f64(&prod_yield.raw) {
                if val > 100.0 {
                    push_issue(
                        issues,
                        DslIssueSection::Reagents,
                        DslIssueCode::YieldOver100,
                        DslIssueSeverity::Error,
                        format!(
                            "Isolated yield \"{}\" for {} exceeds 100%.",
                            prod_yield.raw, row.key
                        ),
                        Some(&row.raw_line),
                        Some("Verify isolated mass and theoretical yield (must be <= 100%)"),
                    );
                }
            }
        }

        if let Some(entry) = &row.entry {
            check_parsed_positive(&entry.amount, MassMg::get, &row.key, &row.raw_line, issues);
            check_parsed_positive(
                &entry.volume,
                VolumeMl::get,
                &row.key,
                &row.raw_line,
                issues,
            );
            check_parsed_positive(&entry.mmol, MolesMmol::get, &row.key, &row.raw_line, issues);
            check_parsed_positive(
                &entry.equiv,
                Equivalence::get,
                &row.key,
                &row.raw_line,
                issues,
            );
            check_parsed_positive(
                &entry.concentration,
                MolarityM::get,
                &row.key,
                &row.raw_line,
                issues,
            );
            if let Some(yld) = &entry.yield_pct {
                if let Some(val) = parse_percent_raw_f64(&yld.raw) {
                    if val > 100.0 {
                        push_issue(
                            issues,
                            DslIssueSection::Reagents,
                            DslIssueCode::YieldOver100,
                            DslIssueSeverity::Error,
                            format!(
                                "Isolated yield \"{}\" for {} exceeds 100%.",
                                yld.raw, row.key
                            ),
                            Some(&row.raw_line),
                            Some("Verify isolated yield percentage (must be <= 100%)"),
                        );
                    }
                }
            }
        }

        for bad in &row.extra_non_positive {
            push_issue(
                issues,
                DslIssueSection::Reagents,
                DslIssueCode::NonPositiveQuantity,
                DslIssueSeverity::Error,
                format!(
                    "Non-positive quantity \"{bad}\" for {}; expected a positive value",
                    row.key
                ),
                Some(&row.raw_line),
                Some("Provide positive quantities or omit optional parenthesized amounts"),
            );
        }
    }
}

fn check_parsed_positive<T: Copy>(
    slot: &Option<ParsedValue<T>>,
    extract: fn(T) -> f64,
    key: &str,
    raw_line: &str,
    issues: &mut Vec<DslValidationIssue>,
) {
    if let Some(pv) = slot {
        let is_invalid = match pv.value {
            None => true,
            Some(v) => extract(v) <= 0.0,
        };
        if is_invalid {
            push_issue(
                issues,
                DslIssueSection::Reagents,
                DslIssueCode::NonPositiveQuantity,
                DslIssueSeverity::Error,
                format!(
                    "Non-positive quantity \"{}\" for {key}; expected a positive value",
                    pv.raw
                ),
                Some(raw_line),
                Some("Provide positive quantities or omit optional parenthesized amounts"),
            );
        }
    }
}
