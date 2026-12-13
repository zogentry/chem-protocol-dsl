/// IUPAC atomic weights used to verify chemical formulas and stoichiometry offline.
pub const ATOMIC_WEIGHTS: &[(&str, f64)] = &[
    ("H", 1.008),
    ("He", 4.0026),
    ("Li", 6.94),
    ("Be", 9.0122),
    ("B", 10.81),
    ("C", 12.011),
    ("N", 14.007),
    ("O", 15.999),
    ("F", 18.998),
    ("Ne", 20.18),
    ("Na", 22.99),
    ("Mg", 24.305),
    ("Al", 26.982),
    ("Si", 28.085),
    ("P", 30.974),
    ("S", 32.06),
    ("Cl", 35.45),
    ("Ar", 39.948),
    ("K", 39.098),
    ("Ca", 40.078),
    ("Sc", 44.956),
    ("Ti", 47.867),
    ("V", 50.942),
    ("Cr", 51.996),
    ("Mn", 54.938),
    ("Fe", 55.845),
    ("Co", 58.933),
    ("Ni", 58.693),
    ("Cu", 63.546),
    ("Zn", 65.38),
    ("Ga", 69.723),
    ("Ge", 72.63),
    ("As", 74.922),
    ("Se", 78.971),
    ("Br", 79.904),
    ("Kr", 83.798),
    ("Rb", 85.468),
    ("Sr", 87.62),
    ("Y", 88.906),
    ("Zr", 91.224),
    ("Nb", 92.906),
    ("Mo", 95.95),
    ("Ru", 101.07),
    ("Rh", 102.91),
    ("Pd", 106.42),
    ("Ag", 107.87),
    ("Cd", 112.41),
    ("In", 114.82),
    ("Sn", 118.71),
    ("Sb", 121.76),
    ("Te", 127.6),
    ("I", 126.904),
    ("Xe", 131.29),
    ("Cs", 132.91),
    ("Ba", 137.33),
    ("La", 138.91),
    ("Ce", 140.12),
    ("Nd", 144.24),
    ("Sm", 150.36),
    ("Eu", 151.96),
    ("Gd", 157.25),
    ("Yb", 173.05),
    ("Hf", 178.49),
    ("Ta", 180.95),
    ("W", 183.84),
    ("Re", 186.21),
    ("Os", 190.23),
    ("Ir", 192.22),
    ("Pt", 195.08),
    ("Au", 196.97),
    ("Hg", 200.59),
    ("Tl", 204.38),
    ("Pb", 207.2),
    ("Bi", 208.98),
    ("D", 2.014),
];

