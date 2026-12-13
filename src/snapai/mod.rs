//! Authentic **SnapAI DSL v5.5** engine ported faithfully to pure Rust:
//! - Verbatim v5.5 LLM system prompt + validator self-correction prompt (`prompts`)
//! - Chemistry terminology & formatting tables (`phrases`)
//! - Full v5.5 parser + `ProtocolIr` bridge (`parser`)
//! - Structural, token, and chemistry validator (`validator`)
//! - Thesis/SI-calibrated v3.4 prose compiler (`decoder`)

pub mod decoder;
pub mod parser;
pub mod phrases;
pub mod prompts;
pub mod validator;

pub use decoder::{
    decode_dsl, decode_dsl_with_table, rehydrate_prose, DecoderOptions, ReagentTableEntry,
};
pub use parser::{
    clean_dsl_response, is_snapai_dsl, parse_amounts_from_header, parse_dsl, parse_purification,
    parse_reaction_steps, parse_setup, parse_workup_steps, snapai_to_protocol_ir, DslStep,
    DslStepKind, ParsedDsl, ParsedReagentEntry, PurificationInfo, SetupInfo,
};
pub use phrases::{
    apply_subscripts, capitalize, format_minutes, format_solvent_name, format_temperature,
    format_vessel_size, format_volume_token, is_known_insoluble, is_known_stock_reagent,
    lookup_atmosphere, lookup_drying_agent, lookup_product_form, lookup_quench_reagent,
    lookup_vessel_phrase, normalize_reagent_name, number_to_word, serialize_list,
};
pub use prompts::{build_correction_prompt, CORRECTION_PROMPT, DSL_SYSTEM_PROMPT_V55};
pub use validator::{
    format_issues, validate_dsl, validate_dsl_with_chemistry, validate_partial_dsl,
    DslIssueSeverity, DslValidationIssue, DslValidationResult, ValidatorOptions,
};
