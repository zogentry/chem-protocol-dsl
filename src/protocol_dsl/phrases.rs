//! Chemistry terminology lookup tables and pure formatting helpers for canonical
//! Protocol DSL rendering and SI prose serialization.

/// Convert ASCII digits immediately following ASCII letters into Unicode subscripts.
///
/// Example: `"Na2SO4"` -> `"Na₂SO₄"`, `"H2O"` -> `"H₂O"`.
#[must_use]
pub fn apply_subscripts(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut after_letter = false;
    for ch in text.chars() {
        if ch.is_ascii_alphabetic() {
            after_letter = true;
            out.push(ch);
        } else if after_letter && ch.is_ascii_digit() {
            out.push(subscript_digit(ch));
        } else {
            after_letter = false;
            out.push(ch);
        }
    }
    out
}

fn subscript_digit(ch: char) -> char {
    match ch {
        '0' => '\u{2080}',
        '1' => '\u{2081}',
        '2' => '\u{2082}',
        '3' => '\u{2083}',
        '4' => '\u{2084}',
        '5' => '\u{2085}',
        '6' => '\u{2086}',
        '7' => '\u{2087}',
        '8' => '\u{2088}',
        '9' => '\u{2089}',
        _ => ch,
    }
}

/// Convert integers `0..=10` to English words; larger values stay decimal strings.
#[must_use]
pub fn number_to_word(n: usize) -> String {
    match n {
        0 => "zero".to_owned(),
        1 => "one".to_owned(),
        2 => "two".to_owned(),
        3 => "three".to_owned(),
        4 => "four".to_owned(),
        5 => "five".to_owned(),
        6 => "six".to_owned(),
        7 => "seven".to_owned(),
        8 => "eight".to_owned(),
        9 => "nine".to_owned(),
        10 => "ten".to_owned(),
        _ => n.to_string(),
    }
}

/// Serialize a list with Oxford comma (`"a"`, `"a and b"`, `"a, b, and c"`).
#[must_use]
pub fn serialize_list(items: &[String]) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        2 => format!("{} and {}", items[0], items[1]),
        _ => {
            let head = items[..items.len() - 1].join(", ");
            format!("{head}, and {}", items[items.len() - 1])
        }
    }
}

/// Capitalize the first character of a string while preserving leading chemical
/// locant/configuration prefixes such as `n-`, `tert-`, `cis-`, and `o-`.
#[must_use]
pub fn capitalize(s: &str) -> String {
    const CHEMICAL_PREFIXES: &[&str] = &[
        "trans-", "tert-", "sec-", "cis-", "rac-", "ent-", "n-", "s-", "t-", "i-", "o-", "m-", "p-",
    ];
    if CHEMICAL_PREFIXES.iter().any(|prefix| {
        s.strip_prefix(prefix).is_some_and(|rest| {
            rest.chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric())
        })
    }) {
        return s.to_owned();
    }
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

/// Format temperature for thesis/SI prose using the true minus sign (`−`, U+2212).
///
/// Handles `"rt"`, `"roomtemp"`, `"room temperature"`, `"reflux"`, integer and decimal numeric
/// values (with optional trailing `C`/`c`), and DSL double-dash negative syntax (`"--78"` -> `"−78 °C"`).
#[must_use]
pub fn format_temperature(temp: &str) -> String {
    let trimmed = temp.trim();
    let lower = trimmed.to_ascii_lowercase();
    if matches!(lower.as_str(), "rt" | "roomtemp" | "room temperature") {
        return "room temperature".to_owned();
    }
    if lower == "reflux" {
        return "reflux".to_owned();
    }
    let no_unit = if trimmed
        .strip_suffix(['C', 'c'])
        .is_some_and(|prefix| prefix.chars().last().is_some_and(|c| c.is_ascii_digit()))
    {
        &trimmed[..trimmed.len() - 1]
    } else {
        trimmed
    };
    let cleaned = if let Some(rest) = no_unit.strip_prefix("--") {
        if !rest.is_empty() && !rest.starts_with('-') {
            format!("-{rest}")
        } else {
            no_unit.to_owned()
        }
    } else {
        no_unit.to_owned()
    };
    if let Ok(num) = cleaned.parse::<i64>() {
        let sign = if num < 0 { "\u{2212}" } else { "" };
        return format!("{sign}{} \u{00B0}C", num.unsigned_abs());
    }
    let unsigned = cleaned.trim_start_matches(['-', '+']);
    if !unsigned.is_empty()
        && unsigned.chars().any(|c| c.is_ascii_digit())
        && unsigned.chars().all(|c| c.is_ascii_digit() || c == '.')
    {
        if let Ok(val) = cleaned.parse::<f64>() {
            if val.is_finite() {
                if val == 0.0 {
                    return "0 \u{00B0}C".to_owned();
                }
                let sign = if val < 0.0 { "\u{2212}" } else { "" };
                return format!("{sign}{unsigned} \u{00B0}C");
            }
        }
    }
    trimmed.to_owned()
}

