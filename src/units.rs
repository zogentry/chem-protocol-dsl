use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum ConversionError {
    NonFinite {
        unit: &'static str,
        value: f64,
    },
    Negative {
        unit: &'static str,
        value: f64,
    },
    NonPositive {
        unit: &'static str,
        value: f64,
    },
    BelowAbsoluteZero {
        celsius: f64,
    },
    OutOfRange {
        unit: &'static str,
        min: f64,
        max: f64,
        value: f64,
    },
}

impl fmt::Display for ConversionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite { unit, value } => write!(f, "{unit} must be finite (got {value})"),
            Self::Negative { unit, value } => {
                write!(f, "{unit} must be non-negative (got {value})")
            }
            Self::NonPositive { unit, value } => {
                write!(f, "{unit} must be strictly positive (got {value})")
            }
            Self::BelowAbsoluteZero { celsius } => {
                write!(
                    f,
                    "temperature {celsius} °C is below absolute zero (-273.15 °C)"
                )
            }
            Self::OutOfRange {
                unit,
                min,
                max,
                value,
            } => {
                write!(f, "{unit} must be within [{min}, {max}] (got {value})")
            }
        }
    }
}

impl std::error::Error for ConversionError {}

macro_rules! non_negative_unit {
    ($name:ident, $label:expr, $allow_zero:expr) => {
        #[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
        pub struct $name(f64);

        impl $name {
            pub fn new(value: f64) -> Result<Self, ConversionError> {
                if !value.is_finite() {
                    return Err(ConversionError::NonFinite {
                        unit: $label,
                        value,
                    });
                }
                if $allow_zero {
                    if value < 0.0 {
                        return Err(ConversionError::Negative {
                            unit: $label,
                            value,
                        });
                    }
                } else if value <= 0.0 {
                    return Err(ConversionError::NonPositive {
                        unit: $label,
                        value,
                    });
                }
                Ok(Self(value))
            }

            #[inline]
            pub fn get(self) -> f64 {
                self.0
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_f64(self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let value = f64::deserialize(deserializer)?;
                Self::new(value).map_err(serde::de::Error::custom)
            }
        }
    };
}

non_negative_unit!(MassMg, "mass_mg", true);
non_negative_unit!(VolumeMl, "volume_ml", true);
non_negative_unit!(MolesMmol, "moles_mmol", true);
non_negative_unit!(Equivalence, "equivalents", true);
non_negative_unit!(MolarityM, "molarity_M", false);
non_negative_unit!(DensityGPerMl, "density_g_per_ml", false);
non_negative_unit!(MolarMassGPerMol, "molar_mass_g_per_mol", false);

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct TemperatureC(f64);

impl TemperatureC {
    pub const ABSOLUTE_ZERO_C: f64 = -273.15;

    pub fn new(celsius: f64) -> Result<Self, ConversionError> {
        if !celsius.is_finite() {
            return Err(ConversionError::NonFinite {
                unit: "temperature_c",
                value: celsius,
            });
        }
        if celsius < Self::ABSOLUTE_ZERO_C {
            return Err(ConversionError::BelowAbsoluteZero { celsius });
        }
        Ok(Self(celsius))
    }

    #[inline]
    pub fn get(self) -> f64 {
        self.0
    }
}

impl Serialize for TemperatureC {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f64(self.0)
    }
}

impl<'de> Deserialize<'de> for TemperatureC {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = f64::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Percent(f64);

impl Percent {
    pub fn new(value: f64) -> Result<Self, ConversionError> {
        if !value.is_finite() {
            return Err(ConversionError::NonFinite {
                unit: "percent",
                value,
            });
        }
        if !(0.0..=100.0).contains(&value) {
            return Err(ConversionError::OutOfRange {
                unit: "percent",
                min: 0.0,
                max: 100.0,
                value,
            });
        }
        Ok(Self(value))
    }

    #[inline]
    pub fn get(self) -> f64 {
        self.0
    }
}

impl Serialize for Percent {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f64(self.0)
    }
}

impl<'de> Deserialize<'de> for Percent {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = f64::deserialize(deserializer)?;
        Self::new(value).map_err(serde::de::Error::custom)
    }
}

/// Physical measurement parsed with an explicit unit.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "unit", content = "value", rename_all = "snake_case")]
pub enum Quantity {
    Mg(f64),
    G(f64),
    Kg(f64),
    Ul(f64),
    Ml(f64),
    L(f64),
    Mmol(f64),
    Mol(f64),
}

impl Quantity {
    pub fn to_mg(self) -> Option<f64> {
        match self {
            Self::Mg(v) => Some(v),
            Self::G(v) => Some(v * 1000.0),
            Self::Kg(v) => Some(v * 1_000_000.0),
            _ => None,
        }
    }

    pub fn to_ml(self) -> Option<f64> {
        match self {
            Self::Ul(v) => Some(v * 0.001),
            Self::Ml(v) => Some(v),
            Self::L(v) => Some(v * 1000.0),
            _ => None,
        }
    }

