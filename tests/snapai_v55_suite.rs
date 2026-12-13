#![deny(clippy::all)]
#![forbid(unsafe_code)]

use chem_protocol_dsl::{
    build_correction_prompt, clean_dsl_response, decode_dsl, decode_dsl_with_table, format_issues,
    is_snapai_dsl, parse_snapai_dsl, rehydrate_prose, snapai_to_protocol_ir,
    validate_dsl_with_chemistry, validate_partial_dsl, validate_snapai_dsl, DecoderOptions,
    DslIssueSeverity, ReagentTableEntry, ValidatorOptions, CORRECTION_PROMPT,
    DSL_SYSTEM_PROMPT_V55,
};
use std::collections::BTreeMap;

#[test]
fn verbatim_v55_prompts_cover_photochemistry_pressure_and_reagent_rules() {
    assert!(DSL_SYSTEM_PROMPT_V55.contains("SnapAI DSL v5.5"));
    assert!(DSL_SYSTEM_PROMPT_V55.contains("hv-400nm_sparge-O2_stir60"));
    assert!(DSL_SYSTEM_PROMPT_V55.contains("long-quartz-tube"));
    assert!(DSL_SYSTEM_PROMPT_V55.contains("H2-50psi"));
    assert!(DSL_SYSTEM_PROMPT_V55.contains("CRITICAL REAGENT RULES:"));
    assert!(DSL_SYSTEM_PROMPT_V55.contains("[hex-0.5%NEt3]/EtOAc-10%"));
    assert!(CORRECTION_PROMPT.contains("{protocol}"));
    assert!(CORRECTION_PROMPT.contains("{dsl}"));
    assert!(CORRECTION_PROMPT.contains("{issues}"));

    let corr = build_correction_prompt("raw note", "SETUP_rbf;", "- [REACTION_] ERROR: Missing");
    assert!(corr.contains("raw note"));
    assert!(corr.contains("SETUP_rbf;"));
    assert!(corr.contains("Missing"));
}

