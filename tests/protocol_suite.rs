use chem_protocol_dsl::{
    decode_freeform, encode_dsl, evaluate_offline_corpus, format_llm_feedback, lookup_solvent_bp_c,
    parse_dsl, parse_formula_mw, protocol_ir_json_schema, render_markdown, render_si_prose,
    validate_canonical_roundtrip, validate_cas_checksum, validate_protocol, ConversionError,
    DensityGPerMl, Equivalence, MassMg, MolarMassGPerMol, MolarityM, MolesMmol, Percent, Pressure,
    PressureUnit, Quantity, TemperatureC, ValidationCode, VolumeMl,
};

#[test]
fn typed_physical_units_enforce_invariants() {
    assert!(MassMg::new(120.0).is_ok());
    assert!(matches!(
        MassMg::new(-1.0),
        Err(ConversionError::Negative { .. })
    ));
    assert!(matches!(
        MassMg::new(f64::NAN),
        Err(ConversionError::NonFinite { .. })
    ));
    assert!(MolarityM::new(0.5).is_ok());
    assert!(matches!(
        MolarityM::new(0.0),
        Err(ConversionError::NonPositive { .. })
    ));
    assert!(DensityGPerMl::new(0.88).is_ok());
    assert!(MolarMassGPerMol::new(187.036).is_ok());
    assert!(VolumeMl::new(5.0).is_ok());
    assert!(MolesMmol::new(1.0).is_ok());
    assert!(Equivalence::new(1.25).is_ok());
    assert!(Percent::new(92.5).is_ok());
    assert!(matches!(
        Percent::new(105.0),
        Err(ConversionError::OutOfRange { .. })
    ));
    assert!(TemperatureC::new(-78.0).is_ok());
    assert!(matches!(
        TemperatureC::new(-280.0),
        Err(ConversionError::BelowAbsoluteZero { .. })
    ));

    assert_eq!(Quantity::G(1.5).to_mg(), Some(1500.0));
    assert_eq!(Quantity::Ul(250.0).to_ml(), Some(0.25));
    assert_eq!(Quantity::Mol(0.02).to_mmol(), Some(20.0));

    let p_psi = Pressure::parse("50psi").expect("parse 50psi");
    assert_eq!(p_psi.value(), 50.0);
    assert_eq!(p_psi.unit(), PressureUnit::Psi);
    assert_eq!(p_psi.to_string(), "50 psi");
    assert!((p_psi.to_bar() - 3.4473786).abs() < 1e-4);
    assert!((p_psi.to_psi() - 50.0).abs() < 1e-6);

    let p_mmhg = Pressure::parse("760mmHg").expect("parse 760mmHg");
    assert_eq!(p_mmhg.to_string(), "760 mmHg");
    assert!((p_mmhg.to_atm() - 1.0).abs() < 1e-6);
    assert!((p_mmhg.to_mmhg() - 760.0).abs() < 1e-6);

    let p_zero = Pressure::parse("0bar").expect("0bar allowed");
    assert_eq!(p_zero.value(), 0.0);
    assert_eq!(p_zero.unit(), PressureUnit::Bar);
    assert!(Pressure::parse("-0.001bar").is_none());
    assert!(matches!(
        Pressure::new(-0.001, PressureUnit::Bar),
        Err(ConversionError::Negative { .. })
    ));

    let p_mbar = Pressure::new(1000.0, PressureUnit::Mbar).unwrap();
    assert!((p_mbar.to_bar() - 1.0).abs() < 1e-9);
    let p_pa = Pressure::new(101_325.0, PressureUnit::Pa).unwrap();
    assert!((p_pa.to_atm() - 1.0).abs() < 1e-9);
    let p_torr = Pressure::new(760.0, PressureUnit::Torr).unwrap();
    assert!((p_torr.to_atm() - 1.0).abs() < 1e-9);
    let p_atm = Pressure::new(2.0, PressureUnit::Atm).unwrap();
    assert!((p_atm.to_bar() - 2.0265).abs() < 1e-9);

    assert!(matches!(
        Pressure::new(-1.0, PressureUnit::Bar),
        Err(ConversionError::Negative { .. })
    ));
    assert!(matches!(
        Pressure::new(f64::NAN, PressureUnit::Atm),
        Err(ConversionError::NonFinite { .. })
    ));
    assert!(Pressure::parse("-5psi").is_none());
    let bad_json = r#"{"value":-2.0,"unit":"bar"}"#;
    assert!(serde_json::from_str::<Pressure>(bad_json).is_err());
    let roundtrip: Pressure =
        serde_json::from_str(&serde_json::to_string(&p_mmhg).unwrap()).unwrap();
    assert_eq!(roundtrip, p_mmhg);
}