/// Format a duration in minutes for thesis/SI prose (`30 min`, `1 h`, `1 h 30 min`, `24 h`).
#[must_use]
pub fn format_minutes(mins: u64) -> String {
    if mins >= 60 && mins.is_multiple_of(60) {
        return format!("{} h", mins / 60);
    }
    if mins >= 60 {
        let hours = mins / 60;
        let rem = mins % 60;
        return format!("{hours} h {rem} min");
    }
    format!("{mins} min")
}

/// Format solvent abbreviation with proper subscripts where standard in ACS/JACS SI prose.
#[must_use]
pub fn format_solvent_name(solvent: &str) -> String {
    match solvent.to_ascii_lowercase().as_str() {
        "dcm" | "ch2cl2" | "dichloromethane" => "CH\u{2082}Cl\u{2082}".to_owned(),
        "chloroform" | "chcl3" => "CHCl\u{2083}".to_owned(),
        "thf" | "tetrahydrofuran" => "THF".to_owned(),
        "et2o" | "ether" | "diethyl ether" => "Et\u{2082}O".to_owned(),
        "mtbe" => "MTBE".to_owned(),
        "dioxane" | "1,4-dioxane" => "1,4-dioxane".to_owned(),
        "glyme" => "glyme".to_owned(),
        "dme" => "DME".to_owned(),
        "etoac" | "ea" => "EtOAc".to_owned(),
        "acetone" => "acetone".to_owned(),
        "meoh" => "MeOH".to_owned(),
        "etoh" => "EtOH".to_owned(),
        "iproh" => "i-PrOH".to_owned(),
        "nbuoh" => "n-BuOH".to_owned(),
        "mecn" | "acetonitrile" | "acn" => "MeCN".to_owned(),
        "dmf" => "DMF".to_owned(),
        "dmso" => "DMSO".to_owned(),
        "hex" | "hexane" | "hexanes" => "hexanes".to_owned(),
        "pet" | "pet ether" | "petroleum ether" => "petroleum ether".to_owned(),
        "heptane" => "heptane".to_owned(),
        "pentane" => "pentane".to_owned(),
        "toluene" | "phme" => "toluene".to_owned(),
        "benzene" => "benzene".to_owned(),
        "water" | "h2o" => "H\u{2082}O".to_owned(),
        _ => solvent.to_owned(),
    }
}

/// Expand standard aqueous quench/wash reagent tokens to thesis/SI prose.
#[must_use]
pub fn lookup_quench_reagent(token: &str) -> Option<&'static str> {
    match token.to_ascii_lowercase().as_str() {
        "satnh4cl" | "sat-nh4cl" => Some("sat. aq. NH\u{2084}Cl"),
        "satnahco3" | "sat-nahco3" | "bicarbonate" | "sat-bicarbonate" => {
            Some("sat. aq. NaHCO\u{2083}")
        }
        "satna2s2o3" | "na2s2o3" | "thiosulfate" | "sat-thiosulfate" => {
            Some("sat. aq. Na\u{2082}S\u{2082}O\u{2083}")
        }
        "satnacl" => Some("sat. aq. NaCl"),
        "satk2co3" | "sat-k2co3" => Some("sat. aq. K\u{2082}CO\u{2083}"),
        "satna2co3" | "sat-na2co3" => Some("sat. aq. Na\u{2082}CO\u{2083}"),
        "nh4cl" => Some("aq. NH\u{2084}Cl"),
        "nahco3" => Some("aq. NaHCO\u{2083}"),
        "na2co3" => Some("aq. Na\u{2082}CO\u{2083}"),
        "k2co3" => Some("aq. K\u{2082}CO\u{2083}"),
        "naoh" => Some("aq. NaOH"),
        "koh" => Some("aq. KOH"),
        "1mnaoh" => Some("1 M aq. NaOH"),
        "2mnaoh" => Some("2 M aq. NaOH"),
        "5%naoh" => Some("5% aq. NaOH"),
        "10%naoh" => Some("10% aq. NaOH"),
        "hcl" => Some("aq. HCl"),
        "1mhcl" => Some("1 M aq. HCl"),
        "2mhcl" => Some("2 M aq. HCl"),
        "5%hcl" => Some("5% aq. HCl"),
        "10%hcl" => Some("10% aq. HCl"),
        "h2so4" => Some("aq. H\u{2082}SO\u{2084}"),
        "citric" => Some("aq. citric acid"),
        "acoh" => Some("glacial acetic acid"),
        "cuso4" => Some("aq. CuSO\u{2084}"),
        "10%cuso4" => Some("10% aq. CuSO\u{2084}"),
        "feso4" => Some("aq. FeSO\u{2084}"),
        "licl" => Some("aq. LiCl"),
        "brine" => Some("brine"),
        "water" | "h2o" => Some("H\u{2082}O"),
        "ice" => Some("ice water"),
        "nacl" => Some("NaCl"),
        "rochelle" | "rochelle's salt" => Some("Rochelle salt solution"),
        _ => None,
    }
}

