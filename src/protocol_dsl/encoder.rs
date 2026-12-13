//! High-level Protocol DSL v5.5 encoder and auto-format pipeline.
//!
//! This module stays transport-agnostic (`F: FnMut(&LlmRequest) -> Result<String, String>`)
//! so offline unit tests, CLI harnesses, and edge/browser callers can inject any LLM
//! transport without pulling HTTP or async runtimes into the core crate.

use super::decoder::{decode_dsl_with_table, rehydrate_prose, DecoderOptions, ReagentTableEntry};
use super::parser::clean_dsl_response;
use super::prompts::{build_correction_prompt, DSL_SYSTEM_PROMPT_V55};
use super::validator::{
    format_issues, validate_dsl, DslIssueSeverity, DslValidationIssue, DslValidationResult,
    ValidatorOptions,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Maximum validator self-correction retries after initial LLM encoding.
pub const MAX_CORRECTION_ATTEMPTS: usize = 2;

/// Default model used by [`encode_protocol`] and [`auto_format_protocol`].
pub const DEFAULT_MODEL: &str = "grok-4.20-0309-non-reasoning";

/// Minimum natural-language bench-note length accepted by [`encode_protocol`].
pub const MIN_PROTOCOL_CHARS: usize = 20;

fn default_true() -> bool {
    true
}

/// Transport-agnostic LLM chat request constructed by [`encode_protocol`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmRequest {
    pub model: String,
    pub system: String,
    pub user: String,
    pub temperature: f32,
    pub max_tokens: u32,
}

/// Configuration options for [`encode_protocol`] and [`auto_format_protocol`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EncoderOptions {
    #[serde(default)]
    pub table_data: Vec<ReagentTableEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default)]
    pub skip_correction: bool,
    /// Run deterministic stoichiometry/BP/yield checks alongside structural & token validation.
    #[serde(default)]
    pub check_chemistry: bool,
    /// Allow omitted `WORKUP_` sections during draft encoding (matches `DslEncoder.service.ts`).
    #[serde(default = "default_true")]
    pub allow_missing_workup: bool,
    /// Allow omitted `PURIFICATION_` sections during draft encoding (matches `DslEncoder.service.ts`).
    #[serde(default = "default_true")]
    pub allow_missing_purification: bool,
    #[serde(default)]
    pub decoder_options: DecoderOptions,
}

impl Default for EncoderOptions {
    fn default() -> Self {
        Self {
            table_data: Vec::new(),
            model: None,
            skip_correction: false,
            check_chemistry: false,
            allow_missing_workup: true,
            allow_missing_purification: true,
            decoder_options: DecoderOptions::default(),
        }
    }
}

/// Output returned by [`encode_protocol`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncoderResult {
    pub dsl: String,
    pub validation: DslValidationResult,
    pub reagents: BTreeMap<String, String>,
    pub model: String,
    pub correction_attempts: usize,
    pub first_pass_clean: bool,
    pub first_pass_issues: Vec<DslValidationIssue>,
}

/// Output returned by [`auto_format_protocol`] (encode -> validate/correct -> decode -> rehydrate).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoFormatResult {
    pub dsl: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decoded_protocol: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decode_error: Option<String>,
    pub validation: DslValidationResult,
    pub reagents: BTreeMap<String, String>,
    pub model: String,
    pub correction_attempts: usize,
    pub first_pass_clean: bool,
    pub first_pass_issues: Vec<DslValidationIssue>,
}

/// Extract numbered reagent keys (`1`, `2`, ...) from table data and heuristically
/// detect `solv1` from free-form protocol text (`DslEncoder.service.ts`).
///
/// Returns `(mapping, formatted)` where `formatted` preserves numerical row order followed by `solv1`.
#[must_use]
pub fn extract_reagents(
    table_data: &[ReagentTableEntry],
    protocol_text: &str,
) -> (BTreeMap<String, String>, String) {
    let mut mapping = BTreeMap::new();
    let mut ordered_pairs: Vec<(String, String)> = Vec::new();
    let mut index = 1usize;

    for compound in table_data {
        let name = compound.name.trim();
        if !name.is_empty() {
            let key = index.to_string();
            mapping.insert(key.clone(), name.to_owned());
            ordered_pairs.push((key, name.to_owned()));
            index += 1;
        }
    }

    let solv1 = extract_primary_solvent(protocol_text).unwrap_or_else(|| "solvent".to_owned());
    mapping.insert("solv1".to_owned(), solv1.clone());
    ordered_pairs.push(("solv1".to_owned(), solv1));

    let formatted = ordered_pairs
        .into_iter()
        .map(|(k, v)| format!("{k} = {v}"))
        .collect::<Vec<_>>()
        .join(", ");

    (mapping, formatted)
}