#[test]
fn solvent_catalog_cas_and_formula_mw_work_offline() {
    assert_eq!(lookup_solvent_bp_c("DCM"), Some(40));
    assert_eq!(lookup_solvent_bp_c("1,4-dioxane"), Some(101));
    assert_eq!(lookup_solvent_bp_c("THF"), Some(66));
    assert!(validate_cas_checksum("104-92-7"));
    assert!(!validate_cas_checksum("104-92-9"));
    assert!(!validate_cas_checksum("bad-cas"));

    let mw_anisole = parse_formula_mw("C7H7BrO").unwrap();
    assert!((mw_anisole - 187.036).abs() < 0.01);
    let mw_pd = parse_formula_mw("C72H60P4Pd").unwrap();
    assert!((mw_pd - 1155.588).abs() < 0.05);
    let mw_hydrate = parse_formula_mw("CuSO4·5H2O").unwrap();
    assert!((mw_hydrate - 249.68).abs() < 0.05);
}

#[test]
fn canonical_dsl_fixtures_roundtrip_and_validate() {
    let suzuki = include_str!("../fixtures/suzuki_coupling.dsl");
    let ir = parse_dsl(suzuki).expect("parse suzuki_coupling.dsl");
    assert!(validate_canonical_roundtrip(&ir).expect("canonical roundtrip"));
    let report = validate_protocol(&ir);
    assert!(
        report.valid,
        "unexpected validator errors: {:?}",
        report.issues
    );
    assert_eq!(report.limiting_reagent_id.as_deref(), Some("R1"));

    let md = render_markdown(&ir);
    assert!(md.markdown.contains("## Stoichiometry"));
    assert!(md.markdown.contains("### Setup"));
    assert!(md.markdown.contains("### Purification"));
}

#[test]
fn freeform_prose_decoder_extracts_reagents_conditions_and_sections() {
    let raw = "# Suzuki Coupling\nUnder argon, 4-bromoanisole (187 mg, 1.0 mmol, 1.0 equiv) and phenylboronic acid (146.3 mg, 1.2 mmol, 1.2 equiv) in THF (5 mL) were heated at 60 °C for 2 h. Quenched with NH4Cl, extracted with EtOAc, concentrated, and purified by flash column chromatography to afford product (165.8 mg, 90% yield).";
    let ir = decode_freeform(raw);
    assert_eq!(ir.title, "Suzuki Coupling");
    assert_eq!(ir.conditions.solvent.as_deref(), Some("thf"));
    assert_eq!(ir.conditions.temperature_c, Some(60.0));
    assert_eq!(ir.conditions.duration_min, Some(120.0));
    assert!(ir.reagents.len() >= 2);
    assert!(ir.isolated_yield.is_some());
    assert_eq!(ir.isolated_yield.as_ref().unwrap().isolated_pct, Some(90.0));

    let dsl = encode_dsl(&ir);
    let reparsed = parse_dsl(&dsl).unwrap();
    assert_eq!(reparsed.title, ir.title);
    assert_eq!(reparsed.reagents.len(), ir.reagents.len());
}

#[test]
fn invalid_dsl_fixture_catches_all_intentional_faults() {
    let bad = include_str!("../fixtures/invalid_over_yield.dsl");
    let ir = parse_dsl(bad).expect("parses syntactically");
    let report = validate_protocol(&ir);
    assert!(!report.valid);
    assert!(report.has_code(ValidationCode::InvalidCasChecksum));
    assert!(report.has_code(ValidationCode::EquivalenceMismatch));
    assert!(report.has_code(ValidationCode::SolventBoilingPointExceeded));
    assert!(report.has_code(ValidationCode::UnknownReagentReference));
    assert!(report.has_code(ValidationCode::YieldOutOfRange));
    assert!(report.has_code(ValidationCode::YieldMassExceedsTheoretical));
    let feedback = format_llm_feedback(&report);
    assert!(feedback.contains("INVALID"));
    assert!(feedback.contains("Fix:"));
}