/// Expand drying agent tokens to formula strings with Unicode subscripts.
#[must_use]
pub fn lookup_drying_agent(agent: &str) -> Option<&'static str> {
    match agent.to_ascii_lowercase().as_str() {
        "na2so4" => Some("Na\u{2082}SO\u{2084}"),
        "mgso4" => Some("MgSO\u{2084}"),
        "k2co3" => Some("K\u{2082}CO\u{2083}"),
        _ => None,
    }
}

/// Map vessel type tokens to prose names.
#[must_use]
pub fn lookup_vessel_phrase(vessel: &str) -> Option<&'static str> {
    match vessel.to_ascii_lowercase().as_str() {
        "v" | "vial" => Some("vial"),
        "rbf" => Some("round-bottom flask"),
        "vessel" => Some("flask"),
        "tube" | "test-tube" => Some("test tube"),
        "2nf" => Some("two-neck flask"),
        "3nf" => Some("three-neck flask"),
        "schlenk" => Some("Schlenk flask"),
        "bomb" => Some("pressure vessel"),
        "pressure-flask" => Some("pressure flask"),
        "erlenmeyer" => Some("Erlenmeyer flask"),
        "beaker" => Some("beaker"),
        "parr" => Some("Parr reactor"),
        "autoclave" => Some("autoclave"),
        "microcentrifuge" => Some("microcentrifuge tube"),
        "nmrtube" | "nmr-tube" => Some("NMR tube"),
        "undivided-cell" => Some("undivided electrochemical cell"),
        "divided-cell" => Some("divided electrochemical cell"),
        _ => None,
    }
}

/// Choose the English indefinite article (`"a"` or `"an"`) for a noun phrase.
#[must_use]
pub fn indefinite_article(phrase: &str) -> &'static str {
    let trimmed = phrase.trim();
    if trimmed.is_empty() {
        return "a";
    }
    let first_word = trimmed
        .split(|c: char| c.is_whitespace() || c == '-')
        .find(|s| !s.is_empty())
        .unwrap_or(trimmed);

    if first_word.starts_with('8') {
        return "an";
    }
    for num_prefix in ["11", "18"] {
        if let Some(rest) = first_word.strip_prefix(num_prefix) {
            if rest.is_empty() || !rest.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                return "an";
            }
        }
    }

    let letters: String = first_word
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    if !letters.is_empty()
        && letters.chars().all(|c| c.is_ascii_uppercase())
        && (letters.len() >= 2 || trimmed.starts_with(&format!("{letters}-")))
    {
        if matches!(
            letters.as_bytes()[0],
            b'A' | b'E' | b'F' | b'H' | b'I' | b'L' | b'M' | b'N' | b'O' | b'R' | b'S' | b'X'
        ) {
            return "an";
        }
        return "a";
    }

    let lower = first_word.to_ascii_lowercase();
    if lower.starts_with("hour")
        || lower.starts_with("honest")
        || lower.starts_with("honor")
        || lower.starts_with("heir")
    {
        return "an";
    }
    if lower == "one"
        || lower.starts_with("once")
        || lower.starts_with("uni")
        || lower.starts_with("use")
        || lower.starts_with("usu")
        || lower.starts_with("util")
        || lower.starts_with("urea")
        || lower.starts_with("urethane")
        || lower.starts_with("eu")
    {
        return "a";
    }
    if matches!(
        lower.as_bytes().first(),
        Some(b'a' | b'e' | b'i' | b'o' | b'u')
    ) {
        "an"
    } else {
        "a"
    }
}

/// Map atmosphere gas abbreviations to formula display strings.
#[must_use]
pub fn lookup_atmosphere(gas: &str) -> Option<&'static str> {
    match gas.to_ascii_lowercase().as_str() {
        "ar" => Some("Ar"),
        "n2" => Some("N\u{2082}"),
        "o2" => Some("O\u{2082}"),
        "o3" => Some("O\u{2083}"),
        "h2" => Some("H\u{2082}"),
        "co" => Some("CO"),
        _ => None,
    }
}