#[test]
fn photochemistry_singlet_oxygen_long_quartz_tube_and_direct_column_load() {
    let dsl = "\
REAGENTS:
PRODUCT = photoproduct
R1 = substrate (250 mg, 1.0 mmol, 1.00 equiv)
solv1 = hexane (10 mL, 0.1 M)

SETUP_long-quartz-tube|septum|sparge-n2|=TLC;
REACTION_solv1+R1_roomtemp | cool-to--78 | hv-400nm_sparge-O2_stir60;
WORKUP_none;
PURIFICATION_load-direct|flash-normal|Et2O/hex-10to25%|product-white-foam";

    assert!(is_snapai_dsl(dsl));
    let val = validate_dsl_with_chemistry(dsl).unwrap();
    assert!(val.valid, "issues: {}", format_issues(&val.issues));

    let prose = decode_dsl_with_table(dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(prose.contains("long quartz test tube"), "prose: {prose}");
    assert!(prose.contains("sparged with N\u{2082}"), "prose: {prose}");
    assert!(
        prose.contains("cooled to \u{2212}78 \u{00B0}C"),
        "prose: {prose}"
    );
    assert!(
        prose.contains("irradiated with 400 nm light while sparging with O\u{2082} for 1 h"),
        "prose: {prose}"
    );
    assert!(
        prose.contains("loaded directly onto the column"),
        "prose: {prose}"
    );
    assert!(
        prose.contains("10\u{2013}25% Et\u{2082}O/hexanes"),
        "prose: {prose}"
    );
    assert!(prose.contains("as a white foam"), "prose: {prose}");
}

#[test]
fn grignard_stock_solution_t2_template_merge_and_negative_temp_formatting() {
    let dsl = "\
REAGENTS:
PRODUCT = 1-Nonen-4-ol
R1 = allylmagnesium bromide
R2 = hexanal
solv = THF
solv1 = Et2O

SETUP_vessel_(n2);
REACTION_~solv+R1_temp--10 | [R2-~THF-0.8M]_dropwise_stir60;
WORKUP_quench-satNH4Cl|extract-Et2O-x3|wash-brine|dry-Na2SO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/hex-10to30%|product-colorless-oil";

    let prose = decode_dsl(dsl, &BTreeMap::new(), &DecoderOptions::default()).unwrap();
    assert!(
        prose.starts_with(
            "To a solution of allylmagnesium bromide in anhydrous THF at \u{2212}10 \u{00B0}C under N\u{2082} was added hexanal (0.8M in THF) dropwise."
        ),
        "prose: {prose}"
    );
    assert!(prose.contains("The reaction mixture was stirred for 1 h."));
    assert!(prose.contains("quenched with sat. aq. NH\u{2084}Cl."));
    assert!(prose.contains("extracted with Et\u{2082}O (3\u{00D7})."));
    assert!(prose.contains("The combined organic layers were dried over Na\u{2082}SO\u{2084}, filtered, and concentrated."));
    assert!(prose.contains("10\u{2013}30% EtOAc/hexanes"));
}

#[test]
fn nah_suspension_phase_detection_and_combined_warm_stir() {
    let dsl = "\
REAGENTS:
PRODUCT = 4-(Benzyloxy)non-1-ene
R1 = NaH
R2 = 1-nonen-4-ol
R3 = BnCl
solv = THF

SETUP_rbf_(n2);
REACTION_~solv+R1_susp_temp0 | R2_dropwise_stir5 | R3_dropwise | warm-to-roomtemp_stir720;
WORKUP_quench-satNH4Cl|extract-Et2O-x3|wash-brine|dry-Na2SO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/hex-5to10%|product-colorless-oil";

    let prose = decode_dsl(dsl, &BTreeMap::new(), &DecoderOptions::default()).unwrap();
    assert!(
        prose.contains("To a suspension of NaH in anhydrous THF at 0 \u{00B0}C under N\u{2082} was added 1-nonen-4-ol dropwise."),
        "prose: {prose}"
    );
    assert!(
        prose.contains("allowed to warm to room temperature and stirred for 12 h."),
        "prose: {prose}"
    );
}

#[test]
fn marker_expansion_and_workup_resilience_match_ts_tests() {
    let mut table = BTreeMap::new();
    table.insert(
        "benzaldehyde".to_owned(),
        ReagentTableEntry {
            name: "benzaldehyde".to_owned(),
            role: Some("starting".to_owned()),
            amount: Some("500 mg".to_owned()),
            mmol: Some(4.7),
            equiv: Some(1.0),
            phase: None,
        },
    );
    table.insert(
        "THF".to_owned(),
        ReagentTableEntry {
            name: "THF".to_owned(),
            role: Some("solvent".to_owned()),
            amount: Some("10 mL".to_owned()),
            mmol: None,
            equiv: None,
            phase: None,
        },
    );

    let dsl = "\
REAGENTS:
PRODUCT = acetophenone
R1 = {{SM}}
solv1 = {{solvent}}

SETUP_~rbf_(n2);
REACTION_solv1+R1_roomtemp;
WORKUP_extract|dry-Na2SO4|filter|concentrate;
PURIFICATION_|product-white-solid";

    let prose = decode_dsl(
        dsl,
        &table,
        &DecoderOptions {
            include_amounts: true,
            ..DecoderOptions::default()
        },
    )
    .unwrap();
    assert!(prose.contains("flame-dried"), "prose: {prose}");
    assert!(prose.contains("benzaldehyde"), "prose: {prose}");
    assert!(prose.contains("500 mg"), "prose: {prose}");
    assert!(prose.contains("THF"), "prose: {prose}");
    assert!(prose.contains("extracted"), "prose: {prose}");
    assert!(prose.contains("concentrated"), "prose: {prose}");
}

#[test]
fn microwave_high_pressure_parr_telescoped_and_distillation_all_validate_and_decode() {
    let examples = [
        // Microwave + charcoal
        "REAGENTS:\nPRODUCT = cross-coupled product\nR1 = substrate\nR2 = catalyst\nsolv1 = DMF\n\nSETUP_(v-20ml);\nREACTION_solv1+R1+R2_microwave150_stir30;\nWORKUP_dilute-water|treat-charcoal|filter|extract-EtOAc-x3|wash-brine|dry-MgSO4|filter|conc;\nPURIFICATION_flash-normal|EtOAc/hex-20to50%|product-pale-yellow-oil",
        // High-pressure Parr
        "REAGENTS:\nPRODUCT = reduced product\nR1 = substrate\nR2 = Pd/C\nsolv1 = MeOH\n\nSETUP_(parr)|H2-50psi;\nREACTION_solv1+R1+R2_temp50_stir360;\nWORKUP_filter-celite|conc;\nPURIFICATION_|product-white-solid",
        // Telescoped multi-step with mid-reaction quench
        "REAGENTS:\nPRODUCT = azide product\nR1 = alcohol\nR2 = Et3N\nR3 = MsCl\nR4 = NaN3\nsolv1 = DCM\n\nSETUP_rbf;\nREACTION_solv1+R1+R2_roomtemp | cool-to-0 | R3_dropwise_stir30 | quench-water | R4 | warm-to-50_overnight;\nWORKUP_extract-DCM-x3|wash-brine|dry-Na2SO4|filter|conc;\nPURIFICATION_flash-normal|EtOAc/hex-10to30%|product-colorless-oil",
        // Hydrolysis with pH endpoint + vacuum distillation + additive eluent variant
        "REAGENTS:\nPRODUCT = carboxylic acid\nR1 = ester substrate\nR2 = KOH\nR3 = HCl\nsolv1 = EtOH\n\nSETUP_rbf|condenser;\nREACTION_solv1+R1+R2_reflux_stir120;\nWORKUP_cool-to-0|treat-R3_until-\"pH2\"|extract-Et2O-x3|wash-brine|dry-MgSO4|filter;\nPURIFICATION_distill-vacuum-bp78-80|product-colorless-liquid",
        // Azeotropic drying + additive eluent + quoted quench
        "REAGENTS:\nPRODUCT = pure amine (2.1 g, 88%)\nR1 = amide (2.5 g, 10.0 mmol, 1.00 equiv)\nR2 = LiAlH4 (760 mg, 20.0 mmol, 2.00 equiv)\nsolv1 = THF (50 mL, 0.2 M)\n\nSETUP_~rbf-250ml_(n2)|=TLC;\nREACTION_~solv1+R2_temp0 | R1_dropwise15 | warm-to-roomtemp_stir120;\nWORKUP_quench-\"Rochelle's salt\"_stir60|extract-EtOAc-x3|conc-azeotrope-toluene-40C-x3;\nPURIFICATION_flash-normal|[hex-0.5%NEt3]/EtOAc-10%|product-yellow-oil",
    ];

    for (idx, dsl) in examples.iter().enumerate() {
        let res = validate_snapai_dsl(dsl, ValidatorOptions::default()).unwrap();
        assert!(
            res.valid,
            "example #{idx} should validate cleanly, issues:\n{}",
            format_issues(&res.issues)
        );
        let prose = decode_dsl_with_table(dsl, &[], &DecoderOptions::default()).unwrap();
        assert!(!prose.is_empty(), "example #{idx} produced empty prose");
    }

    // Spot-check specific phrases
    let mw_prose = decode_dsl_with_table(examples[0], &[], &DecoderOptions::default()).unwrap();
    assert!(mw_prose.contains("microwave irradiation at 150 \u{00B0}C for 30 min"));
    assert!(mw_prose.contains("activated charcoal"));

    let parr_prose = decode_dsl_with_table(examples[1], &[], &DecoderOptions::default()).unwrap();
    assert!(parr_prose.contains("Parr reactor"));
    assert!(parr_prose.contains("pressurized with H\u{2082} (50 psi)"));
    assert!(parr_prose.contains("filtered through a pad of Celite"));

    let dist_prose = decode_dsl_with_table(examples[3], &[], &DecoderOptions::default()).unwrap();
    assert!(dist_prose.contains("until pH2"));
    assert!(dist_prose.contains("vacuum distillation (bp 78-80 \u{00B0}C)"));

    let azeo_prose = decode_dsl_with_table(examples[4], &[], &DecoderOptions::default()).unwrap();
    assert!(azeo_prose.contains("Rochelle salt solution"));
    assert!(azeo_prose.contains("azeotroped with toluene at 40 \u{00B0}C (3\u{00D7})"));
    assert!(azeo_prose.contains("hexanes with 0.5%NEt\u{2083}"));
    assert!(azeo_prose.contains("(2.1 g, 88% yield)"));
}

#[test]
fn validator_catches_structural_token_and_physical_chemistry_errors() {
    // 1. Invented workup token + reagent ref in WORKUP_ + conc in REACTION_
    let bad = "\
```dsl
REAGENTS:
PRODUCT = test
R1 = substrate
solv1 = DCM

SETUP_rbf;
REACTION_solv1+R1_temp90_stir60 | R9 | conc;
WORKUP_dil-water|R2|conc;
PURIFICATION_extract-EtOAc|product-oil
```";

    assert!(clean_dsl_response(bad).starts_with("REAGENTS:"));
    let res = validate_dsl_with_chemistry(bad).unwrap();
    assert!(!res.valid);
    let formatted = format_issues(&res.issues);
    assert!(
        formatted.contains("R9"),
        "should flag undeclared R9: {formatted}"
    );
    assert!(
        formatted.contains("conc"),
        "should flag conc in REACTION_: {formatted}"
    );
    assert!(
        formatted.contains("dil-water"),
        "should flag invented dil-water: {formatted}"
    );
    assert!(
        formatted.contains("R2"),
        "should flag R2 in WORKUP_: {formatted}"
    );
    assert!(
        formatted.contains("extract-EtOAc"),
        "should flag workup token in PURIFICATION_: {formatted}"
    );
    // DCM bp = 39.6 °C, unsealed at 90 °C -> physical chemistry critic catches it!
    assert!(
        res.issues.iter().any(|i| i.section == "CHEMISTRY"),
        "expected CHEMISTRY boiling-point finding, got:\n{formatted}"
    );

    // 2. Partial streaming validation allows missing WORKUP_ and PURIFICATION_
    let partial = validate_partial_dsl("SETUP_rbf;\nREACTION_solv1+R1_roomtemp;").unwrap();
    assert!(partial.valid);
    assert!(!partial
        .issues
        .iter()
        .any(|i| i.severity == DslIssueSeverity::Error));

    // 3. Rehydrate prose replaces generic placeholders
    let rehydrated = rehydrate_prose(
        "The starting material was dissolved in the solvent to give the product.",
        &[
            ReagentTableEntry {
                name: "4-bromotoluene".to_owned(),
                role: Some("starting".to_owned()),
                ..ReagentTableEntry::default()
            },
            ReagentTableEntry {
                name: "THF".to_owned(),
                role: Some("solvent".to_owned()),
                ..ReagentTableEntry::default()
            },
            ReagentTableEntry {
                name: "4-methylbiphenyl".to_owned(),
                role: Some("product".to_owned()),
                ..ReagentTableEntry::default()
            },
        ],
    );
    assert_eq!(
        rehydrated,
        "The 4-bromotoluene was dissolved in THF to give 4-methylbiphenyl."
    );

    // 4. SnapAI -> ProtocolIr bridge preserves sealed flag & yield
    let parsed = parse_snapai_dsl(
        "REAGENTS:\nPRODUCT = target (1.2 g, 92%)\nR1 = sub (1.0 g, 5.0 mmol, 1.00 equiv)\nsolv1 = DCM (20 mL, 0.25 M)\n\nSETUP_(v-20ml);\nREACTION_solv1+R1_temp80_stir60;\nWORKUP_conc;\nPURIFICATION_|product-white-solid",
    );
    let ir = snapai_to_protocol_ir(&parsed);
    assert!(ir.conditions.sealed);
    assert_eq!(
        ir.isolated_yield.as_ref().and_then(|y| y.isolated_pct),
        Some(92.0)
    );
}