#[test]
fn offline_evaluation_corpus_passes_all_benchmarks() {
    let procedures = include_str!("../fixtures/procedures.json");
    let adversarial = include_str!("../fixtures/adversarial_llm_outputs.json");
    let baselines = include_str!("../fixtures/raw_llm_baseline.json");

    let eval = evaluate_offline_corpus(procedures, adversarial, baselines)
        .expect("offline corpus evaluation");
    assert_eq!(eval.dsl_plus_validator_critic.total, 10);
    assert_eq!(eval.dsl_plus_validator_critic.schema_valid, 10);
    assert_eq!(eval.dsl_plus_validator_critic.semantically_valid, 10);
    assert_eq!(eval.dsl_plus_validator_critic.roundtrip_clean, 10);
    assert_eq!(eval.adversarial_total, 10);
    assert_eq!(eval.adversarial_caught, 10);
    assert_eq!(eval.critic_repair_total, 10);
    assert_eq!(eval.critic_repair_passed, 10);

    // Structured JSON without chemistry critic passes JSON Schema (10/10) yet fails chemistry!
    assert_eq!(eval.structured_unvalidated.schema_valid, 10);
    assert!(
        eval.structured_unvalidated.semantically_valid < eval.structured_unvalidated.schema_valid,
        "expected unvalidated structured baseline to fail multiple stoichiometry/chemistry invariants"
    );
    assert!(eval.raw_baseline.semantically_valid < eval.structured_unvalidated.schema_valid);
}

#[test]
fn json_schema_contains_strict_constraints() {
    let schema = protocol_ir_json_schema();
    assert_eq!(schema["title"], "ProtocolIr");
    assert_eq!(schema["additionalProperties"], false);
    assert!(
        schema["properties"]["reagents"]["items"]["properties"]["cas"]["pattern"]
            .as_str()
            .is_some()
    );
}

#[test]
fn markdown_renders_step_metadata_without_empty_parens_and_messy_fixture_loads() {
    let dsl = r#"# Quick Cool Test
@version 1.0.0
@conditions temp=80C solvent=thf sealed=true
@reagent R1 name=Aniline role=starting mass=93.1mg mmol=1 mw=93.13 equiv=1 limiting=true
[Workup]
cool temp=23C
extract solvent=etoac
"#;
    let ir = parse_dsl(dsl).expect("parse minimal dsl");
    let doc = render_markdown(&ir);
    assert!(doc.markdown.contains("1. Cool (23 °C)"), "{}", doc.markdown);
    assert!(
        doc.markdown.contains("2. Extract (in etoac)"),
        "{}",
        doc.markdown
    );
    assert!(!doc.markdown.contains("()"), "{}", doc.markdown);

    let raw = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/messy_bench_notes.json"),
    )
    .expect("read messy_bench_notes.json");
    let entries: serde_json::Value = serde_json::from_str(&raw).expect("parse messy fixture JSON");
    let arr = entries.as_array().expect("messy fixture array");
    assert_eq!(arr.len(), 5);
    assert_eq!(
        arr.iter()
            .filter(|e| e["expect_valid"].as_bool() == Some(true))
            .count(),
        4
    );
    assert_eq!(
        arr.iter()
            .filter(|e| e["expect_valid"].as_bool() == Some(false))
            .count(),
        1
    );
}

#[test]
fn si_prose_compiler_produces_publication_style_supporting_information() {
    let raw = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/suzuki_coupling.dsl"),
    )
    .expect("read suzuki_coupling.dsl");
    let ir = parse_dsl(&raw).expect("parse suzuki_coupling.dsl");
    let si = render_si_prose(&ir);
    assert!(
        si.starts_with("**Suzuki-Miyaura Coupling of 4-Bromoanisole and Phenylboronic Acid.**"),
        "{si}"
    );
    assert!(
        si.contains("4-Bromoanisole (187 mg, 1 mmol, 1 equiv)"),
        "{si}"
    );
    assert!(si.contains("1,4-dioxane (5 mL)"), "{si}");
    assert!(si.contains("heated at reflux (80 °C) for 2 h"), "{si}");
    assert!(si.contains("extracted with EtOAc (3×)"), "{si}");
    assert!(si.contains("filtered through a pad of Celite"), "{si}");
    assert!(
        si.contains(
            "4-Methoxybiphenyl (165.8 mg, 90% yield, 98% purity) as a white crystalline solid."
        ),
        "{si}"
    );
}
