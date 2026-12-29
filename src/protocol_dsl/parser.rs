//! Protocol DSL v5.5 parser (`REAGENTS:`, `SETUP_`, `REACTION_`, `WORKUP_`, `PURIFICATION_`)
//! plus typed bridge to [`crate::ir::ProtocolIr`] for deterministic stoichiometry and
//! boiling-point verification.

use super::phrases::{
    format_minutes, format_solvent_name, format_temperature, format_volume_token,
    lookup_atmosphere, lookup_vessel_phrase,
};
use crate::ir::{
    Atmosphere, ConditionSpec, ProtocolIr, ProtocolNote, ProtocolSection, ReactionRole,
    ReagentSpec, StepOp, StepSpec, YieldSpec, SCHEMA_VERSION,
};
use crate::units::{
    format_compact_f64, Equivalence, MassMg, MolarityM, MolesMmol, Percent, Pressure, PressureUnit,
    TemperatureC, VolumeMl,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

fn is_false(b: &bool) -> bool {
    !*b
}

/// Preserves a raw DSL numeric/unit token alongside its typed physical value (when valid).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedValue<T> {
    pub raw: String,
    #[serde(default = "default_none", skip_serializing_if = "Option::is_none")]
    pub value: Option<T>,
}

fn default_none<T>() -> Option<T> {
    None
}

impl<T> Default for ParsedValue<T> {
    fn default() -> Self {
        Self {
            raw: String::new(),
            value: None,
        }
    }
}

impl<T> ParsedValue<T> {
    #[must_use]
    pub fn new(raw: impl Into<String>, value: Option<T>) -> Self {
        Self {
            raw: raw.into(),
            value,
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.raw
    }
}

impl<T: Copy> ParsedValue<T> {
    #[must_use]
    pub fn get(&self) -> Option<T> {
        self.value
    }
}

/// Parsed reagent or solvent header line, e.g.
/// `R1 = benzaldehyde (1.0 g, 10.0 mmol, 1.00 equiv)` or `solv1 = THF (50 mL, 0.2 M)`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ParsedReagentEntry {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<ParsedValue<MassMg>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<ParsedValue<VolumeMl>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mmol: Option<ParsedValue<MolesMmol>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equiv: Option<ParsedValue<Equivalence>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concentration: Option<ParsedValue<MolarityM>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mol_pct: Option<ParsedValue<Percent>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yield_pct: Option<ParsedValue<Percent>>,
}

/// Section discriminator for ordered multi-step Protocol DSL lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DslStepKind {
    Setup,
    Reaction,
    Workup,
    Purification,
    Notes,
}

/// Complete single-parsed standalone `NOTES_...;` line.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ParsedNotesStep {
    pub has_semicolon: bool,
    pub notes: Vec<String>,
}

/// Single-parsed typed tokens for a [`DslStep`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum DslStepTokens {
    Setup(ParsedSetupStep),
    Reaction(ParsedReactionStep),
    Workup(ParsedWorkupStep),
    Purification(ParsedPurificationStep),
    Notes(ParsedNotesStep),
}

/// One ordered DSL section line (supports multi-step / telescoped protocols).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DslStep {
    pub kind: DslStepKind,
    pub content: String,
    pub tokens: DslStepTokens,
}

/// Complete parsed Protocol DSL v5.5/v5.6 document.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ParsedDsl {
    pub reagents: BTreeMap<String, ParsedReagentEntry>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub intermediates: BTreeMap<String, ParsedReagentEntry>,
    pub product: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product_amount: Option<ParsedValue<MassMg>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product_yield: Option<ParsedValue<Percent>>,
    pub steps: Vec<DslStep>,
}

/// Closed-set atmosphere gas reusing [`Atmosphere`] plus fallback for DSL-only gases (`O3`, `CO`, custom).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupAtmosphere {
    Standard(Atmosphere),
    Other(String),
}

impl SetupAtmosphere {
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        match Atmosphere::parse(trimmed) {
            Some(atm) => Self::Standard(atm),
            None => Self::Other(trimmed.to_owned()),
        }
    }

    #[must_use]
    pub fn to_ir_atmosphere(&self) -> Atmosphere {
        match self {
            Self::Standard(atm) => *atm,
            Self::Other(_) => Atmosphere::Air,
        }
    }

    #[must_use]
    pub fn format_prose(&self) -> String {
        match self {
            Self::Standard(Atmosphere::Nitrogen) => "N\u{2082}".to_owned(),
            Self::Standard(Atmosphere::Argon) => "Ar".to_owned(),
            Self::Standard(Atmosphere::Oxygen) => "O\u{2082}".to_owned(),
            Self::Standard(Atmosphere::Hydrogen) => "H\u{2082}".to_owned(),
            Self::Standard(Atmosphere::Air) => "air".to_owned(),
            Self::Standard(Atmosphere::Vacuum) => "vacuum".to_owned(),
            Self::Other(raw) => lookup_atmosphere(raw).unwrap_or(raw).to_owned(),
        }
    }
}

/// Typed reaction vessel volume/size (`250ml`, `1L`, `8dram`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "unit", content = "value", rename_all = "snake_case")]
pub enum VesselSize {
    Ml(VolumeMl),
    Liters(f64),
    Drams(f64),
}

#[derive(Deserialize)]
#[serde(tag = "unit", content = "value", rename_all = "snake_case")]
enum RawVesselSize {
    Ml(VolumeMl),
    Liters(f64),
    Drams(f64),
}

impl<'de> Deserialize<'de> for VesselSize {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match RawVesselSize::deserialize(deserializer)? {
            RawVesselSize::Ml(v) => Ok(Self::Ml(v)),
            RawVesselSize::Liters(l) => Self::from_liters(l).map_err(serde::de::Error::custom),
            RawVesselSize::Drams(d) => Self::from_drams(d).map_err(serde::de::Error::custom),
        }
    }
}

impl VesselSize {
    const ML_PER_DRAM: f64 = 3.696_691_2;

    pub fn from_liters(liters: f64) -> Result<Self, crate::units::ConversionError> {
        VolumeMl::new(liters * 1000.0)?;
        Ok(Self::Liters(liters))
    }

    pub fn from_drams(drams: f64) -> Result<Self, crate::units::ConversionError> {
        VolumeMl::new(drams * Self::ML_PER_DRAM)?;
        Ok(Self::Drams(drams))
    }

    #[must_use]
    pub fn parse(tok: &str) -> Option<Self> {
        let trimmed = tok.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(num) = lower.strip_suffix("ml") {
            let v = num.trim().parse::<f64>().ok()?;
            return VolumeMl::new(v).ok().map(Self::Ml);
        }
        if let Some(num) = lower.strip_suffix("dram") {
            let v = num.trim().parse::<f64>().ok()?;
            return Self::from_drams(v).ok();
        }
        if let Some(num) = lower.strip_suffix('l') {
            let v = num.trim().parse::<f64>().ok()?;
            return Self::from_liters(v).ok();
        }
        None
    }

    #[must_use]
    pub fn volume_ml(self) -> VolumeMl {
        match self {
            Self::Ml(v) => v,
            Self::Liters(l) => VolumeMl::new(l * 1000.0).expect("validated at construction"),
            Self::Drams(d) => {
                VolumeMl::new(d * Self::ML_PER_DRAM).expect("validated at construction")
            }
        }
    }

    #[must_use]
    pub fn format_prose(self) -> String {
        match self {
            Self::Ml(v) => format!("{} mL", format_compact_f64(v.get())),
            Self::Liters(l) => format!("{} L", format_compact_f64(l)),
            Self::Drams(d) => format!("{}-dram", format_compact_f64(d)),
        }
    }
}

/// Closed-set reaction monitoring methods (`|=TLC`, `|=LCMS`, ...).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MonitorMethod {
    Tlc,
    Lcms,
    Hplc,
    Gc,
    Nmr,
    Ir,
    Ms,
    Other(String),
}

impl MonitorMethod {
    #[must_use]
    pub fn parse_case_insensitive(raw: &str) -> Self {
        let trimmed = raw.trim();
        match trimmed.to_ascii_uppercase().as_str() {
            "TLC" => Self::Tlc,
            "LCMS" => Self::Lcms,
            "HPLC" => Self::Hplc,
            "GC" => Self::Gc,
            "NMR" => Self::Nmr,
            "IR" => Self::Ir,
            "MS" => Self::Ms,
            _ => Self::Other(trimmed.to_owned()),
        }
    }

    #[must_use]
    pub fn parse_exact_uppercase(raw: &str) -> Self {
        let trimmed = raw.trim();
        match trimmed {
            "TLC" => Self::Tlc,
            "LCMS" => Self::Lcms,
            "HPLC" => Self::Hplc,
            "GC" => Self::Gc,
            "NMR" => Self::Nmr,
            "IR" => Self::Ir,
            "MS" => Self::Ms,
            _ => Self::Other(trimmed.to_owned()),
        }
    }

    #[must_use]
    pub fn is_standard(&self) -> bool {
        !matches!(self, Self::Other(_))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Tlc => "TLC",
            Self::Lcms => "LCMS",
            Self::Hplc => "HPLC",
            Self::Gc => "GC",
            Self::Nmr => "NMR",
            Self::Ir => "IR",
            Self::Ms => "MS",
            Self::Other(s) => s.as_str(),
        }
    }
}

/// Typed high-pressure reactor setting (`H2-50psi`, `N2-3bar-80C`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SetupPressure {
    pub gas: SetupAtmosphere,
    pub pressure: Pressure,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<TemperatureC>,
}

impl SetupPressure {
    #[must_use]
    pub fn parse(tok: &str) -> Option<Self> {
        let lower = tok.trim().to_ascii_lowercase();
        let (gas_str, rest) = lower.split_once('-')?;
        if !matches!(gas_str, "h2" | "n2" | "o2" | "ar" | "co") {
            return None;
        }
        let (press_part, temp_part) = match rest.split_once('-') {
            Some((p, t)) => (p, Some(t)),
            None => (rest, None),
        };
        let valid_press = ["psi", "bar", "atm"].iter().any(|u| {
            press_part
                .strip_suffix(u)
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        });
        if !valid_press {
            return None;
        }
        let pressure = Pressure::parse(press_part)?;
        let temperature = match temp_part {
            None => None,
            Some(t) => {
                let digits = t.strip_suffix('c')?;
                if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                let val = digits.parse::<f64>().ok()?;
                Some(TemperatureC::new(val).ok()?)
            }
        };
        Some(Self {
            gas: SetupAtmosphere::parse(gas_str),
            pressure,
            temperature,
        })
    }

    #[must_use]
    pub fn format_sentence(&self) -> String {
        let gas = self.gas.format_prose();
        let mut sent = format!("The vessel was pressurized with {gas} ({})", self.pressure);
        if let Some(temp) = self.temperature {
            let t_str = format_compact_f64(temp.get());
            sent.push_str(&format!(" at {}", format_temperature(&t_str)));
        }
        sent.push('.');
        sent
    }
}

/// Closed-set standalone equipment / closure tokens in `SETUP_`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupEquipment {
    Fpt,
    Condenser,
    Photoreactor,
    Sonicate,
    Stirbar,
    MagneticStir,
    MechanicalStir,
    OverheadStir,
    Septum,
    RubberSeptum,
    TeflonSeptum,
    TeflonCap,
    ScrewCap,
    Stopper,
    GlassStopper,
}

impl SetupEquipment {
    #[must_use]
    pub fn parse_exact(tok: &str) -> Option<Self> {
        match tok {
            "FPT" => Some(Self::Fpt),
            "condenser" => Some(Self::Condenser),
            "photoreactor" => Some(Self::Photoreactor),
            "sonicate" => Some(Self::Sonicate),
            "stirbar" => Some(Self::Stirbar),
            "magnetic-stir" => Some(Self::MagneticStir),
            "mechanical-stir" => Some(Self::MechanicalStir),
            "overhead-stir" => Some(Self::OverheadStir),
            "septum" => Some(Self::Septum),
            "rubber-septum" => Some(Self::RubberSeptum),
            "teflon-septum" => Some(Self::TeflonSeptum),
            "teflon-cap" => Some(Self::TeflonCap),
            "screw-cap" => Some(Self::ScrewCap),
            "stopper" => Some(Self::Stopper),
            "glass-stopper" => Some(Self::GlassStopper),
            _ => None,
        }
    }
}

/// Condenser suffix type attached to a vessel token (`-/water/`, `-/air/`, `-/dry-ice/`, `-/liq-n2/`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CondenserKind {
    Water,
    Air,
    DryIce,
    LiqN2,
}

impl CondenserKind {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "water" => Some(Self::Water),
            "air" => Some(Self::Air),
            "dry-ice" => Some(Self::DryIce),
            "liq-n2" => Some(Self::LiqN2),
            _ => None,
        }
    }

    #[must_use]
    pub fn extra_phrase(self) -> &'static str {
        match self {
            Self::Water => "a water-cooled reflux condenser",
            Self::Air => "an air-cooled condenser",
            Self::DryIce => "a dry-ice condenser",
            Self::LiqN2 => "a liquid N\u{2082} cold-finger condenser",
        }
    }
}

/// Parsed vessel specification inside a `SETUP_` line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VesselSpec {
    pub raw: String,
    pub vessel: String,
    pub descriptors: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vessel_size: Option<VesselSize>,
    pub dried: bool,
    pub sealed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atmosphere: Option<SetupAtmosphere>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condenser: Option<CondenserKind>,
}

/// Single-parsed token inside a `SETUP_` line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupToken {
    Vessel(VesselSpec),
    Equipment(SetupEquipment),
    GasBalloon(SetupAtmosphere),
    Sparge(SetupAtmosphere),
    Degas(SetupAtmosphere),
    FreezePumpThaw(u32),
    VacFill { gas: SetupAtmosphere, cycles: u32 },
    Azeotrope(String),
    Pressure(SetupPressure),
    Neat,
    Anode(String),
    Cathode(String),
    Note(String),
    Raw(String),
}

/// Complete single-parsed `SETUP_...;` line.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ParsedSetupStep {
    pub has_semicolon: bool,
    pub tokens: Vec<SetupToken>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor: Option<MonitorMethod>,
    pub monitor_present: bool,
    pub info: SetupInfo,
}

/// Parsed `SETUP_` metadata (vessel descriptors, glassware, atmosphere, monitoring, pressure).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SetupInfo {
    /// Custom or standard glassware name (kept as free-form `String`).
    pub vessel: String,
    pub descriptors: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vessel_size: Option<VesselSize>,
    pub dried: bool,
    pub sealed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atmosphere: Option<SetupAtmosphere>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor: Option<MonitorMethod>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressure: Option<SetupPressure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cathode: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub neat: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    pub extras: Vec<String>,
}

/// Typed `REACTION_` light source for photochemistry (`hv-400nm`, `hv-blue`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LightSpec {
    WavelengthNm(u32),
    Named(String),
}

impl LightSpec {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        if let Some(nm) = raw.strip_suffix("nm") {
            if is_bare_digits(nm) {
                return nm.parse::<u32>().ok().map(Self::WavelengthNm);
            }
        }
        if !raw.is_empty() && raw.chars().all(|c| c.is_ascii_lowercase()) {
            return Some(Self::Named(raw.to_owned()));
        }
        None
    }

    #[must_use]
    pub fn format_prose(&self) -> String {
        match self {
            Self::WavelengthNm(nm) => format!("{nm} nm light"),
            Self::Named(name) => format!("{name} light"),
        }
    }
}

/// Typed `REACTION_` / `WORKUP_` temperature specifier.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReactionTemp {
    RoomTemp,
    Reflux,
    Celsius(ParsedValue<TemperatureC>),
    Microwave(ParsedValue<TemperatureC>),
}

impl ReactionTemp {
    #[must_use]
    pub fn parse_target(raw: &str) -> Option<Self> {
        let lower = raw.trim().to_ascii_lowercase();
        if matches!(lower.as_str(), "roomtemp" | "rt") {
            return Some(Self::RoomTemp);
        }
        if lower == "reflux" {
            return Some(Self::Reflux);
        }
        let cleaned = strip_double_dash_or_trailing_c(raw.trim())?;
        let val = cleaned.parse::<f64>().ok()?;
        let temp = TemperatureC::new(val).ok();
        Some(Self::Celsius(ParsedValue::new(raw.trim(), temp)))
    }

    #[must_use]
    pub fn celsius(&self) -> Option<f64> {
        match self {
            Self::RoomTemp | Self::Reflux => None,
            Self::Celsius(pv) | Self::Microwave(pv) => pv.value.map(TemperatureC::get),
        }
    }

