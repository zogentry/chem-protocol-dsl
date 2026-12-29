//! Authentic **Protocol DSL v5.5** engine ported cleanly to pure Rust:
//! - Verbatim v5.5 LLM system prompt + validator self-correction prompt (`prompts`)
//! - Chemistry terminology & formatting tables (`phrases`)
//! - Full v5.5 parser + `ProtocolIr` bridge (`parser`)
//! - Structural, token, and chemistry validator (`validator`)
//! - Thesis/SI-calibrated v3.4 prose compiler (`decoder`)
//! - Transport-agnostic encoder + self-correction loop (`encoder`)

pub mod decoder;
pub mod encoder;
pub mod parser;
pub mod phrases;
pub mod prompts;
pub mod validator;

pub use decoder::{
    decode_dsl, decode_dsl_with_table, rehydrate_prose, DecoderOptions, ReagentTableEntry,
};
pub use encoder::{
    auto_format_protocol, build_user_prompt, encode_protocol, extract_reagents, quick_validate,
    AutoFormatResult, EncoderOptions, EncoderResult, LlmRequest, DEFAULT_MODEL,
    MAX_CORRECTION_ATTEMPTS, MIN_PROTOCOL_CHARS,
};
pub use parser::{
    clean_dsl_response, compact_dsl_to_protocol_ir, is_compact_dsl, parse_amounts_from_header,
    parse_dsl, parse_duration_spec, parse_purification, parse_reaction_steps, parse_setup,
    parse_stock_bracket, parse_workup_steps, AzeotropeSpec, ConcentrateSpec, CondenserKind,
    DistillSpec, DslStep, DslStepKind, DslStepTokens, DurationSpec, ElectrolysisMode, LightSpec,
    MonitorMethod, ParsedDsl, ParsedNotesStep, ParsedPurificationStep, ParsedReactionStep,
    ParsedReagentEntry, ParsedSetupStep, ParsedValue, ParsedWorkupStep, PurificationInfo,
    PurificationLoading, PurificationMethod, PurificationToken, ReactionDelivery, ReactionModifier,
    ReactionPhase, ReactionTemp, ReactionToken, SetupAtmosphere, SetupEquipment, SetupInfo,
    SetupPressure, SetupToken, SonicateSpec, StockBracketSpec, VesselSize, VesselSpec, WorkupOp,
    WorkupToken,
};
pub use phrases::{
    apply_subscripts, capitalize, format_minutes, format_solvent_name, format_temperature,
    format_vessel_size, format_volume_token, indefinite_article, is_known_insoluble,
    is_known_stock_reagent, lookup_atmosphere, lookup_drying_agent, lookup_product_form,
    lookup_quench_reagent, lookup_vessel_phrase, normalize_reagent_name, number_to_word,
    serialize_list,
};
pub use prompts::{
    build_correction_prompt, CORRECTION_PROMPT, DSL_SYSTEM_PROMPT_V55, DSL_SYSTEM_PROMPT_V56,
};
pub use validator::{
    format_issues, validate_dsl, validate_dsl_with_chemistry, validate_partial_dsl, DslIssueCode,
    DslIssueSection, DslIssueSeverity, DslValidationIssue, DslValidationResult, ValidatorOptions,
};
