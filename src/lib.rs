#![deny(clippy::all)]
#![forbid(unsafe_code)]

//! Typed intermediate representation (`ProtocolIr`), canonical `.dsl` encoder/decoder,
//! free-form procedure parser, deterministic chemistry validator ("semantic Zod"),
//! and offline evaluation harness for synthetic chemistry experimental procedures.

pub mod catalog;
pub mod dsl;
pub mod eval;
pub mod ir;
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
    protocol_ir_json_schema, Atmosphere, ConditionSpec, ProtocolDocument, ProtocolIr,
    ProtocolSection, ReactionRole, ReagentSpec, StepOp, StepSpec, YieldSpec,
    PROTOCOL_SECTION_ORDER, SCHEMA_VERSION,
};
pub use si::render_si_prose;
pub use units::{
    ConversionError, DensityGPerMl, Equivalence, MassMg, MolarMassGPerMol, MolarityM, MolesMmol,
    Percent, Quantity, TemperatureC, VolumeMl,
};
pub use validator::{
    format_llm_feedback, validate_protocol, ValidationCode, ValidationIssue, ValidationReport,
    ValidationSeverity,
};