    #[must_use]
    pub fn format_prose(&self) -> String {
        match self {
            Self::RoomTemp => "room temperature".to_owned(),
            Self::Reflux => "reflux".to_owned(),
            Self::Celsius(pv) | Self::Microwave(pv) => format_temperature(&pv.raw),
        }
    }
}

/// Typed reagent delivery modifier (`dropwise15`, `portions3-10min`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReactionDelivery {
    Dropwise {
        minutes: Option<u64>,
        has_add_prefix: bool,
    },
    Portions {
        count: Option<usize>,
        minutes: Option<u64>,
        explicit_unspec: bool,
    },
}

impl ReactionDelivery {
    #[must_use]
    pub fn parse(seg: &str) -> Option<Self> {
        let lower_owned = seg.to_ascii_lowercase();
        let has_add_prefix = lower_owned.starts_with("add-");
        let lower = lower_owned.strip_prefix("add-").unwrap_or(&lower_owned);
        if let Some(rest) = lower.strip_prefix("dropwise") {
            if rest.is_empty() {
                return Some(Self::Dropwise {
                    minutes: None,
                    has_add_prefix,
                });
            }
            if is_bare_digits(rest) {
                if let Ok(mins) = rest.parse::<u64>() {
                    return Some(Self::Dropwise {
                        minutes: Some(mins),
                        has_add_prefix,
                    });
                }
            }
            return None;
        }
        if let Some(rest) = lower.strip_prefix("portions") {
            if rest.is_empty() {
                return Some(Self::Portions {
                    count: None,
                    minutes: None,
                    explicit_unspec: false,
                });
            }
            if rest == "-unspec" {
                return Some(Self::Portions {
                    count: None,
                    minutes: None,
                    explicit_unspec: true,
                });
            }
            if let Some((n_str, t_str)) = rest.split_once('-') {
                if is_bare_digits(n_str) {
                    if let Some(m_str) = t_str.strip_suffix("min") {
                        if is_bare_digits(m_str) {
                            if let (Ok(n), Ok(mins)) =
                                (n_str.parse::<usize>(), m_str.parse::<u64>())
                            {
                                return Some(Self::Portions {
                                    count: Some(n),
                                    minutes: Some(mins),
                                    explicit_unspec: false,
                                });
                            }
                        }
                    }
                }
                return None;
            }
            if is_bare_digits(rest) {
                if let Ok(n) = rest.parse::<usize>() {
                    return Some(Self::Portions {
                        count: Some(n),
                        minutes: None,
                        explicit_unspec: false,
                    });
                }
            }
        }
        None
    }

    #[must_use]
    pub fn format_prose(&self) -> String {
        match self {
            Self::Dropwise { minutes: None, .. } => "dropwise".to_owned(),
            Self::Dropwise {
                minutes: Some(mins),
                ..
            } => format!("dropwise over {}", format_minutes(*mins)),
            Self::Portions {
                count: None,
                minutes: None,
                ..
            } => "portionwise".to_owned(),
            Self::Portions {
                count: Some(n),
                minutes: None,
                ..
            } => format!("in {} portions", super::phrases::number_to_word(*n)),
            Self::Portions {
                count: Some(n),
                minutes: Some(mins),
                ..
            } => format!(
                "in {} portions over {}",
                super::phrases::number_to_word(*n),
                format_minutes(*mins)
            ),
            Self::Portions {
                count: None,
                minutes: Some(mins),
                ..
            } => format!("in portions over {}", format_minutes(*mins)),
        }
    }
}

/// Typed sonication modifier (`sonicate`, `sonicate15`, `sonicate-until-dissolved`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SonicateSpec {
    Generic,
    Minutes(u64),
    DecimalMinutes(f64),
    Until(String),
}

impl SonicateSpec {
    #[must_use]
    pub fn parse(seg: &str) -> Option<Self> {
        let lower = seg.to_ascii_lowercase();
        let rest = lower.strip_prefix("sonicate")?;
        if rest.is_empty() || rest == "-homog" {
            return Some(Self::Generic);
        }
        if rest.starts_with("-until-") {
            let raw_rest = &seg["sonicate-until-".len()..];
            if raw_rest.is_empty() {
                return None;
            }
            let ep = raw_rest
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .map_or_else(|| raw_rest.replace('-', " "), str::to_owned);
            return (!ep.is_empty()).then_some(Self::Until(ep));
        }
        let num_part = rest.strip_suffix("min").unwrap_or(rest);
        if let Ok(m) = num_part.parse::<u64>() {
            return Some(Self::Minutes(m));
        }
        if let Ok(m) = num_part.parse::<f64>() {
            if m.is_finite() && m >= 0.0 {
                return Some(Self::DecimalMinutes(m));
            }
        }
        None
    }

    #[must_use]
    pub fn format_clause(&self) -> String {
        match self {
            Self::Generic => "sonicated until homogeneous".to_owned(),
            Self::Minutes(m) => format!("sonicated for {}", format_minutes(*m)),
            Self::DecimalMinutes(m) => format!("sonicated for {m} min"),
            Self::Until(ep) => format!("sonicated until {ep}"),
        }
    }

    #[must_use]
    pub fn total_minutes(&self) -> Option<f64> {
        match self {
            Self::Minutes(m) => Some(*m as f64),
            Self::DecimalMinutes(m) => Some(*m),
            Self::Generic | Self::Until(_) => None,
        }
    }
}

/// Typed electrolysis operating mode (`electrolysis-10mA`, `electrolysis-2.5V`, etc.).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElectrolysisMode {
    ConstantCurrentMa(f64),
    ConstantCurrentA(f64),
    ConstantPotentialV(f64),
    ConstantPotentialMv(f64),
}

impl ElectrolysisMode {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(num) = lower.strip_suffix("ma") {
            if is_digits_or_decimal(num) {
                let v = num.parse::<f64>().ok()?;
                return (v.is_finite() && v > 0.0).then_some(Self::ConstantCurrentMa(v));
            }
        }
        if let Some(num) = lower.strip_suffix("mv") {
            if is_digits_or_decimal(num) {
                let v = num.parse::<f64>().ok()?;
                return (v.is_finite() && v > 0.0).then_some(Self::ConstantPotentialMv(v));
            }
        }
        if let Some(num) = lower.strip_suffix('a') {
            if is_digits_or_decimal(num) {
                let v = num.parse::<f64>().ok()?;
                return (v.is_finite() && v > 0.0).then_some(Self::ConstantCurrentA(v));
            }
        }
        if let Some(num) = lower.strip_suffix('v') {
            if is_digits_or_decimal(num) {
                let v = num.parse::<f64>().ok()?;
                return (v.is_finite() && v > 0.0).then_some(Self::ConstantPotentialV(v));
            }
        }
        None
    }

    #[must_use]
    pub fn format_prose(&self) -> String {
        match self {
            Self::ConstantCurrentMa(v) => {
                format!("a constant current of {} mA", format_compact_f64(*v))
            }
            Self::ConstantCurrentA(v) => {
                format!("a constant current of {} A", format_compact_f64(*v))
            }
            Self::ConstantPotentialV(v) => {
                format!("a constant potential of {} V", format_compact_f64(*v))
            }
            Self::ConstantPotentialMv(v) => {
                format!("a constant potential of {} mV", format_compact_f64(*v))
            }
        }
    }
}

/// Typed modifier segment attached after `_` in a `REACTION_` token.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReactionModifier {
    Solution,
    Suspension,
    Neat,
    Temp(ReactionTemp),
    TempChange {
        is_cool: bool,
        target: ReactionTemp,
        duration: Option<DurationSpec>,
    },
    Delivery(ReactionDelivery),
    Duration(DurationSpec),
    Sonicate(SonicateSpec),
    /// Qualitative endpoint kept as free-form `String`.
    Until(String),
    Raw(String),
}

impl ReactionModifier {
    #[must_use]
    pub fn is_valid_inline(&self) -> bool {
        match self {
            Self::Solution | Self::Suspension | Self::Neat | Self::Duration(_) => true,
            Self::Delivery(d) => !matches!(
                d,
                ReactionDelivery::Dropwise {
                    has_add_prefix: true,
                    ..
                }
            ),
            Self::Temp(ReactionTemp::Microwave(pv)) => is_bare_digits(pv.raw.trim()),
            Self::Temp(ReactionTemp::Celsius(pv)) => {
                let s = pv.raw.trim();
                is_signed_number(s) || s.strip_prefix('-').is_some_and(is_signed_number)
            }
            Self::Temp(ReactionTemp::RoomTemp | ReactionTemp::Reflux) => true,
            Self::Sonicate(SonicateSpec::Generic) => true,
            Self::Sonicate(SonicateSpec::Minutes(_)) => true,
            Self::Sonicate(SonicateSpec::DecimalMinutes(m)) => *m >= 0.0,
            Self::Sonicate(SonicateSpec::Until(ep)) => !ep.is_empty(),
            Self::Until(ep) => !ep.is_empty(),
            Self::TempChange { .. } | Self::Raw(_) => false,
        }
    }

    #[must_use]
    pub fn is_valid_temp_or_duration(&self) -> bool {
        match self {
            Self::Neat | Self::Temp(_) | Self::Duration(_) | Self::Sonicate(_) | Self::Until(_) => {
                self.is_valid_inline()
            }
            _ => false,
        }
    }
}

/// Single-parsed token inside a `REACTION_` phase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReactionToken {
    Note {
        raw: String,
        text: String,
    },
    Neat {
        raw: String,
        modifiers: Vec<ReactionModifier>,
    },
    Electrochem {
        raw: String,
        mode: Option<ElectrolysisMode>,
        charge_f: Option<f64>,
        temp: Option<ReactionTemp>,
        duration: Option<DurationSpec>,
        until: Option<String>,
        valid: bool,
    },
    PurgeGas {
        raw: String,
        gas: SetupAtmosphere,
    },
    Monitor {
        raw: String,
        method: MonitorMethod,
    },
    Photochem {
        raw: String,
        light: Option<LightSpec>,
        sparge: Option<SetupAtmosphere>,
        duration: Option<DurationSpec>,
        valid: bool,
    },
    Sparge {
        raw: String,
        gas: SetupAtmosphere,
        duration: Option<DurationSpec>,
        until: Option<String>,
        valid: bool,
    },
    TempChange {
        raw: String,
        is_cool: bool,
        target: Option<ReactionTemp>,
        duration: Option<DurationSpec>,
        valid: bool,
    },
    Quench {
        raw: String,
        target: String,
        duration: Option<DurationSpec>,
        until: Option<String>,
    },
    Dilute {
        raw: String,
        target: String,
    },
    Treat {
        raw: String,
        target: String,
        sonicate: Option<SonicateSpec>,
        duration: Option<DurationSpec>,
        until: Option<String>,
    },
    Reflux {
        raw: String,
        modifiers: Vec<ReactionModifier>,
    },
    ModifiersOnly {
        raw: String,
        modifiers: Vec<ReactionModifier>,
        has_leading_underscore: bool,
        valid: bool,
    },
    Stock {
        raw: String,
        anhydrous: bool,
        bracket: Option<StockBracketSpec>,
        reagent_ref: Option<String>,
        modifiers: Vec<ReactionModifier>,
        valid: bool,
    },
    ReagentRef {
        raw: String,
        reagent_ref: String,
        anhydrous: bool,
        modifiers: Vec<ReactionModifier>,
    },
    IntermediateRef {
        raw: String,
        intermediate_ref: String,
        anhydrous: bool,
        modifiers: Vec<ReactionModifier>,
    },
    SolventRef {
        raw: String,
        solvent_refs: Vec<String>,
        anhydrous_parts: Vec<bool>,
        anhydrous: bool,
        modifiers: Vec<ReactionModifier>,
        valid: bool,
    },
    Crude {
        raw: String,
        anhydrous: bool,
        modifiers: Vec<ReactionModifier>,
    },
    NamedReagent {
        raw: String,
        name: String,
        anhydrous: bool,
        modifiers: Vec<ReactionModifier>,
    },
    Concentration {
        raw: String,
        temp: Option<ReactionTemp>,
    },
    Filter {
        raw: String,
        medium: Option<String>,
    },
    Load {
        raw: String,
        support: String,
    },
    Store {
        raw: String,
        target: String,
    },
    InvalidChars(String),
    StrayNumber {
        raw: String,
        base: String,
        is_decimal: bool,
    },
    Raw(String),
}

/// One `|`-separated phase inside a `REACTION_` line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReactionPhase {
    pub raw: String,
    pub tokens: Vec<ReactionToken>,
}

/// Complete single-parsed `REACTION_...;` line.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ParsedReactionStep {
    pub has_semicolon: bool,
    pub has_empty_phases: bool,
    pub phases: Vec<ReactionPhase>,
}

/// Typed azeotropic concentration target (`azeotrope-toluene-40C-x3`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AzeotropeSpec {
    pub solvent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<ParsedValue<TemperatureC>>,
    pub repeats: u64,
}

/// Typed `WORKUP_` concentration target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConcentrateSpec {
    Azeotrope(AzeotropeSpec),
    Temperature(ParsedValue<TemperatureC>),
}

/// Typed `WORKUP_` operation discriminator consumed by validator, decoder, and IR bridge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkupOp {
    None,
    TempChange {
        is_cool: bool,
        target: ReactionTemp,
        duration: Option<DurationSpec>,
    },
    Quench {
        reagent: String,
        volume: Option<ParsedValue<VolumeMl>>,
        duration: Option<DurationSpec>,
        until: Option<String>,
    },
    Transfer {
        destination: String,
        volume: Option<ParsedValue<VolumeMl>>,
    },
    Dilute {
        solvent: String,
        volume: Option<ParsedValue<VolumeMl>>,
    },
    Partition {
        phases: Option<(String, String)>,
    },
    Extract {
        solvent: Option<String>,
        volume: Option<ParsedValue<VolumeMl>>,
        repeats: u64,
    },
    Wash {
        reagent: String,
        volume: Option<ParsedValue<VolumeMl>>,
        repeats: u64,
    },
    Dry(Option<String>),
    Filter(Option<String>),
    Concentrate(Option<ConcentrateSpec>),
    PhAdjust(String),
    SaltNaCl,
    Charcoal,
    Treat {
        target: String,
        sonicate: Option<SonicateSpec>,
        duration: Option<DurationSpec>,
        until: Option<String>,
    },
    Azeotrope(AzeotropeSpec),
    Triturate(String),
    Precipitate(String),
    Store {
        target: String,
        duration: Option<DurationSpec>,
    },
    Note(String),
    Raw(String),
}

/// Single-parsed workup item preserving its original token string alongside [`WorkupOp`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkupToken {
    pub raw: String,
    pub op: WorkupOp,
}

/// Complete single-parsed `WORKUP_...;` line.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ParsedWorkupStep {
    pub has_semicolon: bool,
    pub tokens: Vec<WorkupToken>,
}

/// Parsed distillation details inside `PURIFICATION_distill...`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DistillSpec {
    pub raw: String,
    pub is_vacuum: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bp_range: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<ParsedValue<TemperatureC>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressure: Option<Pressure>,
}

/// Typed `PURIFICATION_` method discriminator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PurificationMethod {
    Flash(String),
    Column(String),
    GravityColumn(String),
    PrepTlc(String),
    PrepHplc(String),
    Recryst(String),
    Triturate(String),
    Distill(DistillSpec),
    Telescope(String),
    Other(String),
}

/// Typed `PURIFICATION_` sample loading mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PurificationLoading {
    Direct,
    Dry,
    Celite,
    Solvent(String),
}

/// Single-parsed token inside a `PURIFICATION_` line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PurificationToken {
    Method {
        raw: String,
        method: PurificationMethod,
    },
    Loading {
        raw: String,
        loading: PurificationLoading,
    },
    Eluent(String),
    Yield(ParsedValue<Percent>),
    ProductAppearance(String),
    Note(String),
    Raw(String),
}

/// Complete single-parsed `PURIFICATION_...` line.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ParsedPurificationStep {
    pub tokens: Vec<PurificationToken>,
    pub info: PurificationInfo,
}

/// Parsed `PURIFICATION_` metadata.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PurificationInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<PurificationMethod>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loading: Option<PurificationLoading>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eluent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yield_pct: Option<ParsedValue<Percent>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// Typed duration specifier parsed from `overnight` or `stir<num>(min|hr|h|day|days)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DurationSpec {
    Overnight,
    Minutes(f64),
    Hours(f64),
    Days(f64),
}

