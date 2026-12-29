#![deny(clippy::all)]
#![forbid(unsafe_code)]

//! Typed intermediate representation (`ProtocolIr`), canonical `.dsl` encoder/decoder,
//! free-form procedure parser, deterministic chemistry validator ("semantic Zod"),
//! and offline evaluation harness for synthetic chemistry experimental procedures.

pub mod catalog;
pub mod dsl;
pub mod eval;
pub mod ir;
pub mod protocol_dsl;
pub mod si;
pub mod units;
pub mod validator;

pub use catalog::{
    lookup_solvent_bp_c, parse_formula_mw, validate_cas_checksum, SolventEntry, SOLVENT_CATALOG,
};
pub use dsl::{
    decode_freeform, encode_dsl, parse_dsl, render_markdown, validate_canonical_roundtrip,
    DslParseError,
};
pub use eval::{
    evaluate_offline_corpus, render_eval_markdown, EvalCaseResult, EvalModeSummary, EvalReport,
};
pub use ir::{
    protocol_ir_json_schema, Atmosphere, ConditionSpec, ProtocolDocument, ProtocolIr, ProtocolNote,
    ProtocolSection, ReactionRole, ReagentSpec, StepOp, StepSpec, YieldSpec,
    PROTOCOL_SECTION_ORDER, SCHEMA_VERSION,
};
pub use protocol_dsl::{
    auto_format_protocol, build_correction_prompt, build_user_prompt, clean_dsl_response,
    compact_dsl_to_protocol_ir, decode_dsl, decode_dsl_with_table, encode_protocol,
    extract_reagents, format_issues, is_compact_dsl, parse_dsl as parse_compact_dsl,
    quick_validate, rehydrate_prose, validate_dsl as validate_compact_dsl,
    validate_dsl_with_chemistry, validate_partial_dsl, AutoFormatResult, AzeotropeSpec,
    ConcentrateSpec, CondenserKind, DecoderOptions, DistillSpec, DslIssueCode, DslIssueSection,
    DslIssueSeverity, DslStep, DslStepKind, DslStepTokens, DslValidationIssue, DslValidationResult,
    DurationSpec, ElectrolysisMode, EncoderOptions, EncoderResult, LightSpec, LlmRequest,
    MonitorMethod, ParsedDsl, ParsedNotesStep, ParsedReagentEntry, ParsedValue, PurificationInfo,
    PurificationLoading, PurificationMethod, PurificationToken, ReactionDelivery, ReactionModifier,
    ReactionPhase, ReactionTemp, ReactionToken, ReagentTableEntry, SetupAtmosphere, SetupEquipment,
    SetupInfo, SetupPressure, SetupToken, SonicateSpec, ValidatorOptions, VesselSize, VesselSpec,
    WorkupOp, WorkupToken, CORRECTION_PROMPT, DEFAULT_MODEL, DSL_SYSTEM_PROMPT_V55,
    DSL_SYSTEM_PROMPT_V56, MAX_CORRECTION_ATTEMPTS, MIN_PROTOCOL_CHARS,
};
pub use si::render_si_prose;
pub use units::{
    ConversionError, DensityGPerMl, Equivalence, MassMg, MolarMassGPerMol, MolarityM, MolesMmol,
    Percent, Pressure, PressureUnit, Quantity, TemperatureC, VolumeMl,
};
pub use validator::{
    format_llm_feedback, validate_protocol, ValidationCode, ValidationIssue, ValidationReport,
    ValidationSeverity,
};