/// Format the initial user prompt passed to the Protocol DSL v5.5 encoder LLM.
#[must_use]
pub fn build_user_prompt(reagents_formatted: &str, protocol_text: &str) -> String {
    format!(
        "Reagents: {reagents_formatted}\nProtocol: {}",
        protocol_text.trim()
    )
}

/// Run the full Protocol DSL v5.5 encode + validate + self-correction loop.
pub fn encode_protocol<F>(
    protocol_text: &str,
    options: &EncoderOptions,
    mut llm_generate: F,
) -> Result<EncoderResult, String>
where
    F: FnMut(&LlmRequest) -> Result<String, String>,
{
    let trimmed = protocol_text.trim();
    if trimmed.chars().count() < MIN_PROTOCOL_CHARS {
        return Err(format!(
            "Protocol text is too short (minimum {MIN_PROTOCOL_CHARS} characters)"
        ));
    }

    let (reagents, formatted) = extract_reagents(&options.table_data, trimmed);
    let user_prompt = build_user_prompt(&formatted, trimmed);
    let model = options
        .model
        .clone()
        .unwrap_or_else(|| DEFAULT_MODEL.to_owned());

    let initial_req = LlmRequest {
        model: model.clone(),
        system: DSL_SYSTEM_PROMPT_V55.to_owned(),
        user: user_prompt,
        temperature: 0.0,
        max_tokens: 4096,
    };

    let initial_raw = llm_generate(&initial_req).map_err(|e| format!("LLM call failed: {e}"))?;
    let mut dsl = clean_dsl_response(&initial_raw);

    let val_opts = ValidatorOptions {
        allow_missing_workup: options.allow_missing_workup,
        allow_missing_purification: options.allow_missing_purification,
        partial: false,
        check_chemistry: options.check_chemistry,
    };

    let mut validation =
        validate_dsl(&dsl, val_opts).map_err(|e| format!("Validation failed: {e}"))?;
    let first_pass_issues = validation.issues.clone();
    let first_pass_clean = first_pass_issues.is_empty();

    let count_errors = |issues: &[DslValidationIssue]| -> usize {
        issues
            .iter()
            .filter(|issue| issue.severity == DslIssueSeverity::Error)
            .count()
    };

    let mut correction_attempts = 0usize;
    let mut previous_error_count = count_errors(&validation.issues);

    while !options.skip_correction
        && !validation.issues.is_empty()
        && correction_attempts < MAX_CORRECTION_ATTEMPTS
    {
        correction_attempts += 1;
        let issue_text = format_issues(&validation.issues);
        let correction_prompt = build_correction_prompt(trimmed, &dsl, &issue_text);

        let correction_req = LlmRequest {
            model: model.clone(),
            system: DSL_SYSTEM_PROMPT_V55.to_owned(),
            user: correction_prompt,
            temperature: 0.0,
            max_tokens: 4096,
        };

        let Ok(corr_raw) = llm_generate(&correction_req) else {
            break;
        };

        dsl = clean_dsl_response(&corr_raw);

        let Ok(next_validation) = validate_dsl(&dsl, val_opts) else {
            break;
        };
        validation = next_validation;

        let current_error_count = count_errors(&validation.issues);
        if current_error_count >= previous_error_count {
            break;
        }
        previous_error_count = current_error_count;
    }

    Ok(EncoderResult {
        dsl,
        validation,
        reagents,
        model,
        correction_attempts,
        first_pass_clean,
        first_pass_issues,
    })
}

/// Run the full edge-function equivalent pipeline:
/// [`encode_protocol`] -> [`decode_dsl_with_table`] -> [`rehydrate_prose`].
pub fn auto_format_protocol<F>(
    protocol_text: &str,
    options: &EncoderOptions,
    llm_generate: F,
) -> Result<AutoFormatResult, String>
where
    F: FnMut(&LlmRequest) -> Result<String, String>,
{
    let encoded = encode_protocol(protocol_text, options, llm_generate)?;
    let (decoded_protocol, decode_error) =
        match decode_dsl_with_table(&encoded.dsl, &options.table_data, &options.decoder_options) {
            Ok(prose) => (Some(rehydrate_prose(&prose, &options.table_data)), None),
            Err(err) => (None, Some(err)),
        };

    Ok(AutoFormatResult {
        dsl: encoded.dsl,
        decoded_protocol,
        decode_error,
        validation: encoded.validation,
        reagents: encoded.reagents,
        model: encoded.model,
        correction_attempts: encoded.correction_attempts,
        first_pass_clean: encoded.first_pass_clean,
        first_pass_issues: encoded.first_pass_issues,
    })
}

/// Convenience wrapper matching `quickValidate` from `DslEncoder.service.ts`.
pub fn quick_validate(dsl: &str) -> Result<DslValidationResult, String> {
    validate_dsl(dsl, ValidatorOptions::default())
}