/// Map product appearance form tokens.
#[must_use]
pub fn lookup_product_form(form: &str) -> Option<&'static str> {
    match form.to_ascii_lowercase().as_str() {
        "oil" => Some("oil"),
        "solid" => Some("solid"),
        "powder" => Some("powder"),
        "foam" => Some("foam"),
        "crystals" => Some("crystals"),
        "film" => Some("film"),
        "liquid" => Some("liquid"),
        "gum" => Some("gum"),
        _ => None,
    }
}

/// Normalize reagent name by trimming whitespace and removing `"anhydrous "` / `"dry "` prefixes.
#[must_use]
pub fn normalize_reagent_name(name: &str) -> String {
    let collapsed = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = collapsed.to_ascii_lowercase();
    if lower.starts_with("anhydrous ") {
        collapsed[10..].trim().to_owned()
    } else if lower.starts_with("dry ") {
        collapsed[4..].trim().to_owned()
    } else {
        collapsed
    }
}

/// Check if a reagent is known to form suspensions in organic solvents.
#[must_use]
pub fn is_known_insoluble(name: &str) -> bool {
    let norm = normalize_reagent_name(name);
    matches!(
        norm.as_str(),
        "NaH"
            | "KH"
            | "CaH2"
            | "LiAlH4"
            | "LAH"
            | "NaBH4"
            | "DIBAL"
            | "DIBAL-H"
            | "Pd/C"
            | "Pd(OH)2"
            | "Pt/C"
            | "PtO2"
            | "Raney Ni"
            | "Raney-Ni"
            | "K2CO3"
            | "Cs2CO3"
            | "Na2CO3"
            | "K3PO4"
            | "NaOH"
            | "KOH"
            | "NaI"
            | "LiCl"
            | "LiBr"
            | "molecular sieves"
            | "4A sieves"
            | "3A sieves"
            | "Celite"
            | "silica"
            | "alumina"
            | "MgSO4"
            | "Na2SO4"
    )
}

/// Check if a reagent is typically supplied as a stock solution.
#[must_use]
pub fn is_known_stock_reagent(name: &str) -> bool {
    let norm = normalize_reagent_name(name);
    matches!(
        norm.as_str(),
        "MeMgBr"
            | "MeMgCl"
            | "EtMgBr"
            | "PhMgBr"
            | "allylMgBr"
            | "vinylMgBr"
            | "iPrMgCl"
            | "iPrMgCl\u{00B7}LiCl"
            | "allylmagnesium bromide"
            | "vinylmagnesium bromide"
            | "phenylmagnesium bromide"
            | "methylmagnesium bromide"
            | "ethylmagnesium bromide"
            | "n-BuLi"
            | "nBuLi"
            | "s-BuLi"
            | "sBuLi"
            | "t-BuLi"
            | "tBuLi"
            | "MeLi"
            | "PhLi"
            | "LDA"
            | "LiHMDS"
            | "NaHMDS"
            | "KHMDS"
            | "LiTMP"
            | "TBAF"
            | "HCl"
            | "HBr"
            | "H2SO4"
    )
}

/// Format vessel size strings (`"250ml"` -> `"250 mL"`, `"1L"` -> `"1 L"`, `"8dram"` -> `"8-dram"`).
#[must_use]
pub fn format_vessel_size(size: &str) -> String {
    let s = size.trim();
    if let Some(num) = s.strip_suffix("ml").or_else(|| s.strip_suffix("mL")) {
        return format!("{} mL", num.trim());
    }
    if let Some(num) = s.strip_suffix("dram").or_else(|| s.strip_suffix("DRAM")) {
        return format!("{}-dram", num.trim());
    }
    if let Some(num) = s.strip_suffix('L') {
        return format!("{} L", num.trim());
    }
    s.to_owned()
}

/// Format a volume token like `"25ml"` -> `"25 mL"`, `"100uL"` -> `"100 µL"`.
#[must_use]
pub fn format_volume_token(token: &str) -> String {
    let s = token.trim();
    if let Some(num) = s
        .strip_suffix("mL")
        .or_else(|| s.strip_suffix("ml"))
        .or_else(|| s.strip_suffix("ML"))
    {
        return format!("{} mL", num.trim());
    }
    if let Some(num) = s
        .strip_suffix("\u{00B5}L")
        .or_else(|| s.strip_suffix("uL"))
        .or_else(|| s.strip_suffix("ul"))
    {
        return format!("{} \u{00B5}L", num.trim());
    }
    if let Some(num) = s.strip_suffix('L') {
        return format!("{} L", num.trim());
    }
    s.to_owned()
}