impl DurationSpec {
    /// Convert this duration into approximate total minutes for [`ProtocolIr`].
    #[must_use]
    pub fn total_minutes(&self) -> f64 {
        match self {
            Self::Overnight => 720.0,
            Self::Minutes(m) => *m,
            Self::Hours(h) => h * 60.0,
            Self::Days(d) => d * 1440.0,
        }
    }

    /// Format this duration for thesis/SI prose (`24 h`, `3 days`, `1 h 30 min`, `overnight`).
    #[must_use]
    pub fn format_prose(&self) -> String {
        match self {
            Self::Overnight => "overnight".to_owned(),
            Self::Minutes(m) => format_fractional_or_int(*m, "min", Some(format_minutes)),
            Self::Hours(h) => {
                let mins = h * 60.0;
                if mins.is_finite() && mins >= 0.0 && (mins - mins.round()).abs() < 1e-6 {
                    format_minutes(mins.round() as u64)
                } else {
                    format_number_with_unit(*h, "h")
                }
            }
            Self::Days(d) => {
                if (d - 1.0).abs() < 1e-6 {
                    "1 day".to_owned()
                } else if d.is_finite() && *d >= 0.0 && (d - d.round()).abs() < 1e-6 {
                    format!("{} days", d.round() as u64)
                } else {
                    format_number_with_unit(*d, "days")
                }
            }
        }
    }
}

fn format_fractional_or_int(v: f64, unit: &str, whole_fmt: Option<fn(u64) -> String>) -> String {
    if v.is_finite() && v >= 0.0 && (v - v.round()).abs() < 1e-6 {
        if let Some(f) = whole_fmt {
            return f(v.round() as u64);
        }
        return format!("{} {unit}", v.round() as u64);
    }
    format_number_with_unit(v, unit)
}

fn format_number_with_unit(v: f64, unit: &str) -> String {
    let s = format!("{v}");
    let clean = s.trim_end_matches('0').trim_end_matches('.');
    format!("{clean} {unit}")
}

/// Parse a duration segment (`overnight`, `stir30`, `stir24hr`, `stir14h`, `stir3days`, `stir1day`, `stir1.5hr`).
#[must_use]
pub fn parse_duration_spec(seg: &str) -> Option<DurationSpec> {
    let trimmed = seg.trim();
    if trimmed == "overnight" {
        return Some(DurationSpec::Overnight);
    }
    let rest = trimmed.strip_prefix("stir")?;
    parse_numeric_duration_tail(rest)
}

fn parse_numeric_duration_tail(rest: &str) -> Option<DurationSpec> {
    if let Some(h) = rest.strip_suffix("hr").or_else(|| rest.strip_suffix('h')) {
        let val = h.parse::<f64>().ok()?;
        return (val.is_finite() && val >= 0.0 && is_digits_or_decimal(h))
            .then_some(DurationSpec::Hours(val));
    }
    if let Some(d) = rest
        .strip_suffix("days")
        .or_else(|| rest.strip_suffix("day"))
    {
        let val = d.parse::<f64>().ok()?;
        return (val.is_finite() && val >= 0.0 && is_digits_or_decimal(d))
            .then_some(DurationSpec::Days(val));
    }
    let m = rest.strip_suffix("min").unwrap_or(rest);
    if !is_digits_or_decimal(m) {
        return None;
    }
    let val = m.parse::<f64>().ok()?;
    (val.is_finite() && val >= 0.0).then_some(DurationSpec::Minutes(val))
}

/// Parse either a `stir...`/`overnight` duration OR a bare duration (`12hr`, `12h`, `30min`, `2days`, `720`).
pub(super) fn parse_bare_or_stir_duration(seg: &str) -> Option<DurationSpec> {
    parse_duration_spec(seg).or_else(|| parse_numeric_duration_tail(seg.trim()))
}

/// Split `input` on `delim` only when outside double-quoted segments (`"..."`).
pub(super) fn split_outside_quotes(input: &str, delim: char) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, ch) in input.char_indices() {
        if escaped {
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
        if ch == delim && !in_quotes {
            out.push(&input[start..idx]);
            start = idx + ch.len_utf8();
        }
    }
    out.push(&input[start..]);
    out
}

/// Parse an inline `note-"..."` or `note-<word>` token into clean note text.
pub(super) fn parse_note_token(tok: &str) -> Option<String> {
    let trimmed = tok.trim();
    let rest = trimmed.strip_prefix("note-")?;
    if rest.is_empty() {
        return None;
    }
    if rest.len() >= 2 && rest.starts_with('"') && rest.ends_with('"') {
        let inner = rest[1..rest.len() - 1]
            .replace("\\\"", "\"")
            .trim()
            .to_owned();
        return (!inner.is_empty()).then_some(inner);
    }
    if rest
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ',' | '%' | '/' | ':'))
    {
        let clean = rest.replace('-', " ").trim().to_owned();
        return (!clean.is_empty()).then_some(clean);
    }
    None
}

fn parse_notes_step(line: &str) -> ParsedNotesStep {
    let trimmed = line.trim();
    let (body, has_semicolon) = match trimmed
        .strip_prefix("NOTES_")
        .and_then(|s| s.strip_suffix(';'))
    {
        Some(b) => (b, true),
        None => (trimmed.strip_prefix("NOTES_").unwrap_or(trimmed), false),
    };
    let notes = split_outside_quotes(body, '|')
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(|part| {
            if let Some(n) = parse_note_token(part) {
                return Some(n);
            }
            if part.len() >= 2 && part.starts_with('"') && part.ends_with('"') {
                let inner = part[1..part.len() - 1]
                    .replace("\\\"", "\"")
                    .trim()
                    .to_owned();
                return (!inner.is_empty()).then_some(inner);
            }
            if part.contains(char::is_whitespace) {
                Some(part.to_owned())
            } else {
                Some(part.replace('-', " "))
            }
        })
        .collect();
    ParsedNotesStep {
        has_semicolon,
        notes,
    }
}

/// Parsed bracketed stock solution token `[reagent-solvent(-conc)]`,
/// preserving hyphenated solvent names (`t-BuOH`, `1,4-dioxane`, `2-MeTHF`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockBracketSpec {
    pub reagent_ref: String,
    pub solvent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concentration: Option<String>,
}

fn is_concentration_token(tok: &str) -> bool {
    let lower = tok.trim().to_ascii_lowercase();
    let num_part = ["wt%", "m", "mm", "um", "\u{00B5}m", "\u{03BC}m", "n", "%"]
        .iter()
        .find_map(|sfx| lower.strip_suffix(sfx));
    let Some(num) = num_part else {
        return false;
    };
    !num.is_empty()
        && num.chars().next().is_some_and(|c| c.is_ascii_digit())
        && num.parse::<f64>().is_ok()
}

/// Parse the inner text of `[R2-t-BuOH-1.0M]` or `[R2-THF]` into [`StockBracketSpec`].
#[must_use]
pub fn parse_stock_bracket(inside: &str) -> Option<StockBracketSpec> {
    let trimmed = inside.trim();
    let (reagent_ref, rest) = trimmed.split_once('-')?;
    let reagent_ref = reagent_ref.trim();
    let rest = rest.trim();
    if reagent_ref.is_empty() || rest.is_empty() {
        return None;
    }
    if let Some((solv, tail)) = rest.rsplit_once('-') {
        if is_concentration_token(tail) && !solv.trim().is_empty() {
            return Some(StockBracketSpec {
                reagent_ref: reagent_ref.to_owned(),
                solvent: solv.trim().to_owned(),
                concentration: Some(tail.trim().to_owned()),
            });
        }
    }
    Some(StockBracketSpec {
        reagent_ref: reagent_ref.to_owned(),
        solvent: rest.to_owned(),
        concentration: None,
    })
}

/// Single-parsed `REAGENTS:` row retained alongside [`ParsedDsl`] for duplicate-key diagnostics.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ReagentHeaderRow {
    pub key: String,
    pub raw_line: String,
    pub is_product: bool,
    pub entry: Option<ParsedReagentEntry>,
    pub product_amount: Option<ParsedValue<MassMg>>,
    pub product_yield: Option<ParsedValue<Percent>>,
    pub extra_non_positive: Vec<String>,
}

/// Complete single-parse output shared by [`parse_dsl`] and [`super::validator::validate_dsl`].
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct ParsedDslWithDiagnostics {
    pub dsl: ParsedDsl,
    pub has_reagents_header: bool,
    pub reagent_rows: Vec<ReagentHeaderRow>,
}

/// Returns `true` if `text` looks like a Protocol DSL v5.5/v5.6 document.
#[must_use]
pub fn is_compact_dsl(text: &str) -> bool {
    text.lines().any(|line| {
        let t = line.trim();
        t == "REAGENTS:"
            || t.starts_with("SETUP_")
            || t.starts_with("REACTION_")
            || t.starts_with("WORKUP_")
            || t.starts_with("PURIFICATION_")
            || t.starts_with("NOTES_")
    })
}

/// Strip markdown code fences and surrounding LLM commentary from a raw DSL response.
#[must_use]
pub fn clean_dsl_response(content: &str) -> String {
    let mut text = content.trim().to_owned();
    if text.starts_with("```") {
        if let Some(first_nl) = text.find('\n') {
            text = text[first_nl + 1..].to_owned();
        }
        if let Some(end_fence) = text.rfind("```") {
            text.truncate(end_fence);
        }
        text = text.trim().to_owned();
    }
    if let Some(idx) = text.find("REAGENTS:") {
        text = text[idx..].trim().to_owned();
    } else if let Some(idx) = text.find("SETUP_") {
        text = text[idx..].trim().to_owned();
    }
    text
}

/// Parse parenthesized reagent header amounts like `(1.0 g, 10.0 mmol, 1.00 equiv)` or `(50 mL, 0.2 M)`.
#[must_use]
pub fn parse_amounts_from_header(amounts_str: &str) -> ParsedReagentEntry {
    parse_amounts_from_header_inner(amounts_str).0
}

fn parse_amounts_from_header_inner(amounts_str: &str) -> (ParsedReagentEntry, Vec<String>) {
    let mut entry = ParsedReagentEntry::default();
    let mut non_positive = Vec::new();
    let inner = amounts_str
        .trim()
        .strip_prefix('(')
        .unwrap_or(amounts_str.trim());
    let inner = inner.strip_suffix(')').unwrap_or(inner);

    for part in inner.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let Some((is_neg, num, signed_val, unit)) = split_signed_num_and_rest(part) else {
            continue;
        };
        let unit_lower = unit.to_ascii_lowercase();
        let mut matched_slot = true;
        match unit_lower.as_str() {
            "mg" | "g" | "kg" | "\u{00B5}g" | "\u{03BC}g" | "ug" => {
                let mg = match unit_lower.as_str() {
                    "mg" => signed_val,
                    "g" => signed_val * 1000.0,
                    "kg" => signed_val * 1_000_000.0,
                    _ => signed_val * 0.001,
                };
                push_prev_if_non_positive(&entry.amount, MassMg::get, &mut non_positive);
                entry.amount = Some(ParsedValue::new(part, MassMg::new(mg).ok()));
            }
            "ml" | "l" | "\u{00B5}l" | "\u{03BC}l" | "ul" => {
                let ml = match unit_lower.as_str() {
                    "ml" => signed_val,
                    "l" => signed_val * 1000.0,
                    _ => signed_val * 0.001,
                };
                push_prev_if_non_positive(&entry.volume, VolumeMl::get, &mut non_positive);
                entry.volume = Some(ParsedValue::new(part, VolumeMl::new(ml).ok()));
            }
            "mmol" => {
                push_prev_if_non_positive(&entry.mmol, MolesMmol::get, &mut non_positive);
                entry.mmol = Some(ParsedValue::new(part, MolesMmol::new(signed_val).ok()));
            }
            "mol" => {
                let mmol_val = signed_val * 1000.0;
                push_prev_if_non_positive(&entry.mmol, MolesMmol::get, &mut non_positive);
                entry.mmol = Some(ParsedValue::new(part, MolesMmol::new(mmol_val).ok()));
            }
            "equiv" | "eq." | "eq" => {
                push_prev_if_non_positive(&entry.equiv, Equivalence::get, &mut non_positive);
                entry.equiv = Some(ParsedValue::new(part, Equivalence::new(signed_val).ok()));
            }
            "mol%" => {
                if signed_val <= 0.0 {
                    non_positive.push(part.to_owned());
                }
                entry.mol_pct = Some(ParsedValue::new(part, Percent::new(signed_val).ok()));
            }
            "m" => {
                let signed_num = if is_neg {
                    format!("-{num}")
                } else {
                    num.to_owned()
                };
                push_prev_if_non_positive(&entry.concentration, MolarityM::get, &mut non_positive);
                entry.concentration = Some(ParsedValue::new(
                    format!("{signed_num} M"),
                    MolarityM::new(signed_val).ok(),
                ));
            }
            _ => {
                matched_slot = false;
            }
        }
        if matched_slot {
            continue;
        }
        if let Some(rest_in) = unit_lower.strip_prefix("m in ") {
            let offset = unit.len() - rest_in.len();
            let solv = unit[offset..].trim();
            let signed_num = if is_neg {
                format!("-{num}")
            } else {
                num.to_owned()
            };
            push_prev_if_non_positive(&entry.concentration, MolarityM::get, &mut non_positive);
            entry.concentration = Some(ParsedValue::new(
                format!("{signed_num} M in {solv}"),
                MolarityM::new(signed_val).ok(),
            ));
            continue;
        }
        let is_pct = unit == "%" || unit.starts_with("% ");
        if unit == "%" {
            entry.yield_pct = Some(ParsedValue::new(part, Percent::new(signed_val).ok()));
        }
        if (is_pct && signed_val < 0.0) || (!is_pct && signed_val <= 0.0) {
            non_positive.push(part.to_owned());
        }
    }
    (entry, non_positive)
}

fn push_prev_if_non_positive<T: Copy>(
    slot: &Option<ParsedValue<T>>,
    extract: fn(T) -> f64,
    non_positive: &mut Vec<String>,
) {
    if let Some(prev) = slot {
        if prev.value.is_none_or(|v| extract(v) <= 0.0) {
            non_positive.push(prev.raw.clone());
        }
    }
}

/// Parse a Protocol DSL v5.5/v5.6 string into a structured [`ParsedDsl`].
#[must_use]
pub fn parse_dsl(dsl: &str) -> ParsedDsl {
    parse_dsl_with_diagnostics(dsl).dsl
}