// ============================================================================
// SOLVENT DETECTION (1:1 WITH DslEncoder.service.ts)
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct WordToken<'a> {
    text: &'a str,
    start: usize,
    end: usize,
}

fn tokenize_words(input: &str) -> Vec<WordToken<'_>> {
    let mut tokens = Vec::new();
    let mut word_start: Option<usize> = None;

    for (idx, ch) in input.char_indices() {
        if ch.is_ascii_alphanumeric() {
            if word_start.is_none() {
                word_start = Some(idx);
            }
        } else if let Some(start) = word_start.take() {
            tokens.push(WordToken {
                text: &input[start..idx],
                start,
                end: idx,
            });
        }
    }
    if let Some(start) = word_start {
        tokens.push(WordToken {
            text: &input[start..],
            start,
            end: input.len(),
        });
    }
    tokens
}

fn is_pattern1_solvent(tok: &str) -> bool {
    matches!(
        tok.to_ascii_lowercase().as_str(),
        "thf"
            | "dcm"
            | "dmf"
            | "dmso"
            | "mecn"
            | "acetonitrile"
            | "dichloromethane"
            | "toluene"
            | "benzene"
            | "methanol"
            | "ethanol"
            | "water"
            | "et2o"
            | "ether"
            | "etoac"
            | "hexane"
            | "hexanes"
            | "pentane"
            | "chloroform"
            | "dioxane"
    )
}

fn is_pattern2_solvent(tok: &str) -> bool {
    matches!(
        tok.to_ascii_lowercase().as_str(),
        "thf" | "dcm" | "dmf" | "dmso" | "mecn"
    )
}

fn is_pattern3_solvent(tok: &str) -> bool {
    matches!(
        tok.to_ascii_lowercase().as_str(),
        "thf" | "dcm" | "dmf" | "dmso" | "mecn" | "toluene" | "methanol" | "ethanol"
    )
}

fn only_ascii_whitespace_between(text: &str, from: usize, to: usize) -> bool {
    from <= to && text[from..to].bytes().all(|b| b.is_ascii_whitespace())
}

fn extract_primary_solvent(protocol_text: &str) -> Option<String> {
    let tokens = tokenize_words(protocol_text);
    if tokens.is_empty() {
        return None;
    }

    // Pattern 1: /(?:in|with)\s+(?:anhydrous\s+)?(THF|DCM|...|dioxane)\b/i
    for i in 0..tokens.len() {
        let prep = tokens[i].text.to_ascii_lowercase();
        if prep != "in" && prep != "with" {
            continue;
        }
        let Some(next1) = tokens.get(i + 1) else {
            continue;
        };
        if !only_ascii_whitespace_between(protocol_text, tokens[i].end, next1.start) {
            continue;
        }
        if next1.text.eq_ignore_ascii_case("anhydrous") {
            if let Some(next2) = tokens.get(i + 2) {
                if only_ascii_whitespace_between(protocol_text, next1.end, next2.start)
                    && is_pattern1_solvent(next2.text)
                {
                    return Some(next2.text.to_owned());
                }
            }
        } else if is_pattern1_solvent(next1.text) {
            return Some(next1.text.to_owned());
        }
    }

    // Pattern 2: /(?:anhydrous\s+)?(THF|DCM|DMF|DMSO|MeCN)\s*\(\d/i
    for tok in &tokens {
        if is_pattern2_solvent(tok.text) {
            let after = protocol_text[tok.end..].trim_start();
            if let Some(rest) = after.strip_prefix('(') {
                if rest.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
                    return Some(tok.text.to_owned());
                }
            }
        }
    }

    // Pattern 3: /dissolved\s+in\s+(?:anhydrous\s+)?(THF|DCM|DMF|DMSO|MeCN|toluene|methanol|ethanol)\b/i
    for i in 0..tokens.len() {
        if !tokens[i].text.eq_ignore_ascii_case("dissolved") {
            continue;
        }
        let Some(in_tok) = tokens.get(i + 1) else {
            continue;
        };
        if !only_ascii_whitespace_between(protocol_text, tokens[i].end, in_tok.start)
            || !in_tok.text.eq_ignore_ascii_case("in")
        {
            continue;
        }
        let Some(next1) = tokens.get(i + 2) else {
            continue;
        };
        if !only_ascii_whitespace_between(protocol_text, in_tok.end, next1.start) {
            continue;
        }
        if next1.text.eq_ignore_ascii_case("anhydrous") {
            if let Some(next2) = tokens.get(i + 3) {
                if only_ascii_whitespace_between(protocol_text, next1.end, next2.start)
                    && is_pattern3_solvent(next2.text)
                {
                    return Some(next2.text.to_owned());
                }
            }
        } else if is_pattern3_solvent(next1.text) {
            return Some(next1.text.to_owned());
        }
    }

    None
}