pub fn atomic_weight(symbol: &str) -> Option<f64> {
    ATOMIC_WEIGHTS
        .iter()
        .find(|(s, _)| *s == symbol)
        .map(|(_, w)| *w)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SolventEntry {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub boiling_point_c: i16,
    pub freezing_point_c: i16,
}

/// Curated reference catalog of 44 laboratory solvents with standard atmospheric boiling points.
pub const SOLVENT_CATALOG: &[SolventEntry] = &[
    SolventEntry {
        name: "water",
        aliases: &["h2o", "deionized water"],
        boiling_point_c: 100,
        freezing_point_c: 0,
    },
    SolventEntry {
        name: "methanol",
        aliases: &["meoh"],
        boiling_point_c: 65,
        freezing_point_c: -98,
    },
    SolventEntry {
        name: "ethanol",
        aliases: &["etoh"],
        boiling_point_c: 78,
        freezing_point_c: -114,
    },
    SolventEntry {
        name: "isopropanol",
        aliases: &["ipa", "2-propanol", "iproh"],
        boiling_point_c: 82,
        freezing_point_c: -89,
    },
    SolventEntry {
        name: "1-propanol",
        aliases: &["n-propanol"],
        boiling_point_c: 97,
        freezing_point_c: -126,
    },
    SolventEntry {
        name: "1-butanol",
        aliases: &["n-butanol", "buoh"],
        boiling_point_c: 118,
        freezing_point_c: -90,
    },
    SolventEntry {
        name: "tert-butanol",
        aliases: &["t-buoh", "tbuoh"],
        boiling_point_c: 82,
        freezing_point_c: 25,
    },
    SolventEntry {
        name: "acetone",
        aliases: &["me2co"],
        boiling_point_c: 56,
        freezing_point_c: -95,
    },
    SolventEntry {
        name: "2-butanone",
        aliases: &["mek", "methyl ethyl ketone"],
        boiling_point_c: 80,
        freezing_point_c: -86,
    },
    SolventEntry {
        name: "ethyl acetate",
        aliases: &["etoac", "ea"],
        boiling_point_c: 77,
        freezing_point_c: -84,
    },
    SolventEntry {
        name: "isopropyl acetate",
        aliases: &["ipoac"],
        boiling_point_c: 89,
        freezing_point_c: -73,
    },
    SolventEntry {
        name: "diethyl ether",
        aliases: &["et2o", "ether"],
        boiling_point_c: 35,
        freezing_point_c: -116,
    },
    SolventEntry {
        name: "mtbe",
        aliases: &["tert-butyl methyl ether"],
        boiling_point_c: 55,
        freezing_point_c: -109,
    },
    SolventEntry {
        name: "cpme",
        aliases: &["cyclopentyl methyl ether"],
        boiling_point_c: 106,
        freezing_point_c: -140,
    },
    SolventEntry {
        name: "2-methf",
        aliases: &["2-methyltetrahydrofuran", "2-me-thf"],
        boiling_point_c: 80,
        freezing_point_c: -136,
    },
    SolventEntry {
        name: "thf",
        aliases: &["tetrahydrofuran"],
        boiling_point_c: 66,
        freezing_point_c: -108,
    },
    SolventEntry {
        name: "1,4-dioxane",
        aliases: &["dioxane"],
        boiling_point_c: 101,
        freezing_point_c: 12,
    },
    SolventEntry {
        name: "dme",
        aliases: &["1,2-dimethoxyethane", "glyme"],
        boiling_point_c: 85,
        freezing_point_c: -58,
    },
    SolventEntry {
        name: "diglyme",
        aliases: &[],
        boiling_point_c: 162,
        freezing_point_c: -64,
    },
    SolventEntry {
        name: "dcm",
        aliases: &["dichloromethane", "ch2cl2", "methylene chloride"],
        boiling_point_c: 40,
        freezing_point_c: -97,
    },
    SolventEntry {
        name: "chloroform",
        aliases: &["chcl3"],
        boiling_point_c: 61,
        freezing_point_c: -64,
    },
    SolventEntry {
        name: "dce",
        aliases: &["1,2-dichloroethane"],
        boiling_point_c: 84,
        freezing_point_c: -35,
    },
    SolventEntry {
        name: "chlorobenzene",
        aliases: &["phcl"],
        boiling_point_c: 132,
        freezing_point_c: -45,
    },
    SolventEntry {
        name: "acetonitrile",
        aliases: &["mecn", "acn", "ch3cn"],
        boiling_point_c: 82,
        freezing_point_c: -45,
    },
    SolventEntry {
        name: "propionitrile",
        aliases: &["etcn"],
        boiling_point_c: 97,
        freezing_point_c: -93,
    },
    SolventEntry {
        name: "dmf",
        aliases: &["n,n-dimethylformamide"],
        boiling_point_c: 153,
        freezing_point_c: -61,
    },
    SolventEntry {
        name: "dmac",
        aliases: &["dma", "n,n-dimethylacetamide"],
        boiling_point_c: 165,
        freezing_point_c: -20,
    },
    SolventEntry {
        name: "nmp",
        aliases: &["n-methyl-2-pyrrolidone"],
        boiling_point_c: 202,
        freezing_point_c: -24,
    },
    SolventEntry {
        name: "dmso",
        aliases: &["dimethyl sulfoxide"],
        boiling_point_c: 189,
        freezing_point_c: 19,
    },
    SolventEntry {
        name: "sulfolane",
        aliases: &[],
        boiling_point_c: 285,
        freezing_point_c: 28,
    },
    SolventEntry {
        name: "benzene",
        aliases: &["c6h6"],
        boiling_point_c: 80,
        freezing_point_c: 6,
    },
    SolventEntry {
        name: "toluene",
        aliases: &["phme", "tol"],
        boiling_point_c: 111,
        freezing_point_c: -95,
    },
    SolventEntry {
        name: "o-xylene",
        aliases: &[],
        boiling_point_c: 144,
        freezing_point_c: -25,
    },
    SolventEntry {
        name: "m-xylene",
        aliases: &[],
        boiling_point_c: 139,
        freezing_point_c: -48,
    },
    SolventEntry {
        name: "p-xylene",
        aliases: &["xylenes"],
        boiling_point_c: 138,
        freezing_point_c: 13,
    },
    SolventEntry {
        name: "pentane",
        aliases: &["n-pentane"],
        boiling_point_c: 36,
        freezing_point_c: -130,
    },
    SolventEntry {
        name: "hexane",
        aliases: &["hexanes", "n-hexane"],
        boiling_point_c: 69,
        freezing_point_c: -95,
    },
    SolventEntry {
        name: "heptane",
        aliases: &["n-heptane"],
        boiling_point_c: 98,
        freezing_point_c: -91,
    },
    SolventEntry {
        name: "cyclohexane",
        aliases: &[],
        boiling_point_c: 81,
        freezing_point_c: 7,
    },
    SolventEntry {
        name: "petroleum ether",
        aliases: &["pet ether"],
        boiling_point_c: 60,
        freezing_point_c: -73,
    },
    SolventEntry {
        name: "pyridine",
        aliases: &["py"],
        boiling_point_c: 115,
        freezing_point_c: -42,
    },
    SolventEntry {
        name: "triethylamine",
        aliases: &["et3n", "tea"],
        boiling_point_c: 89,
        freezing_point_c: -115,
    },
    SolventEntry {
        name: "acetic acid",
        aliases: &["acoh", "hoac"],
        boiling_point_c: 118,
        freezing_point_c: 17,
    },
    SolventEntry {
        name: "trifluoroacetic acid",
        aliases: &["tfa"],
        boiling_point_c: 72,
        freezing_point_c: -15,
    },
];

pub fn lookup_solvent(name: &str) -> Option<&'static SolventEntry> {
    let q = name.trim().to_ascii_lowercase();
    if q.is_empty() {
        return None;
    }
    SOLVENT_CATALOG
        .iter()
        .find(|entry| entry.name == q || entry.aliases.iter().any(|alias| *alias == q))
}