pub(super) fn parse_dsl_with_diagnostics(dsl: &str) -> ParsedDslWithDiagnostics {
    let cleaned = clean_dsl_response(dsl);
    let mut out = ParsedDslWithDiagnostics {
        has_reagents_header: cleaned.contains("REAGENTS:"),
        ..ParsedDslWithDiagnostics::default()
    };
    let mut in_reagents = false;

    for raw_line in cleaned.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "REAGENTS:" {
            in_reagents = true;
            out.has_reagents_header = true;
            continue;
        }
        if line.starts_with("NOTES_") {
            in_reagents = false;
            let parsed_notes = parse_notes_step(line);
            out.dsl.steps.push(DslStep {
                kind: DslStepKind::Notes,
                content: line.to_owned(),
                tokens: DslStepTokens::Notes(parsed_notes),
            });
            continue;
        }
        if line.starts_with("SETUP_") {
            in_reagents = false;
            let parsed_setup = parse_setup_step(line);
            out.dsl.steps.push(DslStep {
                kind: DslStepKind::Setup,
                content: line.to_owned(),
                tokens: DslStepTokens::Setup(parsed_setup),
            });
            continue;
        }
        if line.starts_with("REACTION_") {
            in_reagents = false;
            let parsed_rxn = parse_reaction_step(line);
            out.dsl.steps.push(DslStep {
                kind: DslStepKind::Reaction,
                content: line.to_owned(),
                tokens: DslStepTokens::Reaction(parsed_rxn),
            });
            continue;
        }
        if line.starts_with("WORKUP_") {
            in_reagents = false;
            let parsed_wu = parse_workup_step(line);
            out.dsl.steps.push(DslStep {
                kind: DslStepKind::Workup,
                content: line.to_owned(),
                tokens: DslStepTokens::Workup(parsed_wu),
            });
            continue;
        }
        if line.starts_with("PURIFICATION_") {
            in_reagents = false;
            let parsed_purif = parse_purification_step(line);
            out.dsl.steps.push(DslStep {
                kind: DslStepKind::Purification,
                content: line.to_owned(),
                tokens: DslStepTokens::Purification(parsed_purif),
            });
            continue;
        }
        if in_reagents {
            if let Some((lhs, rhs)) = line.split_once('=') {
                let key = lhs.trim();
                let val = rhs.trim();
                if is_reagent_header_key(key) && !val.is_empty() {
                    let (name, amounts_opt) = split_trailing_amounts(val);
                    if key == "PRODUCT" {
                        out.dsl.product = name.to_owned();
                        let (prod_amt, prod_yield, extra_np) = amounts_opt
                            .map(parse_product_amounts_inner)
                            .unwrap_or((None, None, Vec::new()));
                        out.dsl.product_amount = prod_amt.clone();
                        out.dsl.product_yield = prod_yield.clone();
                        out.reagent_rows.push(ReagentHeaderRow {
                            key: key.to_owned(),
                            raw_line: line.to_owned(),
                            is_product: true,
                            entry: None,
                            product_amount: prod_amt,
                            product_yield: prod_yield,
                            extra_non_positive: extra_np,
                        });
                    } else if is_intermediate_key(key) {
                        let (mut entry, extra_np) = amounts_opt
                            .map(parse_amounts_from_header_inner)
                            .unwrap_or_default();
                        entry.name = name.to_owned();
                        out.reagent_rows.push(ReagentHeaderRow {
                            key: key.to_owned(),
                            raw_line: line.to_owned(),
                            is_product: false,
                            entry: Some(entry.clone()),
                            product_amount: None,
                            product_yield: None,
                            extra_non_positive: extra_np,
                        });
                        out.dsl.intermediates.insert(key.to_owned(), entry);
                    } else {
                        let (mut entry, extra_np) = amounts_opt
                            .map(parse_amounts_from_header_inner)
                            .unwrap_or_default();
                        entry.name = name.to_owned();
                        out.reagent_rows.push(ReagentHeaderRow {
                            key: key.to_owned(),
                            raw_line: line.to_owned(),
                            is_product: false,
                            entry: Some(entry.clone()),
                            product_amount: None,
                            product_yield: None,
                            extra_non_positive: extra_np,
                        });
                        out.dsl.reagents.insert(key.to_owned(), entry);
                    }
                }
            }
        }
    }

    out
}

/// Parse a `SETUP_...;` line into structured [`SetupInfo`].
#[must_use]
pub fn parse_setup(line: &str) -> SetupInfo {
    parse_setup_step(line).info
}

pub(super) fn parse_setup_step(line: &str) -> ParsedSetupStep {
    let trimmed = line.trim();
    let Some(rest) = trimmed
        .strip_prefix("SETUP_")
        .and_then(|s| s.strip_suffix(';'))
    else {
        let fallback_body = trimmed.strip_prefix("SETUP_").unwrap_or(trimmed);
        let parsed = parse_setup_body(fallback_body, false);
        return parsed;
    };
    parse_setup_body(rest, true)
}

fn rsplit_once_outside_quotes<'a>(input: &'a str, needle: &str) -> Option<(&'a str, &'a str)> {
    let mut in_quotes = false;
    let mut escaped = false;
    let mut last_match: Option<usize> = None;
    let bytes = input.as_bytes();
    let nbytes = needle.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if b == b'\\' && in_quotes {
            escaped = true;
            i += 1;
            continue;
        }
        if b == b'"' {
            in_quotes = !in_quotes;
            i += 1;
            continue;
        }
        if !in_quotes && input[i..].starts_with(needle) {
            last_match = Some(i);
            i += nbytes.len();
            continue;
        }
        i += 1;
    }
    last_match.map(|idx| (&input[..idx], &input[idx + nbytes.len()..]))
}

fn parse_setup_body(rest: &str, has_semicolon: bool) -> ParsedSetupStep {
    let (body, monitor_raw) = match rsplit_once_outside_quotes(rest, "|=") {
        Some((b, m)) => (b, Some(m.trim())),
        None => (rest, None),
    };

    let monitor_present = monitor_raw.is_some();
    let monitor = monitor_raw.map(|m| {
        if m.is_empty() {
            MonitorMethod::Other(String::new())
        } else {
            MonitorMethod::parse_case_insensitive(m)
        }
    });

    let mut setup = SetupInfo {
        vessel: "vessel".to_owned(),
        monitor: monitor.as_ref().and_then(|m| match m {
            MonitorMethod::Other(s) if s.is_empty() => None,
            other => Some(other.clone()),
        }),
        ..SetupInfo::default()
    };

    let mut tokens = Vec::new();
    let parts: Vec<&str> = split_outside_quotes(body, '|')
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();

    for (idx, tok) in parts.iter().enumerate() {
        let parsed_tok = parse_setup_token(tok);
        if idx == 0 {
            match &parsed_tok {
                SetupToken::Vessel(v) => apply_vessel_spec_to_setup(v, &mut setup),
                SetupToken::Raw(_) => {
                    // Leniently extract vessel/size/atmosphere even for custom glassware
                    if let Some(lenient_vessel) = parse_vessel_lenient(tok) {
                        apply_vessel_spec_to_setup(&lenient_vessel, &mut setup);
                    } else {
                        apply_setup_token(&parsed_tok, &mut setup);
                    }
                }
                _ => apply_setup_token(&parsed_tok, &mut setup),
            }
        } else {
            apply_setup_token(&parsed_tok, &mut setup);
        }
        tokens.push(parsed_tok);
    }

    ParsedSetupStep {
        has_semicolon,
        tokens,
        monitor,
        monitor_present,
        info: setup,
    }
}

fn is_valid_electrode_material(mat: &str) -> bool {
    !mat.is_empty()
        && mat
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
}

fn parse_setup_token(tok: &str) -> SetupToken {
    if let Some(note) = parse_note_token(tok) {
        return SetupToken::Note(note);
    }
    if tok.eq_ignore_ascii_case("neat") {
        return SetupToken::Neat;
    }
    if let Some(mat) = tok.strip_prefix("anode-") {
        if is_valid_electrode_material(mat) {
            return SetupToken::Anode(mat.to_owned());
        }
    }
    if let Some(mat) = tok.strip_prefix("cathode-") {
        if is_valid_electrode_material(mat) {
            return SetupToken::Cathode(mat.to_owned());
        }
    }
    if let Some(eq) = SetupEquipment::parse_exact(tok) {
        return SetupToken::Equipment(eq);
    }
    if let Some(press) = SetupPressure::parse(tok) {
        return SetupToken::Pressure(press);
    }
    let lower = tok.to_ascii_lowercase();
    if let Some(gas) = lower.strip_suffix("-balloon") {
        if matches!(gas, "o2" | "h2" | "n2" | "ar" | "co") {
            return SetupToken::GasBalloon(SetupAtmosphere::parse(gas));
        }
    }
    if let Some(gas) = lower.strip_prefix("sparge-") {
        if matches!(gas, "ar" | "n2" | "o2" | "o3" | "co" | "h2") {
            return SetupToken::Sparge(SetupAtmosphere::parse(gas));
        }
    }
    if let Some(gas) = lower.strip_prefix("degas-") {
        if matches!(gas, "ar" | "n2" | "o2") {
            return SetupToken::Degas(SetupAtmosphere::parse(gas));
        }
    }
    if let Some(n) = tok.strip_prefix("fpt-") {
        if is_bare_digits(n) {
            if let Ok(cycles) = n.parse::<u32>() {
                return SetupToken::FreezePumpThaw(cycles);
            }
        }
    }
    if let Some(rest) = tok.strip_prefix("vac-fill-") {
        if let Some((gas, times)) = rest.split_once("-x") {
            if matches!(gas.to_ascii_lowercase().as_str(), "ar" | "n2" | "o2")
                && is_bare_digits(times)
            {
                if let Ok(cycles) = times.parse::<u32>() {
                    return SetupToken::VacFill {
                        gas: SetupAtmosphere::parse(gas),
                        cycles,
                    };
                }
            }
        }
    }
    if let Some(solv) = tok.strip_prefix("azeotrope-") {
        if !solv.is_empty() && solv.chars().all(|c| c.is_ascii_alphanumeric()) {
            return SetupToken::Azeotrope(solv.to_owned());
        }
    }
    if let Some(v) = parse_strict_vessel_spec(tok) {
        return SetupToken::Vessel(v);
    }
    SetupToken::Raw(tok.to_owned())
}

const VESSEL_DESCRIPTOR_PREFIXES: &[&str] = &[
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

fn parse_vessel_common(raw: &str, strict: bool) -> Option<VesselSpec> {
    let mut s = raw.trim().to_owned();
    let mut dried = false;
    let mut sealed = false;
    let mut atmosphere = None;
    let mut descriptors = Vec::new();
    let mut condenser = None;

    if let Some(idx) = s.find("_(") {
        if let Some(end_rel) = s[idx + 2..].find(')') {
            let gas = s[idx + 2..idx + 2 + end_rel].to_ascii_lowercase();
            if strict && !matches!(gas.as_str(), "ar" | "n2" | "o2") {
                return None;
            }
            atmosphere = Some(SetupAtmosphere::parse(&gas));
            s.replace_range(idx..idx + 2 + end_rel + 1, "");
        }
    }

    if let Some(stripped) = s.strip_prefix('~') {
        dried = true;
        s = stripped.to_owned();
    }

    if s.starts_with('(') && s.ends_with(')') && s.len() >= 2 {
        sealed = true;
        s = s[1..s.len() - 1].to_owned();
        if let Some(stripped) = s.strip_prefix('~') {
            dried = true;
            s = stripped.to_owned();
        }
    }

    if let Some(pos) = s.find("-/") {
        if let Some(end_rel) = s[pos + 2..].find('/') {
            let cond = &s[pos + 2..pos + 2 + end_rel];
            let parsed_cond = CondenserKind::parse(cond);
            if strict && parsed_cond.is_none() {
                return None;
            }
            condenser = parsed_cond;
            s.replace_range(pos..pos + 2 + end_rel + 1, "");
        }
    }

    loop {
        let mut hit = false;
        for p in VESSEL_DESCRIPTOR_PREFIXES {
            if let Some(rest) = s.strip_prefix(p) {
                let clean = p.trim_end_matches('-');
                if clean == "sealed" {
                    sealed = true;
                } else {
                    descriptors.push(clean.to_owned());
                }
                s = rest.to_owned();
                hit = true;
                break;
            }
        }
        if !hit {
            break;
        }
    }

    if strict {
        if let Some(stripped) = s.strip_suffix("-@") {
            s = stripped.to_owned();
        }
    }

    let mut vessel_size = None;
    if let Some(pos) = s.rfind('-') {
        let candidate = &s[pos + 1..];
        if let Some(sz) = VesselSize::parse(candidate) {
            vessel_size = Some(sz);
            s.truncate(pos);
        }
    }

    let is_known_vessel = matches!(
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
            | "undivided-cell"
            | "divided-cell"
    );

    if strict && !is_known_vessel {
        return None;
    }

    Some(VesselSpec {
        raw: raw.trim().to_owned(),
        vessel: if s.is_empty() { "vessel".to_owned() } else { s },
        descriptors,
        vessel_size,
        dried,
        sealed,
        atmosphere,
        condenser,
    })
}

fn parse_strict_vessel_spec(raw: &str) -> Option<VesselSpec> {
    parse_vessel_common(raw, true)
}

fn parse_vessel_lenient(raw: &str) -> Option<VesselSpec> {
    parse_vessel_common(raw, false)
}

fn apply_vessel_spec_to_setup(v: &VesselSpec, setup: &mut SetupInfo) {
    setup.vessel = v.vessel.clone();
    setup.dried |= v.dried;
    setup.sealed |= v.sealed;
    if v.atmosphere.is_some() {
        setup.atmosphere = v.atmosphere.clone();
    }
    if v.vessel_size.is_some() {
        setup.vessel_size = v.vessel_size;
    }
    if let Some(cond) = v.condenser {
        setup.extras.push(cond.extra_phrase().to_owned());
    }
    for desc in &v.descriptors {
        if desc == "septum" || desc == "rubber-septum" {
            setup.extras.push("a rubber septum".to_owned());
        } else {
            setup.descriptors.push(desc.clone());
        }
    }
}

fn apply_setup_token(tok: &SetupToken, setup: &mut SetupInfo) {
    match tok {
        SetupToken::Vessel(v) => {
            // Only overwrite vessel if setup still holds the default placeholder
            if setup.vessel == "vessel" {
                apply_vessel_spec_to_setup(v, setup);
            }
        }
        SetupToken::Neat => {
            setup.neat = true;
        }
        SetupToken::Anode(mat) => {
            setup.anode = Some(mat.clone());
        }
        SetupToken::Cathode(mat) => {
            setup.cathode = Some(mat.clone());
        }
        SetupToken::Note(text) => {
            setup.notes.push(text.clone());
        }
        SetupToken::Equipment(eq) => match eq {
            SetupEquipment::Septum | SetupEquipment::RubberSeptum => {
                if !setup.extras.iter().any(|e| e.contains("septum")) {
                    setup.extras.push("a rubber septum".to_owned());
                }
            }
            SetupEquipment::TeflonSeptum => setup.extras.push("a PTFE septum".to_owned()),
            SetupEquipment::TeflonCap => {
                setup.sealed = true;
                setup.extras.push("a PTFE screw cap".to_owned());
            }
            SetupEquipment::ScrewCap => {
                setup.sealed = true;
                setup.extras.push("a screw cap".to_owned());
            }
            SetupEquipment::Stopper | SetupEquipment::GlassStopper => {
                setup.extras.push("a glass stopper".to_owned());
            }
            SetupEquipment::Condenser => {
                if !setup.extras.iter().any(|e| e.contains("condenser")) {
                    setup.extras.push("a reflux condenser".to_owned());
                }
            }
            SetupEquipment::OverheadStir => setup.extras.push("an overhead stirrer".to_owned()),
            SetupEquipment::MechanicalStir => setup.extras.push("a mechanical stirrer".to_owned()),
            SetupEquipment::Photoreactor => {
                setup.extras.push("placed in a photoreactor".to_owned())
            }
            SetupEquipment::Sonicate => setup.extras.push("sonicated".to_owned()),
            SetupEquipment::Fpt => setup
                .extras
                .push("degassed by freeze-pump-thaw cycles".to_owned()),
            SetupEquipment::Stirbar | SetupEquipment::MagneticStir => {}
        },
        SetupToken::Sparge(gas) => {
            setup
                .extras
                .push(format!("sparged with {}", gas.format_prose()));
        }
        SetupToken::Degas(gas) => {
            setup
                .extras
                .push(format!("degassed with {}", gas.format_prose()));
        }
        SetupToken::FreezePumpThaw(cycles) => {
            setup
                .extras
                .push(format!("degassed by {cycles} freeze-pump-thaw cycles"));
        }
        SetupToken::VacFill { gas, cycles } => {
            setup.extras.push(format!(
                "evacuated and backfilled with {} ({cycles}\u{00D7})",
                gas.format_prose()
            ));
            if setup.atmosphere.is_none() {
                setup.atmosphere = Some(gas.clone());
            }
        }
        SetupToken::Azeotrope(solv) => {
            setup.extras.push(format!(
                "azeotropically dried with {}",
                format_solvent_name(solv)
            ));
        }
        SetupToken::GasBalloon(gas) => {
            setup
                .extras
                .push(format!("a {} balloon", gas.format_prose()));
            if setup.atmosphere.is_none() {
                setup.atmosphere = Some(gas.clone());
            }
        }
        SetupToken::Pressure(press) => {
            setup.sealed = true;
            setup.pressure = Some(press.clone());
        }
        SetupToken::Raw(raw) => {
            // Preserve lenient fallback for unvalidated casing/syntax in SETUP_ extras
            let lower = raw.to_ascii_lowercase();
            if lower == "fpt" {
                setup
                    .extras
                    .push("degassed by freeze-pump-thaw cycles".to_owned());
            } else if let Some(gas) = lower.strip_prefix("sparge-") {
                setup.extras.push(format!(
                    "sparged with {}",
                    SetupAtmosphere::parse(gas).format_prose()
                ));
            } else if let Some(gas) = lower.strip_prefix("degas-") {
                setup.extras.push(format!(
                    "degassed with {}",
                    SetupAtmosphere::parse(gas).format_prose()
                ));
            } else if let Some(solv) = raw.strip_prefix("azeotrope-") {
                setup.extras.push(format!(
                    "azeotropically dried with {}",
                    format_solvent_name(solv)
                ));
            } else if let Some(gas) = lower.strip_suffix("-balloon") {
                let atm = SetupAtmosphere::parse(gas);
                setup
                    .extras
                    .push(format!("a {} balloon", atm.format_prose()));
                if setup.atmosphere.is_none() {
                    setup.atmosphere = Some(atm);
                }
            }
        }
    }
}

/// Split a `REACTION_...;` line into sequential phases (`|`-separated).
#[must_use]
pub fn parse_reaction_steps(line: &str) -> Vec<String> {
    let body = line
        .trim()
        .strip_prefix("REACTION_")
        .unwrap_or(line.trim())
        .trim_end_matches(';');
    split_outside_quotes(body, '|')
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('='))
        .map(str::to_owned)
        .collect()
}

