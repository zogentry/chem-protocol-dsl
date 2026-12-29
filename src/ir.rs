use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const SCHEMA_VERSION: &str = "1.0.0";

pub const PROTOCOL_SECTION_ORDER: [&str; 4] = ["Setup", "Reaction", "Workup", "Purification"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReactionRole {
    Starting,
    Reagent,
    Catalyst,
    Solvent,
    Intermediate,
    Product,
}

impl ReactionRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Reagent => "reagent",
            Self::Catalyst => "catalyst",
            Self::Solvent => "solvent",
            Self::Intermediate => "intermediate",
            Self::Product => "product",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "starting" | "substrate" | "limiting" | "reactant" | "sm" => Some(Self::Starting),
            "reagent" | "base" | "oxidant" | "reductant" | "additive" => Some(Self::Reagent),
            "catalyst" | "cat" | "ligand" => Some(Self::Catalyst),
            "solvent" => Some(Self::Solvent),
            "intermediate" | "int" => Some(Self::Intermediate),
            "product" | "target" => Some(Self::Product),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Atmosphere {
    Air,
    Nitrogen,
    Argon,
    Oxygen,
    Hydrogen,
    Vacuum,
}

impl Atmosphere {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Air => "air",
            Self::Nitrogen => "nitrogen",
            Self::Argon => "argon",
            Self::Oxygen => "oxygen",
            Self::Hydrogen => "hydrogen",
            Self::Vacuum => "vacuum",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "air" | "ambient" => Some(Self::Air),
            "nitrogen" | "n2" => Some(Self::Nitrogen),
            "argon" | "ar" => Some(Self::Argon),
            "oxygen" | "o2" => Some(Self::Oxygen),
            "hydrogen" | "h2" => Some(Self::Hydrogen),
            "vacuum" | "vac" => Some(Self::Vacuum),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolSection {
    Setup,
    Reaction,
    Workup,
    Purification,
}

impl ProtocolSection {
    pub fn title(self) -> &'static str {
        match self {
            Self::Setup => "Setup",
            Self::Reaction => "Reaction",
            Self::Workup => "Workup",
            Self::Purification => "Purification",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "setup" => Some(Self::Setup),
            "reaction" => Some(Self::Reaction),
            "workup" | "work-up" => Some(Self::Workup),
            "purification" => Some(Self::Purification),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepOp {
    Charge,
    Stir,
    Heat,
    Cool,
    Quench,
    Extract,
    Wash,
    Dry,
    Filter,
    Concentrate,
    Purify,
    Isolate,
    Note,
}

impl StepOp {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Charge => "charge",
            Self::Stir => "stir",
            Self::Heat => "heat",
            Self::Cool => "cool",
            Self::Quench => "quench",
            Self::Extract => "extract",
            Self::Wash => "wash",
            Self::Dry => "dry",
            Self::Filter => "filter",
            Self::Concentrate => "concentrate",
            Self::Purify => "purify",
            Self::Isolate => "isolate",
            Self::Note => "note",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "charge" | "add" | "dissolve" | "suspend" => Some(Self::Charge),
            "stir" => Some(Self::Stir),
            "heat" | "reflux" | "warm" => Some(Self::Heat),
            "cool" => Some(Self::Cool),
            "quench" => Some(Self::Quench),
            "extract" => Some(Self::Extract),
            "wash" => Some(Self::Wash),
            "dry" => Some(Self::Dry),
            "filter" | "celite" => Some(Self::Filter),
            "concentrate" | "evaporate" | "rotovap" => Some(Self::Concentrate),
            "purify" | "chromatography" | "recrystallize" => Some(Self::Purify),
            "isolate" | "yield" => Some(Self::Isolate),
            "note" | "observe" => Some(Self::Note),
            _ => None,
        }
    }

    pub fn default_section(self) -> ProtocolSection {
        match self {
            Self::Charge => ProtocolSection::Setup,
            Self::Stir | Self::Heat | Self::Cool | Self::Note => ProtocolSection::Reaction,
            Self::Quench
            | Self::Extract
            | Self::Wash
            | Self::Dry
            | Self::Filter
            | Self::Concentrate => ProtocolSection::Workup,
            Self::Purify | Self::Isolate => ProtocolSection::Purification,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReagentSpec {
    pub id: String,
    pub name: String,
    pub role: ReactionRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cas: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mw_g_mol: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equivalents: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mol_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass_mg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_ml: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mmol: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub molarity_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density_g_ml: Option<f64>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub limiting: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ConditionSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature_c: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atmosphere: Option<Atmosphere>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solvent: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub neat: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub reflux: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub sealed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepSpec {
    pub section: ProtocolSection,
    pub op: StepOp,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solvent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature_c: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
}

/// Indexed mid-protocol or standalone observation/note anchored to its exact step position.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolNote {
    pub index: usize,
    pub step_index: usize,
    pub section: ProtocolSection,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct YieldSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isolated_mg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isolated_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purity_pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProtocolIr {
    pub schema_version: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vessel: Option<String>,
    #[serde(default)]
    pub conditions: ConditionSpec,
    #[serde(default)]
    pub reagents: Vec<ReagentSpec>,
    #[serde(default)]
    pub steps: Vec<StepSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<ProtocolNote>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isolated_yield: Option<YieldSpec>,
}

impl ProtocolIr {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            schema_version: SCHEMA_VERSION.to_string(),
            title: title.into(),
            vessel: None,
            conditions: ConditionSpec::default(),
            reagents: Vec::new(),
            steps: Vec::new(),
            notes: Vec::new(),
            isolated_yield: None,
        }
    }
}

/// Notebook-friendly plain Markdown view of a compiled protocol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolDocument {
    pub title: String,
    pub markdown: String,
}

/// Emits a JSON Schema (Draft 2020-12) suitable for structured LLM decoding (`response_format`).
pub fn protocol_ir_json_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "ProtocolIr",
        "type": "object",
        "additionalProperties": false,
        "required": ["schema_version", "title", "conditions", "reagents", "steps"],
        "properties": {
            "schema_version": { "type": "string", "const": SCHEMA_VERSION },
            "title": { "type": "string", "minLength": 1 },
            "vessel": { "type": ["string", "null"] },
            "conditions": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "temperature_c": { "type": ["number", "null"], "minimum": -273.15 },
                    "duration_min": { "type": ["number", "null"], "minimum": 0.0 },
                    "atmosphere": {
                        "type": ["string", "null"],
                        "enum": ["air", "nitrogen", "argon", "oxygen", "hydrogen", "vacuum", null]
                    },
                    "solvent": { "type": ["string", "null"] },
                    "neat": { "type": "boolean" },
                    "reflux": { "type": "boolean" },
                    "sealed": { "type": "boolean" }
                }
            },
            "reagents": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["id", "name", "role"],
                    "properties": {
                        "id": { "type": "string", "pattern": "^[A-Za-z][A-Za-z0-9_-]*$" },
                        "name": { "type": "string", "minLength": 1 },
                        "role": { "type": "string", "enum": ["starting", "reagent", "catalyst", "solvent", "intermediate", "product"] },
                        "formula": { "type": ["string", "null"] },
                        "cas": { "type": ["string", "null"], "pattern": "^[0-9]{2,7}-[0-9]{2}-[0-9]$" },
                        "mw_g_mol": { "type": ["number", "null"], "exclusiveMinimum": 0.0 },
                        "equivalents": { "type": ["number", "null"], "minimum": 0.0 },
                        "mol_pct": { "type": ["number", "null"], "minimum": 0.0, "maximum": 100.0 },
                        "mass_mg": { "type": ["number", "null"], "minimum": 0.0 },
                        "volume_ml": { "type": ["number", "null"], "minimum": 0.0 },
                        "mmol": { "type": ["number", "null"], "minimum": 0.0 },
                        "molarity_m": { "type": ["number", "null"], "exclusiveMinimum": 0.0 },
                        "density_g_ml": { "type": ["number", "null"], "exclusiveMinimum": 0.0 },
                        "limiting": { "type": "boolean" }
                    }
                }
            },
            "steps": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["section", "op"],
                    "properties": {
                        "section": { "type": "string", "enum": ["setup", "reaction", "workup", "purification"] },
                        "op": { "type": "string", "enum": ["charge", "stir", "heat", "cool", "quench", "extract", "wash", "dry", "filter", "concentrate", "purify", "isolate", "note"] },
                        "refs": { "type": "array", "items": { "type": "string" } },
                        "solvent": { "type": ["string", "null"] },
                        "temperature_c": { "type": ["number", "null"], "minimum": -273.15 },
                        "duration_min": { "type": ["number", "null"], "minimum": 0.0 },
                        "details": { "type": ["string", "null"] }
                    }
                }
            },
            "notes": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["index", "step_index", "section", "text"],
                    "properties": {
                        "index": { "type": "integer", "minimum": 0 },
                        "step_index": { "type": "integer", "minimum": 0 },
                        "section": { "type": "string", "enum": ["setup", "reaction", "workup", "purification"] },
                        "text": { "type": "string", "minLength": 1 }
                    }
                }
            },
            "isolated_yield": {
                "type": ["object", "null"],
                "additionalProperties": false,
                "properties": {
                    "product_id": { "type": ["string", "null"] },
                    "isolated_mg": { "type": ["number", "null"], "minimum": 0.0 },
                    "isolated_pct": { "type": ["number", "null"], "minimum": 0.0, "maximum": 100.0 },
                    "purity_pct": { "type": ["number", "null"], "minimum": 0.0, "maximum": 100.0 }
                }
            }
        }
    })
}