pub fn lookup_solvent_bp_c(name: &str) -> Option<i16> {
    lookup_solvent(name).map(|entry| entry.boiling_point_c)
}

/// Validates a CAS Registry Number format (`XXXXX-XX-X`) and modulo-10 checksum digit.
pub fn validate_cas_checksum(cas: &str) -> bool {
    let trimmed = cas.trim();
    let parts: Vec<&str> = trimmed.split('-').collect();
    if parts.len() != 3 {
        return false;
    }
    let (p1, p2, p3) = (parts[0], parts[1], parts[2]);
    if !(2..=7).contains(&p1.len()) || p2.len() != 2 || p3.len() != 1 {
        return false;
    }
    if !p1
        .bytes()
        .chain(p2.bytes())
        .chain(p3.bytes())
        .all(|b| b.is_ascii_digit())
    {
        return false;
    }
    let digits: Vec<u32> = p1
        .chars()
        .chain(p2.chars())
        .filter_map(|c| c.to_digit(10))
        .collect();
    let Some(check) = p3.chars().next().and_then(|c| c.to_digit(10)) else {
        return false;
    };
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(idx, d)| ((idx as u32) + 1) * d)
        .sum();
    (sum % 10) == check
}

/// Parses molecular formulas such as `C6H5Br`, `Pd(PPh3)2Cl2` (elemental only), `CuSO4·5H2O`,
/// or `B2(pin)2`? Wait: parentheses multipliers like `Ca(OH)2`, `Mg(NO3)2`, `[Fe(CN)6]` and hydrate dots (`·`, `.`) are supported.
pub fn parse_formula_mw(formula: &str) -> Option<f64> {
    let cleaned: String = formula
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '+' | '-' | '⁺' | '⁻'))
        .collect();
    if cleaned.is_empty() {
        return None;
    }

    let mut total = 0.0_f64;
    for fragment in cleaned.split(['·', '.']) {
        if fragment.is_empty() {
            return None;
        }
        let bytes = fragment.as_bytes();
        let mut idx = 0usize;
        let coeff = parse_number_prefix(bytes, &mut idx).unwrap_or(1) as f64;
        if idx >= bytes.len() {
            return None;
        }
        let (mass, end) = parse_group(bytes, idx, None)?;
        if end != bytes.len() {
            return None;
        }
        total += coeff * mass;
    }
    if total > 0.0 {
        Some((total * 1000.0).round() / 1000.0)
    } else {
        None
    }
}

fn parse_number_prefix(bytes: &[u8], idx: &mut usize) -> Option<u32> {
    let start = *idx;
    while *idx < bytes.len() && bytes[*idx].is_ascii_digit() {
        *idx += 1;
    }
    if *idx == start {
        return None;
    }
    std::str::from_utf8(&bytes[start..*idx])
        .ok()?
        .parse::<u32>()
        .ok()
}

fn parse_group(bytes: &[u8], mut idx: usize, closing: Option<u8>) -> Option<(f64, usize)> {
    let mut sum = 0.0_f64;
    let mut saw_atom = false;
    while idx < bytes.len() {
        let b = bytes[idx];
        if Some(b) == closing {
            return if saw_atom { Some((sum, idx + 1)) } else { None };
        }
        if b == b'(' || b == b'[' {
            let expected = if b == b'(' { b')' } else { b']' };
            let (inner, next_idx) = parse_group(bytes, idx + 1, Some(expected))?;
            idx = next_idx;
            let mult = parse_number_prefix(bytes, &mut idx).unwrap_or(1) as f64;
            sum += inner * mult;
            saw_atom = true;
            continue;
        }
        if b.is_ascii_uppercase() {
            let start = idx;
            idx += 1;
            while idx < bytes.len() && bytes[idx].is_ascii_lowercase() {
                idx += 1;
            }
            let sym = std::str::from_utf8(&bytes[start..idx]).ok()?;
            let weight = atomic_weight(sym)?;
            let count = parse_number_prefix(bytes, &mut idx).unwrap_or(1) as f64;
            sum += weight * count;
            saw_atom = true;
            continue;
        }
        return None;
    }
    if closing.is_some() || !saw_atom {
        None
    } else {
        Some((sum, idx))
    }
}