pub(super) fn parse_reaction_step(line: &str) -> ParsedReactionStep {
    let trimmed = line.trim();
    let (raw_body, has_semicolon) = match trimmed
        .strip_prefix("REACTION_")
        .and_then(|s| s.strip_suffix(';'))
    {
        Some(b) => (b, true),
        None => (trimmed.strip_prefix("REACTION_").unwrap_or(trimmed), false),
    };

    let body = strip_inline_monitoring(raw_body);
    let phase_strs: Vec<&str> = split_outside_quotes(&body, '|')
        .into_iter()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();

    let has_empty_phases = phase_strs.is_empty();
    let phases = phase_strs
        .into_iter()
        .map(|phase_str| {
            let tokens = split_outside_quotes(phase_str, '+')
                .into_iter()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(parse_reaction_token)
                .collect();
            ReactionPhase {
                raw: phase_str.to_owned(),
                tokens,
            }
        })
        .collect();

    ParsedReactionStep {
        has_semicolon,
        has_empty_phases,
        phases,
    }
}

fn is_allowed_reaction_char(c: char) -> bool {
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
}

fn parse_charge_faradays(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    let num = trimmed
        .strip_suffix('F')
        .or_else(|| trimmed.strip_suffix('f'))?;
    if !is_digits_or_decimal(num) {
        return None;
    }
    let val = num.parse::<f64>().ok()?;
    (val.is_finite() && val > 0.0).then_some(val)
}

fn parse_electrochem_segments<'a>(
    segs: impl Iterator<Item = &'a str>,
    charge_f: &mut Option<f64>,
    temp: &mut Option<ReactionTemp>,
    duration: &mut Option<DurationSpec>,
    until: &mut Option<String>,
    valid: &mut bool,
) {
    for p in segs {
        if p.is_empty() {
            continue;
        }
        if let Some(c_raw) = p.strip_prefix("charge-") {
            if let Some(f) = parse_charge_faradays(c_raw) {
                *charge_f = Some(f);
            } else {
                *valid = false;
            }
        } else if let Some(ep) = parse_until_endpoint(p) {
            *until = Some(ep);
        } else if let Some(dur) = parse_bare_or_stir_duration(p) {
            if duration.is_none() {
                *duration = Some(dur);
            }
        } else if let Some(t_rest) = p.strip_prefix("temp").or_else(|| p.strip_prefix("TEMP")) {
            if let Some(t) = ReactionTemp::parse_target(t_rest) {
                *temp = Some(t);
            } else {
                *valid = false;
            }
        } else if matches!(p.to_ascii_lowercase().as_str(), "roomtemp" | "rt") {
            *temp = Some(ReactionTemp::RoomTemp);
        } else if is_duration_modifier(p) {
            // sonicate / until
        } else {
            *valid = false;
        }
    }
}

fn parse_reaction_token(raw_tok: &str) -> ReactionToken {
    if let Some(text) = parse_note_token(raw_tok) {
        return ReactionToken::Note {
            raw: raw_tok.trim().to_owned(),
            text,
        };
    }

    let tok: String = if raw_tok.contains('"') {
        raw_tok.to_owned()
    } else {
        raw_tok.chars().filter(|c| !c.is_whitespace()).collect()
    };

    if !tok.chars().all(is_allowed_reaction_char) {
        return ReactionToken::InvalidChars(tok);
    }

    let base = tok.split('_').next().unwrap_or("");
    if is_decimal_number(base) {
        return ReactionToken::StrayNumber {
            raw: tok.clone(),
            base: base.to_owned(),
            is_decimal: true,
        };
    }
    if !base.is_empty() && base.chars().all(|c| c.is_ascii_digit()) {
        return ReactionToken::StrayNumber {
            raw: tok.clone(),
            base: base.to_owned(),
            is_decimal: false,
        };
    }
    if tok == "conc" || tok.starts_with("conc-") {
        let temp = tok
            .strip_prefix("conc-")
            .and_then(ReactionTemp::parse_target);
        return ReactionToken::Concentration { raw: tok, temp };
    }

    if matches!(tok.as_str(), "O2" | "H2" | "N2" | "Ar") {
        return ReactionToken::PurgeGas {
            gas: SetupAtmosphere::parse(&tok),
            raw: tok,
        };
    }
    if let Some(mon) = tok.strip_prefix('=') {
        return ReactionToken::Monitor {
            method: MonitorMethod::parse_exact_uppercase(mon),
            raw: tok,
        };
    }
    if tok == "filter" || tok == "filt" {
        return ReactionToken::Filter {
            raw: tok,
            medium: None,
        };
    }
    if let Some(med) = tok.strip_prefix("filter-") {
        return ReactionToken::Filter {
            raw: tok.clone(),
            medium: Some(med.to_owned()),
        };
    }
    if let Some(rest) = tok.strip_prefix("electrolysis-") {
        let mut parts = rest.split('_');
        let mode_raw = parts.next().unwrap_or("");
        let mode = ElectrolysisMode::parse(mode_raw);
        let mut charge_f = None;
        let mut temp = None;
        let mut duration = None;
        let mut until = None;
        let mut valid = mode.is_some();
        parse_electrochem_segments(
            parts,
            &mut charge_f,
            &mut temp,
            &mut duration,
            &mut until,
            &mut valid,
        );
        return ReactionToken::Electrochem {
            raw: tok,
            mode,
            charge_f,
            temp,
            duration,
            until,
            valid,
        };
    }
    if let Some(rest) = tok.strip_prefix("charge-") {
        let mut parts = rest.split('_');
        let charge_raw = parts.next().unwrap_or("");
        let mut charge_f = parse_charge_faradays(charge_raw);
        let mut temp = None;
        let mut duration = None;
        let mut until = None;
        let mut valid = charge_f.is_some();
        parse_electrochem_segments(
            parts,
            &mut charge_f,
            &mut temp,
            &mut duration,
            &mut until,
            &mut valid,
        );
        return ReactionToken::Electrochem {
            raw: tok,
            mode: None,
            charge_f,
            temp,
            duration,
            until,
            valid,
        };
    }
    if let Some(rest) = tok.strip_prefix("hv-") {
        let mut parts = rest.split('_');
        let light_raw = parts.next().unwrap_or("");
        let light = LightSpec::parse(light_raw);
        let mut sparge = None;
        let mut duration = None;
        let mut valid = light.is_some();
        for p in parts {
            if let Some(gas_raw) = p.strip_prefix("sparge-") {
                if matches!(
                    gas_raw.to_ascii_lowercase().as_str(),
                    "ar" | "n2" | "o2" | "o3" | "co" | "h2"
                ) {
                    sparge = Some(SetupAtmosphere::parse(gas_raw));
                } else {
                    valid = false;
                }
            } else if let Some(dur) = parse_duration_spec(p) {
                if duration.is_none() {
                    duration = Some(dur);
                }
            } else if is_duration_modifier(p) {
                // sonicate / until
            } else {
                valid = false;
            }
        }
        return ReactionToken::Photochem {
            raw: tok,
            light,
            sparge,
            duration,
            valid,
        };
    }
    if let Some(rest) = tok.strip_prefix("sparge-") {
        let mut parts = rest.split('_');
        let gas_raw = parts.next().unwrap_or("");
        let gas_valid = matches!(
            gas_raw.to_ascii_lowercase().as_str(),
            "ar" | "n2" | "o2" | "o3" | "co" | "h2"
        );
        let mut duration = None;
        let mut until = None;
        let mut valid = gas_valid;
        for seg in parts {
            if let Some(ep) = parse_until_endpoint(seg) {
                until = Some(ep);
            } else if let Some(dur) = parse_duration_spec(seg) {
                if duration.is_none() {
                    duration = Some(dur);
                }
            } else if !is_duration_modifier(seg) {
                valid = false;
            }
        }
        let gas = SetupAtmosphere::parse(gas_raw);
        return ReactionToken::Sparge {
            raw: tok,
            gas,
            duration,
            until,
            valid,
        };
    }
    if tok.starts_with("cool-to-") || tok.starts_with("warm-to-") {
        let is_cool = tok.starts_with("cool-to-");
        let rest = tok
            .strip_prefix("cool-to-")
            .or_else(|| tok.strip_prefix("warm-to-"))
            .unwrap_or("");
        let mut parts = rest.split('_');
        let target_raw = parts.next().unwrap_or("");
        let target = ReactionTemp::parse_target(target_raw);
        let mut duration = None;
        let mut valid = target_raw == "roomtemp"
            || target_raw == "reflux"
            || target_raw == "rt"
            || is_signed_number(target_raw)
            || target_raw.strip_prefix('-').is_some_and(is_signed_number);
        for p in parts {
            if p == "conc" {
                continue;
            }
            if let Some(dur) = parse_duration_spec(p) {
                if duration.is_none() {
                    duration = Some(dur);
                }
            } else if !is_duration_modifier(p) {
                valid = false;
            }
        }
        return ReactionToken::TempChange {
            raw: tok,
            is_cool,
            target,
            duration,
            valid,
        };
    }
    if let Some(rest) = tok.strip_prefix("quench-") {
        if rest.is_empty() {
            return ReactionToken::Raw(tok);
        }
        let mut until = None;
        let mut core_parts = Vec::new();
        for seg in rest.split('_') {
            if let Some(ep) = parse_until_endpoint(seg) {
                until = Some(ep);
            } else {
                core_parts.push(seg);
            }
        }
        let core = core_parts.join("_");
        let (target_raw, duration) = split_first_duration_spec(&core);
        return ReactionToken::Quench {
            raw: tok,
            target: target_raw.to_owned(),
            duration,
            until,
        };
    }
    if let Some(rest) = tok.strip_prefix("dilute-") {
        return ReactionToken::Dilute {
            raw: tok.clone(),
            target: rest.to_owned(),
        };
    }
    if let Some(rest) = tok.strip_prefix("treat-") {
        let (target, sonicate, duration, until) = parse_treat_parts(rest);
        return ReactionToken::Treat {
            raw: tok,
            target,
            sonicate,
            duration,
            until,
        };
    }
    if let Some(rest) = tok.strip_prefix("load-") {
        return ReactionToken::Load {
            raw: tok.clone(),
            support: rest.to_owned(),
        };
    }
    if let Some(rest) = tok.strip_prefix("store-") {
        return ReactionToken::Store {
            raw: tok.clone(),
            target: rest.to_owned(),
        };
    }
    if tok == "reflux" || tok.starts_with("reflux_") {
        let modifiers: Vec<ReactionModifier> = tok
            .split('_')
            .skip(1)
            .filter(|s| !s.is_empty())
            .map(parse_reaction_modifier)
            .collect();
        return ReactionToken::Reflux {
            raw: tok,
            modifiers,
        };
    }
    if let Some(rest) = tok.strip_prefix('_') {
        let modifiers: Vec<ReactionModifier> = rest
            .split('_')
            .filter(|s| !s.is_empty())
            .map(parse_reaction_modifier)
            .collect();
        let valid = modifiers
            .iter()
            .all(ReactionModifier::is_valid_temp_or_duration);
        return ReactionToken::ModifiersOnly {
            raw: tok,
            modifiers,
            has_leading_underscore: true,
            valid,
        };
    }
    if tok == "overnight"
        || tok.starts_with("stir")
        || tok.starts_with("microwave")
        || tok.starts_with("sonicate")
        || tok.starts_with("until-")
    {
        let segs: Vec<&str> = tok.split('_').filter(|s| !s.is_empty()).collect();
        let first_mod = segs.first().copied().map(parse_reaction_modifier);
        if first_mod.is_some_and(|m| !matches!(m, ReactionModifier::Raw(_))) {
            let modifiers: Vec<ReactionModifier> =
                segs.into_iter().map(parse_reaction_modifier).collect();
            return ReactionToken::ModifiersOnly {
                raw: tok,
                modifiers,
                has_leading_underscore: false,
                valid: false,
            };
        }
    }

    let anhydrous = tok.starts_with('~');
    let bare = tok.trim_start_matches('~');
    if let Some(after_open) = bare.strip_prefix('[') {
        if let Some(close) = after_open.find(']') {
            let inside = &after_open[..close];
            let tail = &after_open[close + 1..];
            let bracket = parse_stock_bracket(inside);
            let reagent_ref = bracket
                .as_ref()
                .map(|b| b.reagent_ref.as_str())
                .or_else(|| inside.split('-').next())
                .map(str::trim)
                .filter(|s| is_r_ref(s))
                .map(str::to_owned);
            let modifiers: Vec<ReactionModifier> = if tail.is_empty() {
                Vec::new()
            } else {
                tail.strip_prefix('_')
                    .unwrap_or(tail)
                    .split('_')
                    .filter(|s| !s.is_empty())
                    .map(parse_reaction_modifier)
                    .collect()
            };
            let tail_valid = tail.is_empty()
                || (tail.starts_with('_')
                    && modifiers.iter().all(ReactionModifier::is_valid_inline));
            let valid = !anhydrous
                && bracket.as_ref().is_some_and(|b| {
                    (is_r_ref(&b.reagent_ref) || is_solv_ref(&b.reagent_ref))
                        && !b.solvent.is_empty()
                })
                && tail_valid;
            return ReactionToken::Stock {
                raw: tok,
                anhydrous,
                bracket,
                reagent_ref,
                modifiers,
                valid,
            };
        }
        return ReactionToken::Raw(tok);
    }

    let mut segs = bare.split('_');
    let base_tok = segs.next().unwrap_or("");
    let modifiers: Vec<ReactionModifier> = segs
        .filter(|s| !s.is_empty())
        .map(parse_reaction_modifier)
        .collect();

    if base_tok.eq_ignore_ascii_case("neat") {
        return ReactionToken::Neat {
            raw: tok,
            modifiers,
        };
    }
    if is_r_ref(base_tok) {
        let reagent_ref = base_tok.to_owned();
        return ReactionToken::ReagentRef {
            raw: tok,
            reagent_ref,
            anhydrous,
            modifiers,
        };
    }
    if is_intermediate_key(base_tok) {
        let intermediate_ref = base_tok.to_owned();
        return ReactionToken::IntermediateRef {
            raw: tok,
            intermediate_ref,
            anhydrous,
            modifiers,
        };
    }
    if base_tok == "crude" {
        return ReactionToken::Crude {
            raw: tok,
            anhydrous,
            modifiers,
        };
    }
    if is_solv_ref(base_tok) {
        let solvent_refs = vec![base_tok.to_owned()];
        return ReactionToken::SolventRef {
            raw: tok,
            solvent_refs,
            anhydrous_parts: vec![anhydrous],
            anhydrous,
            modifiers,
            valid: true,
        };
    }
    if base_tok.contains('/')
        && base_tok.split('/').all(|s| {
            let p = s.trim_start_matches('~');
            is_solv_ref(p)
        })
    {
        let parts: Vec<&str> = base_tok.split('/').collect();
        let valid = parts.len() == 2 && parts.iter().all(|s| is_solv_ref(s));
        let solvent_refs = parts
            .iter()
            .map(|s| s.trim_start_matches('~').to_owned())
            .collect();
        let anhydrous_parts = parts.iter().map(|s| s.starts_with('~')).collect();
        return ReactionToken::SolventRef {
            raw: tok,
            solvent_refs,
            anhydrous_parts,
            anhydrous,
            modifiers,
            valid,
        };
    }
    if !base_tok.is_empty()
        && (anhydrous
            || modifiers
                .iter()
                .any(|m| !matches!(m, ReactionModifier::Raw(_))))
    {
        let name = base_tok.to_owned();
        return ReactionToken::NamedReagent {
            raw: tok,
            name,
            anhydrous,
            modifiers,
        };
    }

    ReactionToken::Raw(tok)
}