    pub fn to_mmol(self) -> Option<f64> {
        match self {
            Self::Mmol(v) => Some(v),
            Self::Mol(v) => Some(v * 1000.0),
            _ => None,
        }
    }

    pub fn raw_value(self) -> f64 {
        match self {
            Self::Mg(v)
            | Self::G(v)
            | Self::Kg(v)
            | Self::Ul(v)
            | Self::Ml(v)
            | Self::L(v)
            | Self::Mmol(v)
            | Self::Mol(v) => v,
        }
    }

    pub fn unit_suffix(self) -> &'static str {
        match self {
            Self::Mg(_) => "mg",
            Self::G(_) => "g",
            Self::Kg(_) => "kg",
            Self::Ul(_) => "uL",
            Self::Ml(_) => "mL",
            Self::L(_) => "L",
            Self::Mmol(_) => "mmol",
            Self::Mol(_) => "mol",
        }
    }
}

impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {}",
            format_compact_f64(self.raw_value()),
            self.unit_suffix()
        )
    }
}

pub fn format_compact_f64(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 && v.abs() < 1e12 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.4}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// Supported pressure units across high-pressure reactors and vacuum distillation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PressureUnit {
    Psi,
    Bar,
    Atm,
    MmHg,
    Torr,
    Mbar,
    Pa,
}

impl PressureUnit {
    #[must_use]
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Psi => "psi",
            Self::Bar => "bar",
            Self::Atm => "atm",
            Self::MmHg => "mmHg",
            Self::Torr => "torr",
            Self::Mbar => "mbar",
            Self::Pa => "Pa",
        }
    }

    #[must_use]
    pub fn parse_suffix(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "psi" => Some(Self::Psi),
            "bar" => Some(Self::Bar),
            "atm" => Some(Self::Atm),
            "mmhg" => Some(Self::MmHg),
            "torr" => Some(Self::Torr),
            "mbar" => Some(Self::Mbar),
            "pa" => Some(Self::Pa),
            _ => None,
        }
    }
}

/// Validated non-negative physical pressure preserving its original unit.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Pressure {
    value: f64,
    unit: PressureUnit,
}

#[derive(Deserialize)]
struct RawPressure {
    value: f64,
    unit: PressureUnit,
}

impl<'de> Deserialize<'de> for Pressure {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RawPressure::deserialize(deserializer)?;
        Self::new(raw.value, raw.unit).map_err(serde::de::Error::custom)
    }
}

impl Pressure {
    pub fn new(value: f64, unit: PressureUnit) -> Result<Self, ConversionError> {
        if !value.is_finite() {
            return Err(ConversionError::NonFinite {
                unit: "pressure",
                value,
            });
        }
        if value < 0.0 {
            return Err(ConversionError::Negative {
                unit: "pressure",
                value,
            });
        }
        Ok(Self { value, unit })
    }

    #[inline]
    #[must_use]
    pub fn value(self) -> f64 {
        self.value
    }

    #[inline]
    #[must_use]
    pub fn unit(self) -> PressureUnit {
        self.unit
    }

    #[must_use]
    pub fn to_bar(self) -> f64 {
        match self.unit {
            PressureUnit::Bar => self.value,
            PressureUnit::Psi => self.value * 0.068_947_572_9,
            PressureUnit::Atm => self.value * 1.013_25,
            PressureUnit::MmHg | PressureUnit::Torr => self.value * (1.013_25 / 760.0),
            PressureUnit::Mbar => self.value * 0.001,
            PressureUnit::Pa => self.value * 1e-5,
        }
    }

    #[must_use]
    pub fn to_atm(self) -> f64 {
        self.to_bar() / 1.013_25
    }

    #[must_use]
    pub fn to_psi(self) -> f64 {
        self.to_bar() / 0.068_947_572_9
    }

    #[must_use]
    pub fn to_mmhg(self) -> f64 {
        self.to_atm() * 760.0
    }

    /// Parse a compact pressure token such as `"50psi"`, `"3 bar"`, or `"10mmHg"`.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        let bytes = trimmed.as_bytes();
        let mut idx = 0;
        let mut seen_digit = false;
        if idx < bytes.len() && (bytes[idx] == b'-' || bytes[idx] == b'+') {
            idx += 1;
        }
        while idx < bytes.len() && (bytes[idx].is_ascii_digit() || bytes[idx] == b'.') {
            if bytes[idx].is_ascii_digit() {
                seen_digit = true;
            }
            idx += 1;
        }
        if !seen_digit {
            return None;
        }
        let num = trimmed[..idx].parse::<f64>().ok()?;
        let unit = PressureUnit::parse_suffix(&trimmed[idx..])?;
        Self::new(num, unit).ok()
    }
}

impl fmt::Display for Pressure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {}",
            format_compact_f64(self.value),
            self.unit.suffix()
        )
    }
}