fn parse_reaction_modifier(seg: &str) -> ReactionModifier {
    let lower = seg.to_ascii_lowercase();
    if lower == "soln" {
        return ReactionModifier::Solution;
    }
    if lower == "susp" {
        return ReactionModifier::Suspension;
    }
    if lower == "neat" {
        return ReactionModifier::Neat;
    }
    if seg.starts_with("cool-to-") || seg.starts_with("warm-to-") {
        let is_cool = seg.starts_with("cool-to-");
        let rest = seg
            .strip_prefix("cool-to-")
            .or_else(|| seg.strip_prefix("warm-to-"))
            .unwrap_or("");
        let (target_raw, duration) = split_first_duration_spec(rest);
        if let Some(target) = ReactionTemp::parse_target(target_raw) {
            return ReactionModifier::TempChange {
                is_cool,
                target,
                duration,
            };
        }
    }
    if let Some(mw) = lower.strip_prefix("microwave") {
        let raw_mw = &seg["microwave".len()..];
        let Some(val) = strip_double_dash_or_trailing_c(mw).and_then(|s| s.parse::<f64>().ok())
        else {
            return ReactionModifier::Raw(seg.to_owned());
        };
        let temp = TemperatureC::new(val).ok();
        return ReactionModifier::Temp(ReactionTemp::Microwave(ParsedValue::new(raw_mw, temp)));
    }
    if let Some(son) = SonicateSpec::parse(seg) {
        return ReactionModifier::Sonicate(son);
    }
    if let Some(ep) = parse_until_endpoint(seg) {
        return ReactionModifier::Until(ep);
    }
    if let Some(deliv) = ReactionDelivery::parse(seg) {
        return ReactionModifier::Delivery(deliv);
    }
    if let Some(dur) = parse_duration_spec(seg) {
        return ReactionModifier::Duration(dur);
    }
    if matches!(lower.as_str(), "roomtemp" | "rt") {
        return ReactionModifier::Temp(ReactionTemp::RoomTemp);
    }
    if lower == "reflux" {
        return ReactionModifier::Temp(ReactionTemp::Reflux);
    }
    if let Some(rest) = lower.strip_prefix("temp") {
        let raw_t = &seg["temp".len()..];
        if let Some(target) = ReactionTemp::parse_target(rest) {
            // Preserve original raw text casing/dashes
            return match target {
                ReactionTemp::Celsius(mut pv) => {
                    pv.raw = raw_t.to_owned();
                    ReactionModifier::Temp(ReactionTemp::Celsius(pv))
                }
                other => ReactionModifier::Temp(other),
            };
        }
    }
    ReactionModifier::Raw(seg.to_owned())
}

pub(super) fn parse_until_endpoint(seg: &str) -> Option<String> {
    let ep = seg.strip_prefix("until-")?;
    if ep.is_empty() {
        return None;
    }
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

fn parse_treat_parts(
    rest: &str,
) -> (
    String,
    Option<SonicateSpec>,
    Option<DurationSpec>,
    Option<String>,
) {
    let mut sonicate = None;
    let mut until_endpoint = None;
    let mut duration = None;
    let mut base_parts = Vec::new();

    for seg in rest.split('_') {
        if let Some(s) = SonicateSpec::parse(seg) {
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
    (base_parts.join("_"), sonicate, duration, until_endpoint)
}

/// Split a `WORKUP_...;` line into sequential workup tokens (`|`-separated).
#[must_use]
pub fn parse_workup_steps(line: &str) -> Vec<String> {
    let body = line
        .trim()
        .strip_prefix("WORKUP_")
        .unwrap_or(line.trim())
        .trim_end_matches(';');
    split_outside_quotes(body, '|')
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(super) fn parse_workup_step(line: &str) -> ParsedWorkupStep {
    let trimmed = line.trim();
    let (body, has_semicolon) = match trimmed
        .strip_prefix("WORKUP_")
        .and_then(|s| s.strip_suffix(';'))
    {
        Some(b) => (b, true),
        None => (trimmed.strip_prefix("WORKUP_").unwrap_or(trimmed), false),
    };

    let tokens = split_outside_quotes(body, '|')
        .into_iter()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|tok| WorkupToken {
            raw: tok.to_owned(),
            op: parse_workup_op(tok),
        })
        .collect();

    ParsedWorkupStep {
        has_semicolon,
        tokens,
    }
}

pub(super) fn is_allowed_workup_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c,
            '~' | '_' | '.' | '-' | '/' | '[' | ']' | '%' | ',' | '+' | '"' | '\'' | ':' | ' '
        )
}

pub(super) fn parse_workup_op(tok: &str) -> WorkupOp {
    let t = tok.trim();
    if let Some(note) = parse_note_token(t) {
        return WorkupOp::Note(note);
    }
    if !t.chars().all(is_allowed_workup_char) {
        return WorkupOp::Raw(t.to_owned());
    }
    if t == "none" {
        return WorkupOp::None;
    }
    if let Some(target_rest) = t.strip_prefix("cool-to-") {
        let (temp_raw, dur) = split_first_duration_spec(target_rest);
        let target = ReactionTemp::parse_target(temp_raw)
            .unwrap_or_else(|| ReactionTemp::Celsius(ParsedValue::new(temp_raw, None)));
        return WorkupOp::TempChange {
            is_cool: true,
            target,
            duration: dur,
        };
    }
    if let Some(target_rest) = t.strip_prefix("warm-to-") {
        let (temp_raw, dur) = split_first_duration_spec(target_rest);
        let target = ReactionTemp::parse_target(temp_raw)
            .unwrap_or_else(|| ReactionTemp::Celsius(ParsedValue::new(temp_raw, None)));
        return WorkupOp::TempChange {
            is_cool: false,
            target,
            duration: dur,
        };
    }
    if let Some(rest) = t.strip_prefix("quench-").or_else(|| t.strip_prefix("q-")) {
        let mut until = None;
        let mut core_parts = Vec::new();
        for seg in rest.split('_') {
            if let Some(clean) = parse_until_endpoint(seg) {
                until = Some(clean);
            } else {
                core_parts.push(seg);
            }
        }
        let core = core_parts.join("_");
        let (before_dur, duration) = split_first_duration_spec(&core);
        let (reagent, volume) = split_trailing_volume(before_dur);
        return WorkupOp::Quench {
            reagent: reagent.to_owned(),
            volume,
            duration,
            until,
        };
    }
    if let Some(rest) = t.strip_prefix("transfer-") {
        let (dest, volume) = split_trailing_volume(rest);
        return WorkupOp::Transfer {
            destination: dest.to_owned(),
            volume,
        };
    }
    if let Some(rest) = t.strip_prefix("dilute-") {
        let (solv, volume) = split_trailing_volume(rest);
        return WorkupOp::Dilute {
            solvent: solv.to_owned(),
            volume,
        };
    }
    if let Some(rest) = t.strip_prefix("partition-") {
        let phases = split_partition_phases(rest).map(|(a, b)| (a.to_owned(), b.to_owned()));
        return WorkupOp::Partition { phases };
    }
    if t == "extract" {
        return WorkupOp::Extract {
            solvent: None,
            volume: None,
            repeats: 1,
        };
    }
    if let Some(rest) = t
        .strip_prefix("extract-")
        .or_else(|| t.strip_prefix("ext-"))
    {
        let (before_x, repeats) = split_trailing_repeat(rest);
        let (solv, volume) = split_trailing_volume(before_x);
        return WorkupOp::Extract {
            solvent: Some(solv.to_owned()),
            volume,
            repeats,
        };
    }
    if let Some(rest) = t.strip_prefix("wash-").or_else(|| t.strip_prefix("w-")) {
        let (before_x, repeats) = split_trailing_repeat(rest);
        let (reag, volume) = split_trailing_volume(before_x);
        return WorkupOp::Wash {
            reagent: reag.to_owned(),
            volume,
            repeats,
        };
    }
    if t == "dry" {
        return WorkupOp::Dry(None);
    }
    if let Some(rest) = t.strip_prefix("dry-") {
        let clean = rest.split('_').next().unwrap_or("");
        return WorkupOp::Dry(Some(clean.to_owned()));
    }
    if matches!(t, "filter" | "filt") {
        return WorkupOp::Filter(None);
    }
    if let Some(rest) = t.strip_prefix("filter-") {
        return WorkupOp::Filter(Some(rest.to_owned()));
    }
    if matches!(t, "conc" | "con" | "concentrate" | "concentrated") {
        return WorkupOp::Concentrate(None);
    }
    if let Some(rest) = t.strip_prefix("conc-") {
        let spec = if let Some(az) = rest.strip_prefix("azeotrope-") {
            ConcentrateSpec::Azeotrope(parse_azeotrope_spec(az))
        } else {
            let temp = strip_double_dash_or_trailing_c(rest)
                .and_then(|s| s.parse::<f64>().ok())
                .and_then(|v| TemperatureC::new(v).ok());
            ConcentrateSpec::Temperature(ParsedValue::new(rest, temp))
        };
        return WorkupOp::Concentrate(Some(spec));
    }
    if let Some(rest) = t.strip_prefix("pHAdj-") {
        return WorkupOp::PhAdjust(rest.to_owned());
    }
    if t == "saltNaCl" {
        return WorkupOp::SaltNaCl;
    }
    if t == "charcoal" {
        return WorkupOp::Charcoal;
    }
    if let Some(rest) = t.strip_prefix("treat-") {
        let (target, sonicate, duration, until) = parse_treat_parts(rest);
        return WorkupOp::Treat {
            target,
            sonicate,
            duration,
            until,
        };
    }
    if let Some(rest) = t.strip_prefix("azeotrope-") {
        return WorkupOp::Azeotrope(parse_azeotrope_spec(rest));
    }
    if let Some(rest) = t.strip_prefix("triturate-") {
        return WorkupOp::Triturate(rest.to_owned());
    }
    if let Some(rest) = t.strip_prefix("precipitate-") {
        return WorkupOp::Precipitate(rest.to_owned());
    }
    if let Some(rest) = t.strip_prefix("store-") {
        let (place_raw, duration) = split_first_duration_spec(rest);
        return WorkupOp::Store {
            target: place_raw.to_owned(),
            duration,
        };
    }
    WorkupOp::Raw(t.to_owned())
}

fn parse_azeotrope_spec(rest: &str) -> AzeotropeSpec {
    let (before_x, repeats) = split_trailing_repeat(rest);
    let (solvent, temperature) = match before_x.rsplit_once('-') {
        Some((s, t))
            if t.ends_with(['C', 'c'])
                && t[..t.len() - 1]
                    .trim_start_matches('-')
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '.') =>
        {
            let parsed_t = strip_double_dash_or_trailing_c(t)
                .and_then(|n| n.parse::<f64>().ok())
                .and_then(|v| TemperatureC::new(v).ok());
            (s.to_owned(), Some(ParsedValue::new(t, parsed_t)))
        }
        _ => (before_x.to_owned(), None),
    };
    AzeotropeSpec {
        solvent,
        temperature,
        repeats,
    }
}

/// Parse a `PURIFICATION_...` line into [`PurificationInfo`].
#[must_use]
pub fn parse_purification(line: &str) -> PurificationInfo {
    parse_purification_step(line).info
}

pub(super) fn is_allowed_purification_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c,
            '~' | '_' | '.' | '-' | '/' | '[' | ']' | '%' | ':' | ',' | '"' | ' ' | '+'
        )
}

pub(super) fn is_workup_token_in_purification(tok: &str) -> bool {
    !tok.starts_with("product-")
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
}

fn parse_purification_yield_token(part: &str) -> Option<ParsedValue<Percent>> {
    let rest = part.trim().strip_prefix("yield-")?;
    let num_str = rest.strip_suffix('%')?.trim();
    if num_str.is_empty() {
        return None;
    }
    let val = num_str.parse::<f64>().ok()?;
    if !val.is_finite() {
        return None;
    }
    Some(ParsedValue::new(
        format!("{num_str}%"),
        Percent::new(val).ok(),
    ))
}

pub(super) fn parse_purification_step(line: &str) -> ParsedPurificationStep {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("PURIFICATION_").unwrap_or(trimmed);
    let body = split_outside_quotes(rest, ';')
        .into_iter()
        .next()
        .unwrap_or(rest);
    let mut tokens = Vec::new();
    let mut info = PurificationInfo::default();

    for part in split_outside_quotes(body, '|')
        .into_iter()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(note) = parse_note_token(part) {
            info.notes.push(note.clone());
            tokens.push(PurificationToken::Note(note));
            continue;
        }
        if !part.chars().all(is_allowed_purification_char) || is_workup_token_in_purification(part)
        {
            tokens.push(PurificationToken::Raw(part.to_owned()));
            continue;
        }
        if let Some(yld) = parse_purification_yield_token(part) {
            info.yield_pct = Some(yld.clone());
            tokens.push(PurificationToken::Yield(yld));
        } else if is_purification_method_token(part) {
            let method = classify_purification_method(part);
            info.method = Some(method.clone());
            tokens.push(PurificationToken::Method {
                raw: part.to_owned(),
                method,
            });
        } else if part.contains('/') && part.ends_with('%') {
            info.eluent = Some(part.to_owned());
            tokens.push(PurificationToken::Eluent(part.to_owned()));
        } else if part.contains('/') && part.contains('%') {
            // Lenient eluent fallback: decoder still renders, validator flags warning via Raw
            info.eluent = Some(part.to_owned());
            tokens.push(PurificationToken::Raw(part.to_owned()));
        } else if part.starts_with("load-") {
            let loading = classify_purification_loading(part);
            info.loading = Some(loading.clone());
            tokens.push(PurificationToken::Loading {
                raw: part.to_owned(),
                loading,
            });
        } else if let Some(app) = part.strip_prefix("product-") {
            info.appearance = Some(app.to_owned());
            tokens.push(PurificationToken::ProductAppearance(app.to_owned()));
        } else {
            if part.contains("HPLC") {
                // Lenient decoder fallback when HPLC isn't a prefix
                info.method = Some(PurificationMethod::PrepHplc(part.to_owned()));
            }
            tokens.push(PurificationToken::Raw(part.to_owned()));
        }
    }

    ParsedPurificationStep { tokens, info }
}

fn is_purification_method_token(tok: &str) -> bool {
    tok.starts_with("flash-")
        || tok.starts_with("cc-")
        || tok.starts_with("gravity-")
        || tok.starts_with("ptlc-")
        || tok.starts_with("recryst-")
        || tok.starts_with("triturate-")
        || tok.starts_with("distill")
        || tok.starts_with("dist-")
        || tok.starts_with("telescope-")
        || tok.starts_with("HPLC")
        || tok.starts_with("prepHPLC")
}

pub(super) fn classify_purification_method(raw: &str) -> PurificationMethod {
    let m = raw.trim();
    if m.starts_with("flash-") {
        PurificationMethod::Flash(m.to_owned())
    } else if m.starts_with("cc-") {
        PurificationMethod::Column(m.to_owned())
    } else if m.starts_with("gravity-") {
        PurificationMethod::GravityColumn(m.to_owned())
    } else if m.starts_with("ptlc-") {
        PurificationMethod::PrepTlc(m.to_owned())
    } else if m.starts_with("prepHPLC") || m.starts_with("HPLC") || m.contains("HPLC") {
        PurificationMethod::PrepHplc(m.to_owned())
    } else if let Some(solv) = m.strip_prefix("recryst-") {
        PurificationMethod::Recryst(solv.to_owned())
    } else if let Some(solv) = m.strip_prefix("triturate-") {
        PurificationMethod::Triturate(solv.to_owned())
    } else if m.starts_with("distill") || m.starts_with("dist-") {
        PurificationMethod::Distill(parse_distill_spec(m))
    } else if let Some(target) = m.strip_prefix("telescope-") {
        PurificationMethod::Telescope(target.to_owned())
    } else {
        PurificationMethod::Other(m.to_owned())
    }
}

fn parse_distill_spec(method: &str) -> DistillSpec {
    let lower = method.to_ascii_lowercase();
    let is_vacuum = lower.contains("vacuum")
        || lower.contains("vac")
        || lower.contains("mmhg")
        || lower.contains("torr")
        || lower.contains("mbar");

    if let Some(bp_pos) = method.find("-bp") {
        let bp_range = format_bp_range(&method[bp_pos + 3..]);
        return DistillSpec {
            raw: method.to_owned(),
            is_vacuum,
            bp_range: Some(bp_range),
            temperature: None,
            pressure: None,
        };
    }

    let mut temperature = None;
    let mut pressure = None;
    for seg in method.split('-').skip(1) {
        let seg_l = seg.to_ascii_lowercase();
        if matches!(
            seg_l.as_str(),
            "vacuum" | "vac" | "simple" | "fractional" | "shortpath" | "kugelrohr"
        ) {
            continue;
        }
        if let Some(unit_str) = ["mmhg", "torr", "mbar", "pa"]
            .iter()
            .find(|&&u| seg_l.ends_with(u) && seg_l.len() > u.len())
        {
            let num_str = &seg[..seg.len() - unit_str.len()];
            if let (Ok(val), Some(unit)) =
                (num_str.parse::<f64>(), PressureUnit::parse_suffix(unit_str))
            {
                if let Ok(p) = Pressure::new(val, unit) {
                    pressure = Some(p);
                    continue;
                }
            }
        }
        if seg.ends_with(['C', 'c'])
            && seg.len() >= 2
            && seg[..seg.len() - 1].chars().any(|c| c.is_ascii_digit())
        {
            let val = strip_double_dash_or_trailing_c(seg)
                .and_then(|s| s.parse::<f64>().ok())
                .and_then(|t| TemperatureC::new(t).ok());
            temperature = Some(ParsedValue::new(seg, val));
        }
    }

    DistillSpec {
        raw: method.to_owned(),
        is_vacuum,
        bp_range: None,
        temperature,
        pressure,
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

pub(super) fn classify_purification_loading(raw: &str) -> PurificationLoading {
    let target = raw.trim().strip_prefix("load-").unwrap_or(raw.trim());
    match target.to_ascii_lowercase().as_str() {
        "direct" => PurificationLoading::Direct,
        "dry" => PurificationLoading::Dry,
        "celite" => PurificationLoading::Celite,
        _ => PurificationLoading::Solvent(target.to_owned()),
    }
}

fn strip_note_tokens(body: &str, delim: char) -> String {
    let joiner = if delim == '+' { "+" } else { "|" };
    split_outside_quotes(body, delim)
        .into_iter()
        .map(str::trim)
        .filter(|p| !p.is_empty() && parse_note_token(p).is_none())
        .collect::<Vec<_>>()
        .join(joiner)
}

fn resolve_workup_solvent_key(
    raw: &str,
    reagents: &BTreeMap<String, ParsedReagentEntry>,
) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains('+') {
        let parts: Vec<String> = trimmed
            .split('+')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|p| {
                let k = p.trim_start_matches('~');
                reagents
                    .get(k)
                    .map(|e| e.name.clone())
                    .unwrap_or_else(|| k.to_owned())
            })
            .collect();
        return (!parts.is_empty()).then(|| parts.join(" + "));
    }
    let key = trimmed.trim_start_matches('~');
    let base_key = key.split("-x").next().unwrap_or(key);
    if is_solv_ref(base_key) || is_r_ref(base_key) {
        return reagents
            .get(base_key)
            .map(|e| e.name.clone())
            .or_else(|| Some(base_key.to_owned()));
    }
    Some(trimmed.to_owned())
}

/// Convert a parsed Protocol DSL v5.5/v5.6 document into a [`ProtocolIr`] so numeric
/// stoichiometry, yield, and solvent boiling-point checks can run deterministically.
#[must_use]
pub fn compact_dsl_to_protocol_ir(parsed: &ParsedDsl) -> ProtocolIr {
    let mut setup_info = SetupInfo::default();
    let mut has_setup = false;
    let mut any_sealed = false;
    let mut any_neat = false;
    let mut steps = Vec::new();
    let mut notes: Vec<ProtocolNote> = Vec::new();
    let mut max_temp_c: Option<f64> = None;
    let mut total_min: f64 = 0.0;
    let mut reflux = false;
    let mut current_section = ProtocolSection::Setup;
    let mut used_rxn_solvents: Vec<String> = Vec::new();
    let mut purif_yield: Option<ParsedValue<Percent>> = None;

    for step in &parsed.steps {
        match &step.tokens {
            DslStepTokens::Setup(setup_step) => {
                current_section = ProtocolSection::Setup;
                setup_info = setup_step.info.clone();
                has_setup = true;
                any_neat |= setup_step.info.neat;
                any_sealed |= setup_step.info.sealed
                    || matches!(
                        setup_step.info.vessel.to_ascii_lowercase().as_str(),
                        "bomb" | "parr" | "autoclave"
                    );
                let clean_setup = if setup_step.info.notes.is_empty() {
                    step.content.clone()
                } else {
                    let body = step
                        .content
                        .trim()
                        .strip_prefix("SETUP_")
                        .unwrap_or(&step.content);
                    let (body_no_semi, had_semi) = match body.strip_suffix(';') {
                        Some(b) => (b, true),
                        None => (body, false),
                    };
                    let stripped = strip_note_tokens(body_no_semi, '|');
                    if had_semi {
                        format!("SETUP_{stripped};")
                    } else {
                        format!("SETUP_{stripped}")
                    }
                };
                steps.push(StepSpec {
                    section: ProtocolSection::Setup,
                    op: StepOp::Note,
                    refs: Vec::new(),
                    solvent: None,
                    temperature_c: None,
                    duration_min: None,
                    details: Some(clean_setup),
                });
                for tok in &setup_step.tokens {
                    if let SetupToken::Note(text) = tok {
                        let step_index = steps.len();
                        steps.push(StepSpec {
                            section: ProtocolSection::Setup,
                            op: StepOp::Note,
                            refs: Vec::new(),
                            solvent: None,
                            temperature_c: None,
                            duration_min: None,
                            details: Some(text.clone()),
                        });
                        notes.push(ProtocolNote {
                            index: notes.len(),
                            step_index,
                            section: ProtocolSection::Setup,
                            text: text.clone(),
                        });
                    }
                }
            }
            DslStepTokens::Reaction(rxn_step) => {
                current_section = ProtocolSection::Reaction;
                let mut rxn_is_neat = setup_info.neat;
                let mut rxn_solvent: Option<String> = None;
                for phase in &rxn_step.phases {
                    for tok in &phase.tokens {
                        match tok {
                            ReactionToken::Neat { .. } => {
                                rxn_is_neat = true;
                                any_neat = true;
                            }
                            ReactionToken::SolventRef { solvent_refs, .. } => {
                                if rxn_solvent.is_none() {
                                    if let Some(first_key) = solvent_refs.first() {
                                        if let Some(entry) = parsed.reagents.get(first_key) {
                                            rxn_solvent = Some(entry.name.clone());
                                        }
                                    }
                                }
                            }
                            ReactionToken::ReagentRef { modifiers, .. }
                            | ReactionToken::IntermediateRef { modifiers, .. }
                            | ReactionToken::Crude { modifiers, .. }
                            | ReactionToken::ModifiersOnly { modifiers, .. }
                            | ReactionToken::Stock { modifiers, .. }
                            | ReactionToken::NamedReagent { modifiers, .. }
                            | ReactionToken::Reflux { modifiers, .. }
                                if modifiers
                                    .iter()
                                    .any(|m| matches!(m, ReactionModifier::Neat)) =>
                            {
                                rxn_is_neat = true;
                                any_neat = true;
                            }
                            _ => {}
                        }
                    }
                }
                let effective_rxn_solvent = if rxn_is_neat {
                    None
                } else {
                    rxn_solvent.clone()
                };
                if let Some(sol) = &effective_rxn_solvent {
                    if !used_rxn_solvents
                        .iter()
                        .any(|s| s.eq_ignore_ascii_case(sol))
                    {
                        used_rxn_solvents.push(sol.clone());
                    }
                }

                for phase in &rxn_step.phases {
                    if phase_is_inline_monitor(phase) {
                        continue;
                    }
                    let phase_notes: Vec<String> = phase
                        .tokens
                        .iter()
                        .filter_map(|t| match t {
                            ReactionToken::Note { text, .. } => Some(text.clone()),
                            _ => None,
                        })
                        .collect();
                    let has_non_note = phase
                        .tokens
                        .iter()
                        .any(|t| !matches!(t, ReactionToken::Note { .. }));

                    if has_non_note {
                        let (phase_reflux, phase_temp, phase_dur, refs) =
                            summarize_reaction_phase(phase);
                        if phase_reflux {
                            reflux = true;
                        }
                        if let Some(t) = phase_temp {
                            max_temp_c = Some(max_temp_c.map_or(t, |cur| cur.max(t)));
                        }
                        if let Some(mins) = phase_dur {
                            total_min += mins;
                        }
                        let clean_details = if phase_notes.is_empty() {
                            phase.raw.clone()
                        } else {
                            strip_note_tokens(&phase.raw, '+')
                        };
                        steps.push(StepSpec {
                            section: ProtocolSection::Reaction,
                            op: StepOp::Stir,
                            refs,
                            solvent: effective_rxn_solvent.clone(),
                            temperature_c: phase_temp,
                            duration_min: phase_dur,
                            details: Some(clean_details),
                        });
                    }
                    for text in phase_notes {
                        let step_index = steps.len();
                        steps.push(StepSpec {
                            section: ProtocolSection::Reaction,
                            op: StepOp::Note,
                            refs: Vec::new(),
                            solvent: None,
                            temperature_c: None,
                            duration_min: None,
                            details: Some(text.clone()),
                        });
                        notes.push(ProtocolNote {
                            index: notes.len(),
                            step_index,
                            section: ProtocolSection::Reaction,
                            text,
                        });
                    }
                }
            }
            DslStepTokens::Workup(wu_step) => {
                current_section = ProtocolSection::Workup;
                for tok in &wu_step.tokens {
                    if let WorkupOp::Note(text) = &tok.op {
                        let step_index = steps.len();
                        steps.push(StepSpec {
                            section: ProtocolSection::Workup,
                            op: StepOp::Note,
                            refs: Vec::new(),
                            solvent: None,
                            temperature_c: None,
                            duration_min: None,
                            details: Some(text.clone()),
                        });
                        notes.push(ProtocolNote {
                            index: notes.len(),
                            step_index,
                            section: ProtocolSection::Workup,
                            text: text.clone(),
                        });
                        continue;
                    }
                    let mut step_solvent: Option<String> = None;
                    let mut step_temp: Option<f64> = None;
                    let mut step_dur: Option<f64> = None;
                    let op = match &tok.op {
                        WorkupOp::None => continue,
                        WorkupOp::TempChange {
                            is_cool,
                            target,
                            duration,
                        } => {
                            step_temp = target.celsius();
                            step_dur = duration.as_ref().map(DurationSpec::total_minutes);
                            if *is_cool {
                                StepOp::Cool
                            } else {
                                StepOp::Heat
                            }
                        }
                        WorkupOp::Quench {
                            reagent, duration, ..
                        } => {
                            step_solvent = resolve_workup_solvent_key(reagent, &parsed.reagents);
                            step_dur = duration.as_ref().map(DurationSpec::total_minutes);
                            StepOp::Quench
                        }
                        WorkupOp::Extract { solvent, .. } => {
                            step_solvent = solvent
                                .as_deref()
                                .and_then(|s| resolve_workup_solvent_key(s, &parsed.reagents));
                            StepOp::Extract
                        }
                        WorkupOp::Dilute { solvent, .. } => {
                            step_solvent = resolve_workup_solvent_key(solvent, &parsed.reagents);
                            StepOp::Note
                        }
                        WorkupOp::Transfer { destination, .. } => {
                            if !matches!(
                                destination.to_ascii_lowercase().as_str(),
                                "sepfunnel" | "sep"
                            ) {
                                step_solvent =
                                    resolve_workup_solvent_key(destination, &parsed.reagents);
                            }
                            StepOp::Note
                        }
                        WorkupOp::Wash { reagent, .. } => {
                            step_solvent = resolve_workup_solvent_key(reagent, &parsed.reagents);
                            StepOp::Wash
                        }
                        WorkupOp::Dry(_) => StepOp::Dry,
                        WorkupOp::Filter(_) => StepOp::Filter,
                        WorkupOp::Concentrate(_) | WorkupOp::Azeotrope(_) => StepOp::Concentrate,
                        _ => StepOp::Note,
                    };
                    steps.push(StepSpec {
                        section: ProtocolSection::Workup,
                        op,
                        refs: Vec::new(),
                        solvent: step_solvent,
                        temperature_c: step_temp,
                        duration_min: step_dur,
                        details: Some(tok.raw.clone()),
                    });
                }
            }
            DslStepTokens::Purification(purif_step) => {
                current_section = ProtocolSection::Purification;
                if let Some(yld) = &purif_step.info.yield_pct {
                    purif_yield = Some(yld.clone());
                }
                let clean_purif = if purif_step.info.notes.is_empty() {
                    step.content.clone()
                } else {
                    let body = step
                        .content
                        .trim()
                        .strip_prefix("PURIFICATION_")
                        .unwrap_or(&step.content);
                    let stripped = strip_note_tokens(body, '|');
                    format!("PURIFICATION_{stripped}")
                };
                steps.push(StepSpec {
                    section: ProtocolSection::Purification,
                    op: StepOp::Purify,
                    refs: Vec::new(),
                    solvent: None,
                    temperature_c: None,
                    duration_min: None,
                    details: Some(clean_purif),
                });
                for tok in &purif_step.tokens {
                    if let PurificationToken::Note(text) = tok {
                        let step_index = steps.len();
                        steps.push(StepSpec {
                            section: ProtocolSection::Purification,
                            op: StepOp::Note,
                            refs: Vec::new(),
                            solvent: None,
                            temperature_c: None,
                            duration_min: None,
                            details: Some(text.clone()),
                        });
                        notes.push(ProtocolNote {
                            index: notes.len(),
                            step_index,
                            section: ProtocolSection::Purification,
                            text: text.clone(),
                        });
                    }
                }
            }
            DslStepTokens::Notes(notes_step) => {
                for text in &notes_step.notes {
                    let step_index = steps.len();
                    steps.push(StepSpec {
                        section: current_section,
                        op: StepOp::Note,
                        refs: Vec::new(),
                        solvent: None,
                        temperature_c: None,
                        duration_min: None,
                        details: Some(text.clone()),
                    });
                    notes.push(ProtocolNote {
                        index: notes.len(),
                        step_index,
                        section: current_section,
                        text: text.clone(),
                    });
                }
            }
        }
    }

    let mut reagents = Vec::new();
    let mut first_declared_solvent: Option<String> = None;

    let limiting_key = parsed
        .reagents
        .iter()
        .find(|(key, entry)| {
            !key.starts_with("solv")
                && entry
                    .equiv
                    .as_ref()
                    .and_then(ParsedValue::get)
                    .is_some_and(|e| (e.get() - 1.0).abs() < 1e-6)
        })
        .or_else(|| {
            parsed
                .reagents
                .iter()
                .find(|(key, _)| !key.starts_with("solv"))
        })
        .map(|(key, _)| key.clone());

    for (key, entry) in &parsed.reagents {
        let is_solvent = key.starts_with("solv");
        if is_solvent && first_declared_solvent.is_none() {
            first_declared_solvent = Some(entry.name.clone());
        }
        let equiv = entry
            .equiv
            .as_ref()
            .and_then(ParsedValue::get)
            .map(Equivalence::get);
        let mol_pct = entry
            .mol_pct
            .as_ref()
            .and_then(ParsedValue::get)
            .map(Percent::get);
        let mmol = entry
            .mmol
            .as_ref()
            .and_then(ParsedValue::get)
            .map(MolesMmol::get);
        let mass_mg = entry
            .amount
            .as_ref()
            .and_then(ParsedValue::get)
            .map(MassMg::get);
        let volume_ml = entry
            .volume
            .as_ref()
            .and_then(ParsedValue::get)
            .map(VolumeMl::get);
        let molarity_m = entry
            .concentration
            .as_ref()
            .and_then(ParsedValue::get)
            .map(MolarityM::get);

        let is_limiting = limiting_key.as_deref() == Some(key.as_str());
        let role = if is_solvent {
            ReactionRole::Solvent
        } else if is_limiting {
            ReactionRole::Starting
        } else if mol_pct.is_some() {
            ReactionRole::Catalyst
        } else {
            ReactionRole::Reagent
        };
        reagents.push(ReagentSpec {
            id: key.clone(),
            name: entry.name.clone(),
            role,
            formula: None,
            cas: None,
            mw_g_mol: None,
            density_g_ml: None,
            equivalents: equiv,
            mol_pct,
            mass_mg,
            volume_ml,
            mmol,
            molarity_m,
            limiting: is_limiting,
        });
    }

    for (key, entry) in &parsed.intermediates {
        reagents.push(ReagentSpec {
            id: key.clone(),
            name: entry.name.clone(),
            role: ReactionRole::Intermediate,
            formula: None,
            cas: None,
            mw_g_mol: None,
            density_g_ml: None,
            equivalents: entry
                .equiv
                .as_ref()
                .and_then(ParsedValue::get)
                .map(Equivalence::get),
            mol_pct: None,
            mass_mg: entry
                .amount
                .as_ref()
                .and_then(ParsedValue::get)
                .map(MassMg::get),
            volume_ml: entry
                .volume
                .as_ref()
                .and_then(ParsedValue::get)
                .map(VolumeMl::get),
            mmol: entry
                .mmol
                .as_ref()
                .and_then(ParsedValue::get)
                .map(MolesMmol::get),
            molarity_m: entry
                .concentration
                .as_ref()
                .and_then(ParsedValue::get)
                .map(MolarityM::get),
            limiting: false,
        });
    }

    if !parsed.product.is_empty() {
        reagents.push(ReagentSpec {
            id: "PRODUCT".to_owned(),
            name: parsed.product.clone(),
            role: ReactionRole::Product,
            formula: None,
            cas: None,
            mw_g_mol: None,
            density_g_ml: None,
            equivalents: None,
            mol_pct: None,
            mass_mg: parsed
                .product_amount
                .as_ref()
                .and_then(ParsedValue::get)
                .map(MassMg::get),
            volume_ml: None,
            mmol: None,
            molarity_m: None,
            limiting: false,
        });
    }

    let atmosphere = setup_info
        .atmosphere
        .as_ref()
        .map_or(Atmosphere::Air, SetupAtmosphere::to_ir_atmosphere);

    let vessel_desc = if has_setup {
        let base = lookup_vessel_phrase(&setup_info.vessel).unwrap_or(&setup_info.vessel);
        Some(base.to_owned())
    } else {
        None
    };

    let primary_solvent = if any_neat && used_rxn_solvents.is_empty() {
        None
    } else if used_rxn_solvents.len() > 1 {
        // Multi-pot protocol with distinct solvents: per-step solvents govern boiling-point checks.
        None
    } else {
        used_rxn_solvents
            .into_iter()
            .next()
            .or(first_declared_solvent)
    };

    let effective_yield_pct = parsed.product_yield.as_ref().or(purif_yield.as_ref());
    let isolated_yield = if parsed.product_amount.is_some() || effective_yield_pct.is_some() {
        Some(YieldSpec {
            product_id: (!parsed.product.is_empty()).then(|| "PRODUCT".to_owned()),
            isolated_mg: parsed
                .product_amount
                .as_ref()
                .and_then(ParsedValue::get)
                .map(MassMg::get),
            isolated_pct: effective_yield_pct.and_then(|pv| {
                pv.get()
                    .map(Percent::get)
                    .or_else(|| parse_percent_raw_f64(&pv.raw))
            }),
            purity_pct: None,
        })
    } else {
        None
    };

    ProtocolIr {
        schema_version: SCHEMA_VERSION.to_owned(),
        title: if parsed.product.is_empty() {
            "Protocol DSL v5.5 Protocol".to_owned()
        } else {
            format!("Synthesis of {}", parsed.product)
        },
        vessel: vessel_desc,
        conditions: ConditionSpec {
            temperature_c: max_temp_c.or(Some(23.0)),
            duration_min: (total_min > 0.0).then_some(total_min),
            atmosphere: Some(atmosphere),
            solvent: primary_solvent,
            neat: any_neat,
            reflux,
            sealed: any_sealed,
        },
        reagents,
        steps,
        notes,
        isolated_yield,
    }
}

pub(super) fn phase_is_inline_monitor(phase: &ReactionPhase) -> bool {
    phase.tokens.len() == 1 && matches!(phase.tokens[0], ReactionToken::Monitor { .. })
}

fn summarize_reaction_phase(
    phase: &ReactionPhase,
) -> (bool, Option<f64>, Option<f64>, Vec<String>) {
    let mut reflux = false;
    let mut temp_c: Option<f64> = None;
    let mut duration_min: Option<f64> = None;
    let mut refs = Vec::new();

    for tok in &phase.tokens {
        match tok {
            ReactionToken::Reflux { modifiers, .. } => {
                reflux = true;
                extract_from_modifiers(modifiers, &mut reflux, &mut temp_c, &mut duration_min);
            }
            ReactionToken::Electrochem { temp, duration, .. } => {
                if let Some(t) = temp.as_ref().and_then(ReactionTemp::celsius) {
                    if temp_c.is_none() {
                        temp_c = Some(t);
                    }
                }
                if duration_min.is_none() {
                    duration_min = duration.as_ref().map(DurationSpec::total_minutes);
                }
            }
            ReactionToken::TempChange {
                target, duration, ..
            } => {
                if let Some(t) = target.as_ref().and_then(ReactionTemp::celsius) {
                    if temp_c.is_none() {
                        temp_c = Some(t);
                    }
                }
                if matches!(target, Some(ReactionTemp::Reflux)) {
                    reflux = true;
                }
                if duration_min.is_none() {
                    duration_min = duration.as_ref().map(DurationSpec::total_minutes);
                }
            }
            ReactionToken::Photochem { duration, .. }
            | ReactionToken::Sparge { duration, .. }
            | ReactionToken::Quench { duration, .. } => {
                if duration_min.is_none() {
                    duration_min = duration.as_ref().map(DurationSpec::total_minutes);
                }
            }
            ReactionToken::Treat {
                sonicate, duration, ..
            } => {
                if duration_min.is_none() {
                    duration_min = duration
                        .as_ref()
                        .map(DurationSpec::total_minutes)
                        .or_else(|| sonicate.as_ref().and_then(SonicateSpec::total_minutes));
                }
            }
            ReactionToken::ModifiersOnly { modifiers, .. }
            | ReactionToken::Neat { modifiers, .. } => {
                extract_from_modifiers(modifiers, &mut reflux, &mut temp_c, &mut duration_min);
            }
            ReactionToken::Stock {
                bracket, modifiers, ..
            } => {
                if let Some(b) = bracket {
                    if is_r_ref(&b.reagent_ref) {
                        refs.push(b.reagent_ref.clone());
                    }
                }
                extract_from_modifiers(modifiers, &mut reflux, &mut temp_c, &mut duration_min);
            }
            ReactionToken::ReagentRef {
                reagent_ref,
                modifiers,
                ..
            } => {
                refs.push(reagent_ref.clone());
                extract_from_modifiers(modifiers, &mut reflux, &mut temp_c, &mut duration_min);
            }
            ReactionToken::IntermediateRef {
                intermediate_ref,
                modifiers,
                ..
            } => {
                refs.push(intermediate_ref.clone());
                extract_from_modifiers(modifiers, &mut reflux, &mut temp_c, &mut duration_min);
            }
            ReactionToken::SolventRef { modifiers, .. }
            | ReactionToken::Crude { modifiers, .. }
            | ReactionToken::NamedReagent { modifiers, .. } => {
                extract_from_modifiers(modifiers, &mut reflux, &mut temp_c, &mut duration_min);
            }
            _ => {}
        }
    }

    (reflux, temp_c, duration_min, refs)
}

fn extract_from_modifiers(
    modifiers: &[ReactionModifier],
    reflux: &mut bool,
    temp_c: &mut Option<f64>,
    duration_min: &mut Option<f64>,
) {
    for m in modifiers {
        match m {
            ReactionModifier::Temp(ReactionTemp::Reflux) => *reflux = true,
            ReactionModifier::Temp(t) => {
                if temp_c.is_none() {
                    *temp_c = t.celsius();
                }
            }
            ReactionModifier::TempChange {
                target, duration, ..
            } => {
                if temp_c.is_none() {
                    *temp_c = target.celsius();
                }
                if duration_min.is_none() {
                    *duration_min = duration.as_ref().map(DurationSpec::total_minutes);
                }
            }
            ReactionModifier::Duration(d) => {
                if duration_min.is_none() {
                    *duration_min = Some(d.total_minutes());
                }
            }
            ReactionModifier::Sonicate(s) if duration_min.is_none() => {
                *duration_min = s.total_minutes();
            }
            _ => {}
        }
    }
}

pub(super) fn is_intermediate_key(key: &str) -> bool {
    if key == "INTERMEDIATE" || key == "INT" {
        return true;
    }
    if let Some(rest) = key.strip_prefix("INTERMEDIATE") {
        return is_bare_digits(rest);
    }
    if let Some(rest) = key.strip_prefix("INT") {
        return is_bare_digits(rest);
    }
    false
}

pub(super) fn is_reagent_header_key(key: &str) -> bool {
    if key == "PRODUCT" || key == "solv" || is_intermediate_key(key) {
        return true;
    }
    if let Some(rest) = key.strip_prefix('R') {
        return !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit());
    }
    if let Some(rest) = key.strip_prefix("solv") {
        return !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit());
    }
    false
}

pub(super) fn split_trailing_amounts(val: &str) -> (&str, Option<&str>) {
    let trimmed = val.trim();
    if !trimmed.ends_with(')') {
        return (trimmed, None);
    }
    let Some(open) = trimmed.rfind('(') else {
        return (trimmed, None);
    };
    let inside = &trimmed[open + 1..trimmed.len() - 1];
    let looks_like_amounts = inside.split(',').any(|p| {
        let part = p.trim();
        let Some((_, _, _, unit)) = split_signed_num_and_rest(part) else {
            return false;
        };
        let u = unit.to_ascii_lowercase();
        matches!(
            u.as_str(),
            "mg" | "g"
                | "kg"
                | "ug"
                | "\u{00B5}g"
                | "\u{03BC}g"
                | "ml"
                | "l"
                | "ul"
                | "\u{00B5}l"
                | "\u{03BC}l"
                | "mmol"
                | "mol"
                | "equiv"
                | "eq."
                | "eq"
                | "m"
                | "%"
                | "wt%"
                | "mol%"
        ) || u
            .strip_prefix("m in ")
            .is_some_and(|s| !s.trim().is_empty())
            || u.strip_prefix("wt% in ")
                .is_some_and(|s| !s.trim().is_empty())
    });
    if looks_like_amounts && open > 0 {
        (trimmed[..open].trim(), Some(&trimmed[open..]))
    } else {
        (trimmed, None)
    }
}

fn parse_product_amounts_inner(
    amounts_raw: &str,
) -> (
    Option<ParsedValue<MassMg>>,
    Option<ParsedValue<Percent>>,
    Vec<String>,
) {
    let inner = amounts_raw
        .trim()
        .strip_prefix('(')
        .unwrap_or(amounts_raw.trim());
    let inner = inner.strip_suffix(')').unwrap_or(inner);
    let mut amount = None;
    let mut yield_pct = None;
    let mut non_positive = Vec::new();

    for part in inner.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if let Some(pct) = part.strip_suffix('%') {
            let num = pct.trim();
            if let Ok(v) = num.parse::<f64>() {
                if v < 0.0 {
                    non_positive.push(part.to_owned());
                }
                yield_pct = Some(ParsedValue::new(format!("{num}%"), Percent::new(v).ok()));
                continue;
            }
        }
        if let Some((_, _, signed_val, unit)) = split_signed_num_and_rest(part) {
            let u = unit.to_ascii_lowercase();
            if matches!(
                u.as_str(),
                "mg" | "g" | "kg" | "\u{00B5}g" | "\u{03BC}g" | "ug"
            ) {
                let mg = match u.as_str() {
                    "mg" => signed_val,
                    "g" => signed_val * 1000.0,
                    "kg" => signed_val * 1_000_000.0,
                    _ => signed_val * 0.001,
                };
                if signed_val <= 0.0 {
                    non_positive.push(part.to_owned());
                }
                amount = Some(ParsedValue::new(part, MassMg::new(mg).ok()));
            } else if matches!(u.as_str(), "ml" | "l" | "\u{00B5}l" | "\u{03BC}l" | "ul") {
                if signed_val <= 0.0 {
                    non_positive.push(part.to_owned());
                }
                amount = Some(ParsedValue::new(part, None));
            } else if signed_val <= 0.0 {
                non_positive.push(part.to_owned());
            }
        }
    }
    (amount, yield_pct, non_positive)
}

pub(super) fn parse_percent_raw_f64(raw: &str) -> Option<f64> {
    raw.trim()
        .strip_suffix('%')
        .map(str::trim)
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

fn split_signed_num_and_rest(s: &str) -> Option<(bool, &str, f64, &str)> {
    let trimmed = s.trim();
    let (is_neg, abs) = if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest.trim())
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest.trim())
    } else {
        (false, trimmed)
    };
    let (num, unit) = split_num_and_rest(abs)?;
    let mag = num.parse::<f64>().ok()?;
    let signed = if is_neg { -mag } else { mag };
    Some((is_neg, num, signed, unit))
}

pub(super) fn split_num_and_rest(s: &str) -> Option<(&str, &str)> {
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
    let num = &s[..i];
    let rest = s[i..].trim();
    if rest.is_empty() {
        return None;
    }
    Some((num, rest))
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

fn strip_double_dash_or_trailing_c(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let no_unit = if trimmed
        .strip_suffix(['C', 'c'])
        .is_some_and(|prefix| prefix.chars().last().is_some_and(|c| c.is_ascii_digit()))
    {
        &trimmed[..trimmed.len() - 1]
    } else {
        trimmed
    };
    if let Some(rest) = no_unit.strip_prefix("--") {
        if !rest.is_empty() && !rest.starts_with('-') {
            return Some(format!("-{rest}"));
        }
    }
    Some(no_unit.to_owned())
}

fn split_first_duration_spec(s: &str) -> (&str, Option<DurationSpec>) {
    let mut offset = 0usize;
    for seg in s.split('_') {
        if let Some(spec) = parse_duration_spec(seg) {
            let prefix = if offset > 0 { &s[..offset - 1] } else { "" };
            return (prefix, Some(spec));
        }
        offset += seg.len() + 1;
    }
    (s, None)
}

fn split_trailing_repeat(s: &str) -> (&str, u64) {
    if let Some((head, tail)) = s.rsplit_once("-x") {
        if let Ok(n) = tail.parse::<u64>() {
            return (head, n);
        }
    }
    (s, 1)
}

fn split_trailing_volume(s: &str) -> (&str, Option<ParsedValue<VolumeMl>>) {
    if let Some((head, tail)) = s.rsplit_once('-') {
        let lower = tail.to_ascii_lowercase();
        let parsed_ml = if let Some(num) = lower.strip_suffix("ml") {
            num.parse::<f64>().ok()
        } else if let Some(num) = lower
            .strip_suffix("\u{00B5}l")
            .or_else(|| lower.strip_suffix("ul"))
        {
            num.parse::<f64>().ok().map(|v| v * 0.001)
        } else if let Some(num) = lower.strip_suffix('l') {
            num.parse::<f64>().ok().map(|v| v * 1000.0)
        } else {
            None
        };
        if let Some(ml) = parsed_ml {
            return (
                head,
                Some(ParsedValue::new(
                    format_volume_token(tail),
                    VolumeMl::new(ml).ok(),
                )),
            );
        }
    }
    (s, None)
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

pub(super) fn is_r_ref(s: &str) -> bool {
    s.strip_prefix('R').is_some_and(is_bare_digits)
}

pub(super) fn is_solv_ref(s: &str) -> bool {
    s == "solv" || s.strip_prefix("solv").is_some_and(is_bare_digits)
}

pub(super) fn is_bare_digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

fn is_decimal_number(s: &str) -> bool {
    s.split_once('.')
        .is_some_and(|(a, b)| is_bare_digits(a) && is_bare_digits(b))
}

fn is_digits_or_decimal(s: &str) -> bool {
    is_bare_digits(s) || is_decimal_number(s)
}

fn is_signed_number(s: &str) -> bool {
    let rest = s.strip_prefix('-').unwrap_or(s);
    is_bare_digits(rest) || is_decimal_number(rest)
}

fn is_duration_modifier(p: &str) -> bool {
    if p == "overnight" {
        return true;
    }
    if let Some(rest) = p.strip_prefix("stir") {
        let num = rest
            .strip_suffix("min")
            .or_else(|| rest.strip_suffix("hr"))
            .or_else(|| rest.strip_suffix('h'))
            .or_else(|| rest.strip_suffix("days"))
            .or_else(|| rest.strip_suffix("day"))
            .unwrap_or(rest);
        return is_digits_or_decimal(num);
    }
    if let Some(rest) = p.strip_prefix("sonicate") {
        if rest.is_empty() || rest.starts_with("-until-") || rest == "-homog" {
            return true;
        }
        let num = rest.strip_suffix("min").unwrap_or(rest);
        return is_digits_or_decimal(num);
    }
    if let Some(rest) = p.strip_prefix("until-") {
        return !rest.is_empty();
    }
    false
}
