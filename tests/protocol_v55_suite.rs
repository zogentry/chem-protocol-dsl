#![deny(clippy::all)]
#![forbid(unsafe_code)]

use chem_protocol_dsl::protocol_dsl::parse_setup;
use chem_protocol_dsl::{
    auto_format_protocol, build_correction_prompt, clean_dsl_response, compact_dsl_to_protocol_ir,
    decode_dsl, decode_dsl_with_table, encode_protocol, extract_reagents, format_issues,
    is_compact_dsl, parse_compact_dsl, rehydrate_prose, validate_compact_dsl,
    validate_dsl_with_chemistry, validate_partial_dsl, Atmosphere, DecoderOptions, DslIssueCode,
    DslIssueSection, DslIssueSeverity, DslStepTokens, DurationSpec, EncoderOptions, LlmRequest,
    MassMg, MolarityM, MolesMmol, MonitorMethod, ParsedDsl, Percent, Pressure, PressureUnit,
    PurificationMethod, PurificationToken, ReactionDelivery, ReactionModifier, ReactionTemp,
    ReactionToken, ReagentTableEntry, SetupAtmosphere, SetupToken, SonicateSpec, ValidatorOptions,
    VesselSize, VolumeMl, WorkupOp, CORRECTION_PROMPT, DEFAULT_MODEL, DSL_SYSTEM_PROMPT_V55,
    MAX_CORRECTION_ATTEMPTS,
};
use std::collections::BTreeMap;

#[test]
fn verbatim_v55_prompts_cover_photochemistry_pressure_and_reagent_rules() {
    assert!(DSL_SYSTEM_PROMPT_V55.contains("Protocol DSL v5.5"));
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

    assert!(is_compact_dsl(dsl));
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
            ..ReagentTableEntry::default()
        },
    );
    table.insert(
        "THF".to_owned(),
        ReagentTableEntry {
            name: "THF".to_owned(),
            role: Some("solvent".to_owned()),
            amount: Some("10 mL".to_owned()),
            ..ReagentTableEntry::default()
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
        let res = validate_compact_dsl(dsl, ValidatorOptions::default()).unwrap();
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
    assert!(dist_prose.contains("until pH 2"));
    assert!(dist_prose.contains("vacuum distillation (bp 78\u{2013}80 \u{00B0}C)"));

    let azeo_prose = decode_dsl_with_table(examples[4], &[], &DecoderOptions::default()).unwrap();
    assert!(azeo_prose.contains("Rochelle salt solution"));
    assert!(azeo_prose.contains("azeotroped with toluene at 40 \u{00B0}C (3\u{00D7})"));
    assert!(azeo_prose.contains("hexanes with 0.5% NEt\u{2083}"));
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
        res.issues.iter().any(|i| {
            i.section == DslIssueSection::Chemistry
                && i.code == DslIssueCode::SolventBoilingPointExceeded
        }),
        "expected CHEMISTRY boiling-point finding, got:\n{formatted}"
    );
    assert!(res.has_code(DslIssueCode::UndeclaredReagentReference));
    assert!(res.has_code(DslIssueCode::ConcentrationInReaction));
    assert!(res.has_code(DslIssueCode::InventedWorkupToken));
    assert!(res.has_code(DslIssueCode::ReagentReferenceInWorkup));
    assert!(res.has_code(DslIssueCode::WorkupTokenInPurification));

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

    // 4. Compact DSL -> ProtocolIr bridge preserves sealed flag & yield
    let parsed = parse_compact_dsl(
        "REAGENTS:\nPRODUCT = target (1.2 g, 92%)\nR1 = sub (1.0 g, 5.0 mmol, 1.00 equiv)\nsolv1 = DCM (20 mL, 0.25 M)\n\nSETUP_(v-20ml);\nREACTION_solv1+R1_temp80_stir60;\nWORKUP_conc;\nPURIFICATION_|product-white-solid",
    );
    let ir = compact_dsl_to_protocol_ir(&parsed);
    assert!(ir.conditions.sealed);
    assert_eq!(
        ir.isolated_yield.as_ref().and_then(|y| y.isolated_pct),
        Some(92.0)
    );
}

#[test]
fn all_seven_exotic_v55_paths_validate_and_decode_cleanly() {
    // Path 1: Photochemistry + long quartz tube + concurrent O2 sparge + direct load period join
    let photo = "\
REAGENTS:
PRODUCT = allylic hydroperoxide (278 mg, 80%)
R1 = 2,3-dimethyl-2-butene (252 mg, 3.00 mmol, 1.00 equiv)
R2 = Rose Bengal (30 mg, 0.03 mmol, 0.01 equiv)
solv1 = hexanes (15 mL, 0.2 M)

SETUP_long-quartz-tube|septum|sparge-n2|=TLC;
REACTION_solv1+R1+R2_roomtemp | cool-to--78 | hv-400nm_sparge-O2_stir60;
WORKUP_none;
PURIFICATION_load-direct|flash-normal|Et2O/hex-10to25%|product-white-foam";
    let photo_val = validate_dsl_with_chemistry(photo).unwrap();
    assert!(
        photo_val.valid,
        "photo issues:\n{}",
        format_issues(&photo_val.issues)
    );
    let photo_prose = decode_dsl_with_table(photo, &[], &DecoderOptions::default()).unwrap();
    assert!(
        photo_prose.contains("loaded directly onto the column. Purification"),
        "photo_prose: {photo_prose}"
    );

    // Path 2: Ozonolysis + thiourea sonication + toluene azeotrope
    let ozonolysis = "\
REAGENTS:
PRODUCT = nonanal (1.15 g, 81%)
R1 = 1-decene (1.40 g, 10.0 mmol, 1.00 equiv)
solv1 = DCM (40 mL)
solv2 = MeOH (10 mL)

SETUP_rbf|=TLC;
REACTION_solv1/solv2+R1_temp-78 | sparge-O3 | sparge-N2;
WORKUP_treat-thiourea_sonicate15|filter|conc-azeotrope-toluene-40C-x3;
PURIFICATION_flash-normal|EtOAc/hex-5to15%|product-colorless-oil";
    let oz_val = validate_dsl_with_chemistry(ozonolysis).unwrap();
    assert!(
        oz_val.valid,
        "ozonolysis issues:\n{}",
        format_issues(&oz_val.issues)
    );
    let oz_prose = decode_dsl_with_table(ozonolysis, &[], &DecoderOptions::default()).unwrap();
    assert!(oz_prose.contains("sparged with O\u{2083}"), "{oz_prose}");
    assert!(
        oz_prose.contains("treated with thiourea and sonicated for 15 min"),
        "{oz_prose}"
    );
    assert!(
        oz_prose.contains("azeotroped with toluene at 40 \u{00B0}C (3\u{00D7})"),
        "{oz_prose}"
    );

    // Path 3: Cryogenic stock solution with non-limiting R1 before 1.00 equiv R2 + workup ordering + spaced NEt3
    let cryo = "\
REAGENTS:
PRODUCT = 2-benzylcyclohexanone (1.58 g, 84%)
R1 = LDA (2.0 M in THF, 6.0 mL, 12.0 mmol, 1.20 equiv)
R2 = cyclohexanone (981 mg, 10.0 mmol, 1.00 equiv)
R3 = benzyl bromide (1.71 g, 10.0 mmol, 1.00 equiv)
solv1 = THF (50 mL, 0.2 M)

SETUP_~rbf-100ml_(n2)|=TLC;
REACTION_~solv1+R2_temp-78 | [R1-~THF-2.0M]_dropwise15_stir30 | R3 | warm-to-roomtemp_stir120;
WORKUP_quench-\"Rochelle's salt\"_stir60|transfer-sepfunnel|extract-Et2O-50ml-x3|wash-brine|dry-MgSO4|filter|conc|store-4C_overnight;
PURIFICATION_flash-normal|[hex-0.5%NEt3]/EtOAc-10%|product-colorless-oil";
    let cryo_val = validate_dsl_with_chemistry(cryo).unwrap();
    assert!(
        cryo_val.valid,
        "cryo issues:\n{}",
        format_issues(&cryo_val.issues)
    );
    let cryo_prose = decode_dsl_with_table(cryo, &[], &DecoderOptions::default()).unwrap();
    let idx_transfer = cryo_prose
        .find("transferred to a separatory funnel")
        .unwrap();
    let idx_extract = cryo_prose.find("extracted with Et\u{2082}O").unwrap();
    let idx_dry = cryo_prose.find("dried over MgSO\u{2084}").unwrap();
    let idx_store = cryo_prose.find("stored at 4 \u{00B0}C overnight").unwrap();
    assert!(idx_transfer < idx_extract, "cryo_prose: {cryo_prose}");
    assert!(idx_extract < idx_dry, "cryo_prose: {cryo_prose}");
    assert!(idx_dry < idx_store, "cryo_prose: {cryo_prose}");
    assert!(
        cryo_prose.contains("LDA (2.0 M in THF, 6.0 mL, 12.00 mmol, 1.20 Eq.)"),
        "cryo_prose: {cryo_prose}"
    );
    assert!(
        !cryo_prose.contains("2.0M in anhydrous THF, 2.0 M"),
        "duplicate stock conc: {cryo_prose}"
    );
    assert!(
        cryo_prose.contains("hexanes with 0.5% NEt\u{2083}"),
        "cryo_prose: {cryo_prose}"
    );

    // Path 4: Parr reactor at pressure + elevated temp + 0.025 equiv catalyst + trituration past tense
    let parr = "\
REAGENTS:
PRODUCT = 4-aminoacetophenone (1.28 g, 95%)
R1 = 4-nitroacetophenone (1.65 g, 10.0 mmol, 1.00 equiv)
R2 = 10% Pd/C (266 mg, 0.25 mmol, 0.025 equiv)
solv1 = MeOH (40 mL, 0.25 M)

SETUP_(parr)|H2-50psi-80C;
REACTION_solv1+R1+R2_portions_stir360;
WORKUP_filter-celite|conc;
PURIFICATION_triturate-Et2O|product-white-solid";
    let parr_val = validate_dsl_with_chemistry(parr).unwrap();
    assert!(
        parr_val.valid,
        "parr issues:\n{}",
        format_issues(&parr_val.issues)
    );
    let parr_prose = decode_dsl_with_table(parr, &[], &DecoderOptions::default()).unwrap();
    assert!(parr_prose.contains("0.025 Eq."), "parr_prose: {parr_prose}");
    assert!(
        parr_prose.contains("Trituration with Et\u{2082}O afforded 4-aminoacetophenone"),
        "parr_prose: {parr_prose}"
    );

    // Path 5: Telescoped 2-step + freeze-pump-thaw + crude dissolution + 2M HCl pH2 + reverse-phase TFA
    let telescoped = "\
REAGENTS:
PRODUCT = [1,1'-biphenyl]-4-carboxylic acid (1.74 g, 88%)
R1 = ethyl 4-bromobenzoate (2.29 g, 10.0 mmol, 1.00 equiv)
R2 = phenylboronic acid (1.46 g, 12.0 mmol, 1.20 equiv)
R3 = Pd(dppf)Cl2 (366 mg, 0.50 mmol, 0.05 equiv)
R4 = K2CO3 (2.76 g, 20.0 mmol, 2.00 equiv)
R5 = LiOH (1.26 g, 30.0 mmol, 3.00 equiv)
solv1 = dioxane (40 mL)
solv2 = H2O (10 mL)
solv3 = THF (40 mL)

Step 1:
SETUP_rbf_(n2)|fpt-3|=TLC;
REACTION_solv1/solv2+R1+R2+R3+R4_temp80_overnight;
WORKUP_dilute-water|extract-EtOAc-x3|wash-brine|dry-Na2SO4|filter|conc;
PURIFICATION_|product-crude

Step 2:
SETUP_rbf;
REACTION_solv3+crude_roomtemp | R5_stir240;
WORKUP_cool-to-0|treat-2MHCl_until-\"pH2\"|extract-EtOAc-x3|wash-brine|dry-Na2SO4|filter|conc;
PURIFICATION_flash-reverse|[MeCN-0.1%TFA]/[H2O-0.1%TFA]-10to90%|product-white-solid";
    let tele_val = validate_dsl_with_chemistry(telescoped).unwrap();
    assert!(
        tele_val.valid,
        "tele issues:\n{}",
        format_issues(&tele_val.issues)
    );
    let tele_prose = decode_dsl_with_table(telescoped, &[], &DecoderOptions::default()).unwrap();
    assert!(
        tele_prose.contains("The crude material was dissolved in THF (40 mL) at room temperature."),
        "tele_prose: {tele_prose}"
    );
    assert!(
        tele_prose.contains("2 M") && tele_prose.contains("HCl until pH 2"),
        "tele_prose: {tele_prose}"
    );
    assert!(
        tele_prose.contains("10\u{2013}90% MeCN with 0.1% TFA/H\u{2082}O with 0.1% TFA"),
        "tele_prose: {tele_prose}"
    );

    // Path 6: Microwave + charcoal + quoted brand solvent eluent
    let microwave = "\
REAGENTS:
PRODUCT = 4-(4-methoxyphenyl)morpholine (820 mg, 85%)
R1 = 4-bromoanisole (935 mg, 5.0 mmol, 1.00 equiv)
R2 = morpholine (653 mg, 7.5 mmol, 1.50 equiv)
R3 = Pd2(dba)3 (92 mg, 0.10 mmol, 0.02 equiv)
R4 = NaOtBu (721 mg, 7.5 mmol, 1.50 equiv)
solv1 = DMF (15 mL)

SETUP_(v-20ml);
REACTION_solv1+R1+R2+R3+R4_microwave150_stir30;
WORKUP_dilute-water|treat-charcoal|filter|extract-EtOAc-x3|wash-brine|dry-MgSO4|filter|conc;
PURIFICATION_flash-normal|\"Polar Express\"/hex-10to40%|product-pale-yellow-oil";
    let mw_val = validate_dsl_with_chemistry(microwave).unwrap();
    assert!(
        mw_val.valid,
        "mw issues:\n{}",
        format_issues(&mw_val.issues)
    );
    let mw_prose = decode_dsl_with_table(microwave, &[], &DecoderOptions::default()).unwrap();
    assert!(mw_prose.contains("activated charcoal"), "{mw_prose}");
    assert!(
        mw_prose.contains("10\u{2013}40% Polar Express/hexanes"),
        "{mw_prose}"
    );

    // Path 7: NaH (1.50 equiv) as R1 before 1.00 equiv R2 + vacuum distillation en-dash bp
    let nah = "\
REAGENTS:
PRODUCT = 1-(allyloxy)butane (936 mg, 82%)
R1 = NaH (600 mg, 15.0 mmol, 1.50 equiv)
R2 = 1-butanol (741 mg, 10.0 mmol, 1.00 equiv)
R3 = allyl bromide (1.33 g, 11.0 mmol, 1.10 equiv)
solv1 = THF (40 mL)

SETUP_~rbf-250ml_(n2);
REACTION_~solv1+R1_susp_temp0 | R2_dropwise_stir30 | R3_dropwise | warm-to-roomtemp_overnight;
WORKUP_quench-satNH4Cl|extract-Et2O-x3|wash-brine|dry-Na2SO4|filter|conc;
PURIFICATION_distill-vacuum-bp78-80|product-colorless-liquid";
    let nah_val = validate_dsl_with_chemistry(nah).unwrap();
    assert!(
        nah_val.valid,
        "nah issues:\n{}",
        format_issues(&nah_val.issues)
    );
    let nah_prose = decode_dsl_with_table(nah, &[], &DecoderOptions::default()).unwrap();
    assert!(
        nah_prose.contains("vacuum distillation (bp 78\u{2013}80 \u{00B0}C)"),
        "nah_prose: {nah_prose}"
    );
}

#[test]
fn offline_mock_llm_encoder_self_correction_and_auto_format_pipeline() {
    let table = vec![
        ReagentTableEntry {
            name: "4-bromoanisole".to_owned(),
            role: Some("starting".to_owned()),
            amount: Some("935 mg".to_owned()),
            mmol: Some(5.0),
            equiv: Some(1.0),
            ..ReagentTableEntry::default()
        },
        ReagentTableEntry {
            name: "morpholine".to_owned(),
            role: Some("reagent".to_owned()),
            amount: Some("653 mg".to_owned()),
            mmol: Some(7.5),
            equiv: Some(1.5),
            ..ReagentTableEntry::default()
        },
    ];

    let (map, formatted) = extract_reagents(&table, "Heated with morpholine in anhydrous DMF.");
    assert_eq!(map.get("1").map(String::as_str), Some("4-bromoanisole"));
    assert_eq!(map.get("2").map(String::as_str), Some("morpholine"));
    assert_eq!(map.get("solv1").map(String::as_str), Some("DMF"));
    assert_eq!(formatted, "1 = 4-bromoanisole, 2 = morpholine, solv1 = DMF");

    let (_fallback_map, fallback_fmt) = extract_reagents(&[], "Mixed neat without named solvent.");
    assert_eq!(fallback_fmt, "solv1 = solvent");

    let short_err = encode_protocol("Too short", &EncoderOptions::default(), |_req| {
        unreachable!("short protocol must fail before calling LLM")
    })
    .unwrap_err();
    assert!(short_err.contains("minimum 20 characters"));

    // Self-correction loop recovers on attempt 1
    let mut requests: Vec<LlmRequest> = Vec::new();
    let opts = EncoderOptions {
        table_data: table.clone(),
        ..EncoderOptions::default()
    };
    let note =
        "4-Bromoanisole (935 mg) and morpholine (653 mg) heated in DMF at 120 C in a sealed vial.";
    let res = encode_protocol(note, &opts, |req| {
        requests.push(req.clone());
        if requests.len() == 1 {
            Ok("```dsl\nREAGENTS:\nPRODUCT = coupled\nR1 = 4-bromoanisole\nsolv1 = DMF\n\nSETUP_v;\nREACTION_solv1+R9_temp120;\n```".to_owned())
        } else {
            Ok("REAGENTS:\nPRODUCT = coupled product\nR1 = 4-bromoanisole\nR2 = morpholine\nsolv1 = DMF\n\nSETUP_(v-20ml);\nREACTION_solv1+R1+R2_temp120_stir60;\nWORKUP_conc;\nPURIFICATION_flash-normal|product-white-solid".to_owned())
        }
    })
    .unwrap();
    assert_eq!(MAX_CORRECTION_ATTEMPTS, 2);
    assert_eq!(res.model, DEFAULT_MODEL);
    assert!(!res.first_pass_clean);
    assert_eq!(res.correction_attempts, 1);
    assert!(res.validation.valid);
    assert!(requests[1].user.contains("R9"));

    // Early stop when error count does not improve
    let mut early_calls = 0usize;
    let stuck = encode_protocol(note, &EncoderOptions::default(), |_req| {
        early_calls += 1;
        Ok("REAGENTS:\nPRODUCT = test\nR1 = a\nsolv1 = DMF\n\nSETUP_rbf;\nREACTION_solv1+R9;\nWORKUP_dil-water;".to_owned())
    })
    .unwrap();
    assert_eq!(early_calls, 2);
    assert_eq!(stuck.correction_attempts, 1);
    assert!(!stuck.validation.valid);

    // End-to-end auto_format_protocol rehydrates generic placeholders from table roles
    let mut table_with_product = table;
    table_with_product.push(ReagentTableEntry {
        name: "4-(4-methoxyphenyl)morpholine".to_owned(),
        role: Some("product".to_owned()),
        ..ReagentTableEntry::default()
    });
    let af_opts = EncoderOptions {
        table_data: table_with_product,
        ..EncoderOptions::default()
    };
    let af = auto_format_protocol(note, &af_opts, |_req| {
        Ok("REAGENTS:\nPRODUCT = the product\nR1 = 4-bromoanisole\nR2 = morpholine\nsolv1 = DMF\n\nSETUP_(v-20ml);\nREACTION_solv1+R1+R2_temp120_stir60;\nWORKUP_conc;\nPURIFICATION_|product-white-solid".to_owned())
    })
    .unwrap();
    assert!(af.validation.valid);
    let decoded = af.decoded_protocol.unwrap();
    assert!(decoded.contains("4-bromoanisole"), "decoded: {decoded}");
    assert!(
        decoded.contains("4-(4-methoxyphenyl)morpholine"),
        "decoded: {decoded}"
    );
}

#[test]
fn reaction_sparge_until_and_treat_sonicate_until_render_cleanly() {
    let dsl = "\
REAGENTS:
PRODUCT = ketone aldehyde (180 mg, 81%)
R1 = alkene substrate (200 mg, 1.0 mmol, 1.00 equiv)
R2 = thiourea (91 mg, 1.2 mmol, 1.20 equiv)
solv1 = MeOH (10 mL, 0.1 M)

SETUP_rbf-25ml_(n2)|=TLC;
REACTION_solv1+R1_cool-to--78 | sparge-O3_until-\"persistent blue color\" | sparge-n2_stir5 | treat-R2_sonicate15 | treat-2MHCl_until-\"pH2\";
WORKUP_extract-EtOAc-x3|wash-brine|dry-Na2SO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/hex-15%|product-colorless-oil";

    let val = validate_compact_dsl(dsl, ValidatorOptions::default()).unwrap();
    assert!(val.valid, "issues: {}", format_issues(&val.issues));

    let prose = decode_dsl_with_table(dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        prose.contains("sparged with O\u{2083} until persistent blue color"),
        "prose: {prose}"
    );
    assert!(
        prose.contains(
            "treated with thiourea (91 mg, 1.20 mmol, 1.20 Eq.) and sonicated for 15 min"
        ) || (prose.contains("treated with thiourea") && prose.contains("sonicated for 15 min")),
        "prose: {prose}"
    );
    assert!(
        !prose.contains("2MHCl_until") && prose.contains("until pH 2"),
        "prose: {prose}"
    );

    let dsl_quench = dsl.replace("treat-2MHCl_until-\"pH2\"", "quench-2MHCl_until-\"pH2\"");
    let quench_val = validate_compact_dsl(&dsl_quench, ValidatorOptions::default()).unwrap();
    assert!(
        quench_val.valid,
        "issues: {}",
        format_issues(&quench_val.issues)
    );
    let quench_prose = decode_dsl_with_table(&dsl_quench, &[], &DecoderOptions::default()).unwrap();
    assert!(
        quench_prose.contains("The reaction was quenched with 2 M aq. HCl until pH 2."),
        "quench_prose: {quench_prose}"
    );
}

#[test]
fn reagent_header_accepts_flexible_formats_and_catches_duplicates_negatives_and_chemical_prefix_case(
) {
    use chem_protocol_dsl::protocol_dsl::phrases::capitalize;

    assert_eq!(capitalize("n-BuLi"), "n-BuLi");
    assert_eq!(capitalize("tert-BuOK"), "tert-BuOK");
    assert_eq!(capitalize("cis-2-butene"), "cis-2-butene");
    assert_eq!(capitalize("o-xylene"), "o-xylene");
    assert_eq!(capitalize("ketone"), "Ketone");

    // Flexible reagent formats (omitted amounts, mixed units, solutions) stay valid
    let flexible = "\
REAGENTS:
PRODUCT = target alcohol
R1 = 2-methylcyclohexanone (112 mg, 1.0 mmol, 1.0 eq.)
R2 = n-BuLi (0.48 mL, 1.2 equiv, 2.5 M in hexanes)
R3 = anhydrous CeCl3
solv1 = THF (5 mL)

SETUP_rbf-25ml_(n2)|=TLC;
REACTION_solv1+R1_cool-to--78 | R2_add-dropwise_stir30 | R3_stir15;
WORKUP_quench-NH4Cl|extract-EtOAc-x2|dry-MgSO4|filter|conc;
PURIFICATION_none";

    let ok_res = validate_compact_dsl(flexible, ValidatorOptions::default()).unwrap();
    assert!(ok_res.valid, "issues: {}", format_issues(&ok_res.issues));
    let decoded = decode_dsl_with_table(flexible, &[], &DecoderOptions::default()).unwrap();
    assert!(
        decoded.contains("n-BuLi") && !decoded.contains("N-BuLi"),
        "decoded: {decoded}"
    );

    // Duplicate keys and non-positive quantities fail deterministically
    let bad = "\
REAGENTS:
PRODUCT = target alcohol (50 mg, 72%)
R1 = benzaldehyde (0 mg, 1.0 mmol)
R1 = duplicate key (-0.5 mmol)
solv1 = THF (5 mL)

SETUP_rbf|=TLC;
REACTION_solv1+R1_roomtemp_stir15;
WORKUP_conc;
PURIFICATION_none";

    let bad_res = validate_compact_dsl(bad, ValidatorOptions::default()).unwrap();
    assert!(!bad_res.valid, "expected duplicate/negative errors");
    let rendered = format_issues(&bad_res.issues);
    assert!(
        rendered.contains("Duplicate key \"R1\""),
        "issues: {rendered}"
    );
    assert!(
        rendered.contains("Non-positive quantity \"0 mg\"")
            && rendered.contains("Non-positive quantity \"-0.5 mmol\""),
        "issues: {rendered}"
    );
}

#[test]
fn duration_24hr_and_multiday_never_collapse_to_overnight() {
    use chem_protocol_dsl::protocol_dsl::phrases::format_minutes;

    assert_eq!(format_minutes(1440), "24 h");
    assert_eq!(format_minutes(2880), "48 h");

    let base_reagents =
        "REAGENTS:\nPRODUCT = product\nR1 = substrate\nR2 = reagent\nsolv1 = DMF\n\nSETUP_rbf;\n";
    let tail = "\nWORKUP_none;\nPURIFICATION_none";

    let dsl_24h = format!("{base_reagents}REACTION_solv1+R1_temp80_stir24hr;{tail}");
    let prose_24h = decode_dsl_with_table(&dsl_24h, &[], &DecoderOptions::default()).unwrap();
    assert!(
        prose_24h.contains("stirred for 24 h.") && !prose_24h.contains("overnight"),
        "24hr must not collapse to overnight: {prose_24h}"
    );

    let dsl_3days = format!("{base_reagents}REACTION_solv1+R1_temp80_stir3days;{tail}");
    let prose_3days = decode_dsl_with_table(&dsl_3days, &[], &DecoderOptions::default()).unwrap();
    assert!(
        prose_3days.contains("stirred for 3 days.") && !prose_3days.contains("for overnight"),
        "3days must not collapse to for overnight: {prose_3days}"
    );

    let dsl_48h = format!("{base_reagents}REACTION_solv1+R1_temp80 | R2_stir48hr;{tail}");
    let prose_48h = decode_dsl_with_table(&dsl_48h, &[], &DecoderOptions::default()).unwrap();
    assert!(
        prose_48h.contains("stirred for 48 h.") && !prose_48h.contains("overnight"),
        "48hr must not collapse to overnight: {prose_48h}"
    );

    let dsl_1day_frac =
        format!("{base_reagents}REACTION_solv1+R1_temp80 | R2_stir1day | R2_stir1.5hr;{tail}");
    let prose_1day_frac =
        decode_dsl_with_table(&dsl_1day_frac, &[], &DecoderOptions::default()).unwrap();
    assert!(
        prose_1day_frac.contains("stirred for 1 day."),
        "1day failed: {prose_1day_frac}"
    );
    assert!(
        prose_1day_frac.contains("stirred for 1 h 30 min."),
        "1.5hr failed: {prose_1day_frac}"
    );
}

#[test]
fn first_phase_preserves_inline_cooling_delivery_endpoints_crude_and_sonication() {
    let oz_dsl = "\
REAGENTS:
PRODUCT = nonanal
R1 = 1-Decene (1.40 g, 10.0 mmol, 1.00 equiv)
solv1 = DCM
solv2 = MeOH

SETUP_vessel|sparge-O3|=TLC;
REACTION_solv1/solv2+R1_cool-to--78 | sparge-O3_until-\"persistent blue color\";
WORKUP_conc;
PURIFICATION_none";
    let oz_prose = decode_dsl_with_table(oz_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        oz_prose.contains("cooled to \u{2212}78 \u{00B0}C"),
        "inline cool-to--78 dropped in first phase: {oz_prose}"
    );

    let son_dsl = "\
REAGENTS:
PRODUCT = product
R1 = substrate
solv1 = THF

SETUP_rbf;
REACTION_solv1+R1_sonicate-until-dissolved;
WORKUP_none;
PURIFICATION_none";
    let son_prose = decode_dsl_with_table(son_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        son_prose.contains("sonicated until dissolved") && !son_prose.contains("until homogeneous"),
        "sonicate-until-dissolved should keep dissolved endpoint: {son_prose}"
    );

    let ep_dsl = "\
REAGENTS:
PRODUCT = product
R1 = substrate
solv1 = THF

SETUP_rbf;
REACTION_solv1+R1_roomtemp_until-complete;
WORKUP_none;
PURIFICATION_none";
    let ep_prose = decode_dsl_with_table(ep_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        ep_prose.contains("until complete"),
        "first phase _until-complete dropped: {ep_prose}"
    );

    let crude_dsl = "\
REAGENTS:
PRODUCT = product
solv1 = THF (10 mL)

SETUP_rbf;
REACTION_solv1+crude_roomtemp;
WORKUP_none;
PURIFICATION_none";
    let crude_prose = decode_dsl_with_table(crude_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        crude_prose.contains("crude material"),
        "first phase crude dropped: {crude_prose}"
    );

    let seq_dsl = "\
REAGENTS:
PRODUCT = product
R1 = substrate
R2 = acid
R3 = catalyst
solv1 = THF (10 mL)
solv2 = MeOH (20 mL)

SETUP_rbf;
REACTION_solv1+R1 | R2_add-dropwise_until-\"pH11\" | R3_sonicate15 | _temp0_stir30 | solv2_dropwise;
WORKUP_none;
PURIFICATION_none";
    let seq_prose = decode_dsl_with_table(seq_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        seq_prose.contains("dropwise"),
        "add-dropwise dropped: {seq_prose}"
    );
    assert!(
        seq_prose.contains("until pH 11"),
        "_until-\"pH11\" dropped: {seq_prose}"
    );
    assert!(
        seq_prose.contains("sonicated for 15 min"),
        "_sonicate15 dropped: {seq_prose}"
    );
    assert!(
        seq_prose.contains("stirred at 0 \u{00B0}C for 30 min"),
        "_temp0_stir30 dropped: {seq_prose}"
    );
    assert!(
        seq_prose.contains("MeOH (20 mL) was added dropwise"),
        "sequential solv2 amount dropped: {seq_prose}"
    );
}

#[test]
fn stock_solution_handles_hyphenated_solvents_temp_and_endpoints() {
    let dsl = "\
REAGENTS:
PRODUCT = product
R1 = substrate (1.0 g)
R2 = KOtBu (1.1 g)
solv1 = THF (20 mL)

SETUP_rbf_(n2);
REACTION_solv1+R1 | [R2-t-BuOH-1.0M]_temp-78_dropwise15_stir30 | [R2-1,4-dioxane-0.5M]_dropwise | [R2-2-MeTHF-2.0M]_until-complete;
WORKUP_none;
PURIFICATION_none";
    let prose = decode_dsl_with_table(dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        prose.contains("1.0M in t-BuOH") && !prose.contains("BuOH in t"),
        "t-BuOH mangled: {prose}"
    );
    assert!(
        prose.contains("at \u{2212}78 \u{00B0}C"),
        "stock _temp-78 dropped: {prose}"
    );
    assert!(
        prose.contains("dropwise over 15 min"),
        "stock dropwise15 dropped: {prose}"
    );
    assert!(
        prose.contains("stirred for 30 min"),
        "stock stir30 dropped: {prose}"
    );
    assert!(
        prose.contains("0.5M in 1,4-dioxane"),
        "1,4-dioxane mangled: {prose}"
    );
    assert!(
        prose.contains("2.0M in 2-MeTHF"),
        "2-MeTHF mangled: {prose}"
    );
    assert!(
        prose.contains("until complete"),
        "stock _until-complete dropped: {prose}"
    );

    let multi_dsl = "\
REAGENTS:
PRODUCT = product
R1 = substrate
R2 = n-BuLi
solv1 = THF

SETUP_rbf_(n2);
REACTION_solv1_temp-78 | R1+[R2-THF-1.0M];
WORKUP_none;
PURIFICATION_none";
    let multi_prose = decode_dsl_with_table(multi_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        multi_prose.contains("1.0M in THF") && !multi_prose.contains("[R2-THF-1.0M]"),
        "stock inside R1+combo passed raw bracket: {multi_prose}"
    );
}

#[test]
fn workup_preserves_chronological_order_and_all_valid_tokens() {
    let order_dsl = "\
REAGENTS:
PRODUCT = clean compound
R1 = substrate
solv1 = EtOAc

SETUP_rbf;
REACTION_solv1+R1_roomtemp;
WORKUP_extract-EtOAc-x3|wash-brine|dry-Na2SO4|filter|conc|treat-charcoal|filter|conc;
PURIFICATION_none";
    let order_prose = decode_dsl_with_table(order_dsl, &[], &DecoderOptions::default()).unwrap();
    let idx_ext = order_prose.find("extracted with EtOAc").unwrap();
    let idx_wash = order_prose.find("washed with brine").unwrap();
    let idx_dry = order_prose.find("dried over Na\u{2082}SO\u{2084}").unwrap();
    let idx_charcoal = order_prose.find("activated charcoal").unwrap();
    let second_part = &order_prose[idx_charcoal..];
    assert!(
        idx_ext < idx_wash && idx_wash < idx_dry && idx_dry < idx_charcoal,
        "workup order scrambled: {order_prose}"
    );
    assert!(
        second_part.contains("filtered") && second_part.contains("concentrated"),
        "missing filter/conc after charcoal: {order_prose}"
    );
    assert!(
        !order_prose.contains("concentrated, filtered, and concentrated"),
        "charcoal/conc scrambled together: {order_prose}"
    );

    let tokens_dsl = "\
REAGENTS:
PRODUCT = clean compound
R1 = substrate
R2 = aqueous NaOH (5 mL, 10%)
solv1 = EtOAc

SETUP_rbf;
REACTION_solv1+R1_roomtemp;
WORKUP_conc-40C|pHAdj-2|saltNaCl|triturate-Et2O|precipitate-hex;
PURIFICATION_none";
    let tokens_prose = decode_dsl_with_table(tokens_dsl, &[], &DecoderOptions::default()).unwrap();
    for expected in [
        "concentrated at 40 \u{00B0}C",
        "adjusted to pH 2",
        "saturated with solid NaCl",
        "triturated with Et\u{2082}O",
        "precipitated from hexanes",
    ] {
        assert!(
            tokens_prose.contains(expected),
            "missing '{expected}' in: {tokens_prose}"
        );
    }

    let part_dsl = "\
REAGENTS:
PRODUCT = clean compound
R1 = substrate
R2 = additive (100 mg, 1.0 mmol)
solv1 = EtOAc

SETUP_rbf;
REACTION_solv1+R1_roomtemp;
WORKUP_partition-sat-NH4Cl-EtOAc|treat-R2_stir30|quench-3MHCl|wash-0.5MNaOH;
PURIFICATION_none";
    let part_prose = decode_dsl_with_table(part_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        part_prose.contains("partitioned between sat. aq. NH\u{2084}Cl and EtOAc.")
            && !part_prose.contains("between sat and EtOAc"),
        "partition hyphen bug: {part_prose}"
    );
    assert!(
        part_prose.contains("additive (100 mg, 1.00 mmol)")
            && part_prose.contains("stirred for 30 min"),
        "treat-R2 amount/stir bug: {part_prose}"
    );
    assert!(
        part_prose.contains("3 M aq. HCl"),
        "3MHCl expansion failed: {part_prose}"
    );
    assert!(
        part_prose.contains("0.5 M aq. NaOH"),
        "0.5MNaOH expansion failed: {part_prose}"
    );
}

#[test]
fn purification_handles_all_validated_methods_loadings_distillation_bp_and_articles() {
    let cases = [
        (
            "PURIFICATION_ptlc-silica|EtOAc/hex-20%|product-off-white-solid",
            "preparative TLC",
            "20% EtOAc/hexanes",
            "as an off-white solid",
        ),
        (
            "PURIFICATION_prepHPLC|MeCN/H2O-10to90%|product-orange-oil",
            "preparative HPLC",
            "10\u{2013}90% MeCN/H\u{2082}O",
            "as an orange oil",
        ),
        (
            "PURIFICATION_cc-silica|EtOAc/hex-10%|product-oil",
            "column chromatography",
            "10% EtOAc/hexanes",
            "as an oil",
        ),
        (
            "PURIFICATION_gravity-silica|EtOAc/hex-10%|product-white-solid",
            "gravity column chromatography",
            "10% EtOAc/hexanes",
            "as a white solid",
        ),
    ];

    for (purif_line, exp_method, exp_eluent, exp_app) in cases {
        let dsl = format!(
            "REAGENTS:\nPRODUCT = target\nR1 = sub\nsolv1 = THF\n\nSETUP_rbf;\nREACTION_solv1+R1_roomtemp;\nWORKUP_conc;\n{purif_line}"
        );
        let val = validate_compact_dsl(&dsl, ValidatorOptions::default()).unwrap();
        assert!(val.valid, "issues: {}", format_issues(&val.issues));
        let prose = decode_dsl_with_table(&dsl, &[], &DecoderOptions::default()).unwrap();
        assert!(prose.contains(exp_method), "missing {exp_method}: {prose}");
        assert!(prose.contains(exp_eluent), "missing {exp_eluent}: {prose}");
        assert!(prose.contains(exp_app), "missing {exp_app}: {prose}");
        assert!(!prose.contains(". ("), "malformed leading paren: {prose}");
    }

    let load_dry_dsl = "REAGENTS:\nPRODUCT = target\nR1 = sub\nsolv1 = THF\n\nSETUP_rbf;\nREACTION_solv1+R1_roomtemp;\nWORKUP_conc;\nPURIFICATION_load-dry|flash-normal|EtOAc/hex-10%|product-white-solid";
    let load_dry = decode_dsl_with_table(load_dry_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        load_dry.contains("dry-loaded"),
        "load-dry missing: {load_dry}"
    );

    let load_dcm_dsl = "REAGENTS:\nPRODUCT = target\nR1 = sub\nsolv1 = THF\n\nSETUP_rbf;\nREACTION_solv1+R1_roomtemp;\nWORKUP_conc;\nPURIFICATION_load-DCM|flash-normal|EtOAc/hex-10%|product-white-solid";
    let load_dcm = decode_dsl_with_table(load_dcm_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        load_dcm.contains("in CH\u{2082}Cl\u{2082}"),
        "load-DCM missing: {load_dcm}"
    );

    let load_direct_no_method = "REAGENTS:\nPRODUCT = target\nR1 = sub\nsolv1 = THF\n\nSETUP_rbf;\nREACTION_solv1+R1_roomtemp;\nWORKUP_none;\nPURIFICATION_load-direct|EtOAc/hex-10to25%";
    let direct_prose =
        decode_dsl_with_table(load_direct_no_method, &[], &DecoderOptions::default()).unwrap();
    assert!(
        direct_prose.contains("loaded directly")
            && direct_prose.contains("10\u{2013}25% EtOAc/hexanes"),
        "load-direct without product- dropped purification: {direct_prose}"
    );

    let eluent_only = "REAGENTS:\nPRODUCT = target\nR1 = sub\nsolv1 = THF\n\nSETUP_rbf;\nREACTION_solv1+R1_roomtemp;\nWORKUP_conc;\nPURIFICATION_EtOAc/hex-10to25%|product-white-solid";
    let eluent_prose = decode_dsl_with_table(eluent_only, &[], &DecoderOptions::default()).unwrap();
    assert!(
        eluent_prose.contains("column chromatography (10\u{2013}25% EtOAc/hexanes)"),
        "eluent-only purification missing method lead-in: {eluent_prose}"
    );

    let distill_mmhg = "REAGENTS:\nPRODUCT = distillate\nR1 = sub\nsolv1 = neat\n\nSETUP_rbf;\nREACTION_solv1+R1_roomtemp;\nWORKUP_none;\nPURIFICATION_distill-vacuum-45C-10mmHg|product-colorless-liquid";
    let distill_prose =
        decode_dsl_with_table(distill_mmhg, &[], &DecoderOptions::default()).unwrap();
    assert!(
        distill_prose.contains("vacuum distillation (bp 45 \u{00B0}C, 10 mmHg)"),
        "distill mmHg failed: {distill_prose}"
    );

    let telescope_dsl = "REAGENTS:\nPRODUCT = crude intermediate\nR1 = sub\nsolv1 = THF\n\nSETUP_rbf;\nREACTION_solv1+R1_roomtemp;\nWORKUP_conc;\nPURIFICATION_telescope-next";
    let tele_prose = decode_dsl_with_table(telescope_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        tele_prose.contains("carried forward directly"),
        "telescope-next dropped: {tele_prose}"
    );
}

#[test]
fn setup_handles_all_validated_vessels_closures_degassing_articles_and_step2_context() {
    for (vessel, expected_article) in [
        ("autoclave", "an autoclave"),
        ("NMRtube", "an NMR tube"),
        ("erlenmeyer", "an Erlenmeyer flask"),
        ("pressure-flask", "a pressure flask"),
    ] {
        let dsl = format!(
            "REAGENTS:\nPRODUCT = p\nR1 = a\nsolv1 = THF\n\nSETUP_{vessel};\nREACTION_solv1+R1_roomtemp;\nWORKUP_none;\nPURIFICATION_none"
        );
        let prose = decode_dsl_with_table(&dsl, &[], &DecoderOptions::default()).unwrap();
        assert!(
            prose.contains(expected_article),
            "{vessel} should render '{expected_article}': {prose}"
        );
    }

    let seal_dsl = "\
REAGENTS:
PRODUCT = p
R1 = a
solv1 = THF

SETUP_(~v-20ml)|teflon-cap|degas-ar|vac-fill-n2-x3|azeotrope-toluene;
REACTION_solv1+R1_roomtemp;
WORKUP_none;
PURIFICATION_none";
    let val = validate_compact_dsl(seal_dsl, ValidatorOptions::default()).unwrap();
    assert!(val.valid, "issues: {}", format_issues(&val.issues));
    let seal_prose = decode_dsl_with_table(seal_dsl, &[], &DecoderOptions::default()).unwrap();
    for expected in [
        "flame-dried",
        "sealed",
        "PTFE screw cap",
        "degassed with Ar",
        "evacuated and backfilled with N\u{2082} (3\u{00D7})",
        "azeotropically dried with toluene",
    ] {
        assert!(
            seal_prose.contains(expected),
            "missing '{expected}' in: {seal_prose}"
        );
    }

    let cond_dsl = "\
REAGENTS:
PRODUCT = p
R1 = a
solv1 = THF

SETUP_rbf-/dry-ice/|stopper|FPT;
REACTION_solv1+R1_roomtemp;
WORKUP_none;
PURIFICATION_none";
    let cond_prose = decode_dsl_with_table(cond_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        cond_prose.contains("dry-ice condenser"),
        "missing dry-ice condenser: {cond_prose}"
    );
    assert!(
        cond_prose.contains("glass stopper"),
        "missing glass stopper: {cond_prose}"
    );
    assert!(
        cond_prose.contains("freeze-pump-thaw cycles"),
        "missing FPT: {cond_prose}"
    );

    let step2_dsl = "\
REAGENTS:
PRODUCT = final product
R1 = substrate
R2 = coupling partner
solv1 = DCM (10 mL)
solv2 = toluene (15 mL)

SETUP_rbf;
REACTION_solv1+R1_roomtemp;
WORKUP_conc;
SETUP_schlenk-50ml_(ar)|fpt-3;
REACTION_solv2+crude+R2_temp80_stir60;
WORKUP_conc;
PURIFICATION_|product-white-solid";
    let step2_prose = decode_dsl_with_table(step2_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        step2_prose.contains("50 mL Schlenk flask"),
        "step 2 Schlenk setup dropped: {step2_prose}"
    );
    assert!(
        step2_prose.contains("under Ar"),
        "step 2 Ar dropped: {step2_prose}"
    );
    assert!(
        step2_prose.contains("3 freeze-pump-thaw cycles"),
        "step 2 fpt-3 dropped: {step2_prose}"
    );
}

#[test]
fn decode_dsl_with_table_uses_independent_role_counters() {
    let entries = vec![
        ReagentTableEntry {
            name: "benzaldehyde".to_owned(),
            amount: Some("1.06 g".to_owned()),
            mmol: Some(10.0),
            equiv: Some(1.0),
            role: Some("starting".to_owned()),
            ..ReagentTableEntry::default()
        },
        ReagentTableEntry {
            name: "NaBH4".to_owned(),
            amount: Some("378 mg".to_owned()),
            mmol: Some(10.0),
            equiv: Some(1.0),
            role: Some("reagent".to_owned()),
            ..ReagentTableEntry::default()
        },
        ReagentTableEntry {
            name: "MeOH".to_owned(),
            amount: Some("25 mL".to_owned()),
            role: Some("solvent".to_owned()),
            ..ReagentTableEntry::default()
        },
    ];
    let dsl = "\
REAGENTS:
PRODUCT = benzyl alcohol
R1 = {{SM}}
R2 = NaBH4
solv1 = {{solvent}}

SETUP_rbf;
REACTION_solv1+R1_temp0 | R2_portions_stir60;
WORKUP_conc;
PURIFICATION_none";
    let prose = decode_dsl_with_table(dsl, &entries, &DecoderOptions::default()).unwrap();
    assert!(
        prose.contains("MeOH (25 mL)"),
        "solvent table index shifted past solv1: {prose}"
    );
    assert!(
        prose.contains("benzaldehyde (1.06 g, 10.00 mmol, 1.00 Eq.)"),
        "R1 binding failed: {prose}"
    );

    let reordered_entries = vec![
        ReagentTableEntry {
            name: "benzyl alcohol".to_owned(),
            role: Some("product".to_owned()),
            ..ReagentTableEntry::default()
        },
        ReagentTableEntry {
            name: "MeOH".to_owned(),
            amount: Some("25 mL".to_owned()),
            role: Some("solvent".to_owned()),
            ..ReagentTableEntry::default()
        },
        ReagentTableEntry {
            name: "benzaldehyde".to_owned(),
            amount: Some("1.06 g".to_owned()),
            mmol: Some(10.0),
            equiv: Some(1.0),
            role: Some("starting".to_owned()),
            ..ReagentTableEntry::default()
        },
    ];
    let dsl2 = "\
REAGENTS:
PRODUCT = {{pdt}}
R1 = benzaldehyde
solv1 = MeOH

SETUP_rbf;
REACTION_solv1+R1_roomtemp;
WORKUP_none;
PURIFICATION_|product-colorless-oil";
    let prose2 =
        decode_dsl_with_table(dsl2, &reordered_entries, &DecoderOptions::default()).unwrap();
    assert!(
        prose2.contains("MeOH (25 mL)"),
        "reordered solvent shifted: {prose2}"
    );
    assert!(
        prose2.contains("1.06 g") && prose2.contains("benzyl alcohol"),
        "reordered R1/product binding failed: {prose2}"
    );
}

#[test]
fn reagent_header_parses_nospace_units_and_decimal_temperatures() {
    use chem_protocol_dsl::protocol_dsl::phrases::format_temperature;

    assert_eq!(format_temperature("37.5"), "37.5 \u{00B0}C");
    assert_eq!(format_temperature("--78.5"), "\u{2212}78.5 \u{00B0}C");
    assert_eq!(format_temperature("40C"), "40 \u{00B0}C");

    let dsl = "\
REAGENTS:
PRODUCT = compound (2.4a) (2.5 g, 85%)
R1 = substrate (5g, 25 mmol, 1.0 eq.)
R2 = n-BuLi (2.5M in hexanes, 12mL, 30 mmol, 1.2 eq.)
solv1 = THF (1L)

SETUP_rbf;
REACTION_solv1+R1_temp37.5 | R2_temp--78.5_stir30;
WORKUP_conc;
PURIFICATION_none";
    let parsed = parse_compact_dsl(dsl);
    assert_eq!(parsed.product, "compound (2.4a)");
    let r1_amt = parsed.reagents["R1"].amount.as_ref().unwrap();
    assert_eq!(r1_amt.as_str(), "5g");
    assert_eq!(r1_amt.get(), Some(MassMg::new(5000.0).unwrap()));
    let r2_conc = parsed.reagents["R2"].concentration.as_ref().unwrap();
    assert_eq!(r2_conc.as_str(), "2.5 M in hexanes");
    assert_eq!(r2_conc.get(), Some(MolarityM::new(2.5).unwrap()));
    let r2_vol = parsed.reagents["R2"].volume.as_ref().unwrap();
    assert_eq!(r2_vol.as_str(), "12mL");
    assert_eq!(r2_vol.get(), Some(VolumeMl::new(12.0).unwrap()));
    let solv1_vol = parsed.reagents["solv1"].volume.as_ref().unwrap();
    assert_eq!(solv1_vol.as_str(), "1L");
    assert_eq!(solv1_vol.get(), Some(VolumeMl::new(1000.0).unwrap()));
    let prod_amt = parsed.product_amount.as_ref().unwrap();
    assert_eq!(prod_amt.as_str(), "2.5 g");
    assert_eq!(prod_amt.get(), Some(MassMg::new(2500.0).unwrap()));
    let prod_yld = parsed.product_yield.as_ref().unwrap();
    assert_eq!(prod_yld.as_str(), "85%");
    assert_eq!(prod_yld.get(), Some(Percent::new(85.0).unwrap()));

    let ir = compact_dsl_to_protocol_ir(&parsed);
    let r1 = ir.reagents.iter().find(|r| r.id == "R1").unwrap();
    let r2 = ir.reagents.iter().find(|r| r.id == "R2").unwrap();
    let solv1 = ir.reagents.iter().find(|r| r.id == "solv1").unwrap();
    assert_eq!(r1.mass_mg, Some(5000.0));
    assert_eq!(r2.molarity_m, Some(2.5));
    assert_eq!(r2.volume_ml, Some(12.0));
    assert_eq!(solv1.volume_ml, Some(1000.0));

    let bad = "\
REAGENTS:
PRODUCT = p
R1 = substrate (-5g)
R2 = other (0g)
solv1 = THF

SETUP_rbf;
REACTION_solv1+R1+R2_roomtemp;
WORKUP_none;
PURIFICATION_none";
    let bad_res = validate_compact_dsl(bad, ValidatorOptions::default()).unwrap();
    assert!(
        !bad_res.valid,
        "negative/zero no-space amounts must fail validation"
    );
    let formatted = format_issues(&bad_res.issues);
    assert!(
        formatted.contains("-5g") && formatted.contains("0g"),
        "expected both -5g and 0g diagnostics: {formatted}"
    );
}

#[test]
fn typed_parsed_value_ast_roundtrips_and_enforces_header_bounds() {
    let dsl = "\
REAGENTS:
PRODUCT = ester product (2.5 mL, 88%)
R1 = substrate (500 µg, 0.01 mol, 1.0 eq.)
R2 = n-BuLi (2.5 M in hexanes, 4.0 mL, 10 mmol, 1.0 equiv)
solv1 = THF (20 mL, 0.5 M)

SETUP_~rbf-250ml_(n2)|=LCMS;
REACTION_solv1+R1_temp0 | [R2-THF-2.5M]_dropwise15_stir30;
WORKUP_extract-EtOAc-x3|conc-azeotrope-toluene-40C-x2;
PURIFICATION_distill-vacuum-45C-10mmHg|product-colorless-oil";

    let parsed = parse_compact_dsl(dsl);
    assert_eq!(parsed.product_amount.as_ref().unwrap().as_str(), "2.5 mL");
    assert_eq!(parsed.product_amount.as_ref().unwrap().get(), None);
    assert_eq!(
        parsed.product_yield.as_ref().unwrap().get(),
        Some(Percent::new(88.0).unwrap())
    );
    assert_eq!(
        parsed.reagents["R1"].amount.as_ref().unwrap().get(),
        Some(MassMg::new(0.5).unwrap())
    );
    assert_eq!(
        parsed.reagents["R1"].mmol.as_ref().unwrap().get(),
        Some(MolesMmol::new(10.0).unwrap())
    );

    // Typed AST survives JSON serialization/deserialization cleanly
    let json = serde_json::to_string(&parsed).unwrap();
    let roundtripped: ParsedDsl = serde_json::from_str(&json).unwrap();
    assert_eq!(roundtripped, parsed);

    let val = validate_dsl_with_chemistry(dsl).unwrap();
    assert!(val.valid, "issues: {}", format_issues(&val.issues));
    let prose = decode_dsl_with_table(dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(prose.contains("2.5 mL, 88% yield"), "prose: {prose}");
    assert!(
        prose.contains("vacuum distillation (bp 45 \u{00B0}C, 10 mmHg)"),
        "prose: {prose}"
    );

    // Overwritten non-positive slot (0g followed by 5g), 0 M molarity, and >100% yield are all caught
    let invalid_dsl = "\
REAGENTS:
PRODUCT = p (120%)
R1 = sub (0g, 5g, 1.0 mmol, 1.0 equiv)
R2 = base (0 M in THF)
solv1 = THF

SETUP_rbf;
REACTION_solv1+R1+R2_roomtemp;
WORKUP_none;
PURIFICATION_none";

    let bad = validate_dsl_with_chemistry(invalid_dsl).unwrap();
    assert!(!bad.valid);
    assert!(bad.has_code(DslIssueCode::NonPositiveQuantity));
    assert!(bad.has_code(DslIssueCode::YieldOutOfRange));
    let np_count = bad
        .issues
        .iter()
        .filter(|i| {
            i.section == DslIssueSection::Reagents && i.code == DslIssueCode::NonPositiveQuantity
        })
        .count();
    assert_eq!(
        np_count, 2,
        "expected both overwritten 0g and 0 M flagged: {:?}",
        bad.issues
    );
    assert!(bad.issues.iter().any(|i| {
        i.section == DslIssueSection::Chemistry && i.code == DslIssueCode::YieldOutOfRange
    }));
}

#[test]
fn typed_setup_info_closed_sets_and_custom_glassware_fallback() {
    let setup_parr = parse_setup("SETUP_~rbf-250ml_(n2)|H2-50psi-80C|=LCMS;");
    assert!(setup_parr.dried);
    assert!(setup_parr.sealed);
    assert_eq!(
        setup_parr.atmosphere,
        Some(SetupAtmosphere::Standard(Atmosphere::Nitrogen))
    );
    assert_eq!(
        setup_parr.vessel_size,
        Some(VesselSize::Ml(VolumeMl::new(250.0).unwrap()))
    );
    assert_eq!(setup_parr.monitor, Some(MonitorMethod::Lcms));
    let press = setup_parr.pressure.as_ref().unwrap();
    assert_eq!(press.gas, SetupAtmosphere::Standard(Atmosphere::Hydrogen));
    assert_eq!(
        press.pressure,
        Pressure::new(50.0, PressureUnit::Psi).unwrap()
    );
    assert_eq!(press.temperature.unwrap().get(), 80.0);

    let setup_dram = parse_setup("SETUP_v-8dram|CO-balloon;");
    assert_eq!(setup_dram.vessel_size, Some(VesselSize::Drams(8.0)));
    assert_eq!(setup_dram.vessel_size.unwrap().format_prose(), "8-dram");
    assert_eq!(
        setup_dram.atmosphere,
        Some(SetupAtmosphere::Other("co".to_owned()))
    );
    assert_eq!(
        setup_dram.atmosphere.as_ref().unwrap().to_ir_atmosphere(),
        Atmosphere::Air
    );
    assert_eq!(setup_dram.atmosphere.as_ref().unwrap().format_prose(), "CO");

    let setup_liter = parse_setup("SETUP_rbf-1L;");
    assert_eq!(setup_liter.vessel_size, Some(VesselSize::Liters(1.0)));
    assert_eq!(setup_liter.vessel_size.unwrap().volume_ml().get(), 1000.0);
    assert_eq!(setup_liter.vessel_size.unwrap().format_prose(), "1 L");

    // Custom free-form glassware stays lenient (Warning only) and decodes cleanly
    let custom_dsl = "\
REAGENTS:
PRODUCT = target
R1 = substrate
solv1 = THF

SETUP_custom-jacketed-vessel-100ml_(ar);
REACTION_solv1+R1_roomtemp;
WORKUP_none;
PURIFICATION_none";

    let parsed = parse_compact_dsl(custom_dsl);
    assert!(matches!(
        &parsed.steps[0].tokens,
        DslStepTokens::Setup(s)
            if matches!(s.tokens.as_slice(), [SetupToken::Raw(r)] if r == "custom-jacketed-vessel-100ml_(ar)")
                && s.info.vessel == "custom-jacketed-vessel"
                && s.info.vessel_size == Some(VesselSize::Ml(VolumeMl::new(100.0).unwrap()))
                && s.info.atmosphere == Some(SetupAtmosphere::Standard(Atmosphere::Argon))
    ));
    let val = validate_compact_dsl(custom_dsl, ValidatorOptions::default()).unwrap();
    assert!(val.valid, "custom glassware should warn, not fail");
    assert!(val.has_code(DslIssueCode::UnknownSetupToken));
    let ir_custom = compact_dsl_to_protocol_ir(&parsed);
    assert_eq!(ir_custom.vessel.as_deref(), Some("custom-jacketed-vessel"));
    let prose = decode_dsl_with_table(custom_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        prose.contains("Substrate was dissolved in THF at room temperature under Ar."),
        "prose: {prose}"
    );
}

#[test]
fn typed_step_tokens_raw_fallback_and_programmatic_issue_codes() {
    // Unknown/exotic wet-lab tokens fall back to Raw(String), warn cleanly, and never crash decoding
    let exotic_dsl = "\
REAGENTS:
PRODUCT = purified peptide
R1 = substrate
solv1 = DMF

SETUP_rbf|custom-manifold;
REACTION_solv1+R1_add-dropwise | unknown-step;
WORKUP_extract-EtOAc-x3|dialysis-membrane;
PURIFICATION_custom-chromatotron|product-sticky-wax";

    let parsed = parse_compact_dsl(exotic_dsl);
    assert!(matches!(
        &parsed.steps[0].tokens,
        DslStepTokens::Setup(s) if matches!(s.tokens.get(1), Some(SetupToken::Raw(r)) if r == "custom-manifold")
    ));
    assert!(matches!(
        &parsed.steps[1].tokens,
        DslStepTokens::Reaction(r)
            if matches!(
                r.phases[0].tokens.get(1),
                Some(ReactionToken::ReagentRef { modifiers, .. })
                if matches!(modifiers.first(), Some(ReactionModifier::Delivery(ReactionDelivery::Dropwise { has_add_prefix: true, .. })))
            ) && matches!(r.phases[1].tokens.first(), Some(ReactionToken::Raw(raw)) if raw == "unknown-step")
    ));
    assert!(matches!(
        &parsed.steps[2].tokens,
        DslStepTokens::Workup(w)
            if matches!(w.tokens[0].op, WorkupOp::Extract { repeats: 3, .. })
                && matches!(&w.tokens[1].op, WorkupOp::Raw(raw) if raw == "dialysis-membrane")
    ));
    assert!(matches!(
        &parsed.steps[3].tokens,
        DslStepTokens::Purification(p)
            if matches!(&p.tokens[0], PurificationToken::Raw(raw) if raw == "custom-chromatotron")
                && matches!(&p.tokens[1], PurificationToken::ProductAppearance(app) if app == "sticky-wax")
                && p.info.method.is_none()
    ));

    let warn_res = validate_compact_dsl(exotic_dsl, ValidatorOptions::default()).unwrap();
    assert!(warn_res.valid);
    assert!(warn_res.has_code(DslIssueCode::UnknownSetupToken));
    assert!(warn_res.has_code(DslIssueCode::UnknownReactionToken));
    assert!(warn_res.has_code(DslIssueCode::UnknownWorkupToken));
    assert!(warn_res.has_code(DslIssueCode::UnknownPurificationToken));

    let prose = decode_dsl_with_table(exotic_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(prose.contains("extracted with EtOAc (3\u{00D7})"));
    assert!(prose.contains("as a sticky wax"));

    // Comprehensive programmatic DslIssueCode + DslIssueSection coverage across hard errors
    let bad_dsl = "\
REAGENTS:
R1 = sub (0 mg)
R1 = dup (-2 mmol)
solv1 = DCM

SETUP_rbf
REACTION_solv1+R1_roomtemp
WORKUP_none
PURIFICATION_none";

    let err_res = validate_dsl_with_chemistry(bad_dsl).unwrap();
    assert!(!err_res.valid);
    for expected in [
        (DslIssueSection::Reagents, DslIssueCode::DuplicateReagentKey),
        (DslIssueSection::Reagents, DslIssueCode::NonPositiveQuantity),
        (DslIssueSection::Reagents, DslIssueCode::MissingProduct),
        (DslIssueSection::Setup, DslIssueCode::InvalidSectionFormat),
        (
            DslIssueSection::Reaction,
            DslIssueCode::InvalidSectionFormat,
        ),
        (DslIssueSection::Workup, DslIssueCode::InvalidSectionFormat),
    ] {
        assert!(
            err_res
                .issues
                .iter()
                .any(|i| i.section == expected.0 && i.code == expected.1),
            "missing {:?} in {:?}",
            expected,
            err_res.issues
        );
    }

    // Also verify token-level errors when lines properly terminate with `;`
    let bad_tokens_dsl = "\
REAGENTS:
PRODUCT = p
R1 = sub (10 mg, 1 mmol, 1 equiv)
solv1 = DCM

SETUP_rbf|=ODD;
REACTION_solv1+1.5+42+R9_temp90+conc+bad@tok;
WORKUP_R1|solv1_stir10|dil-water|bad@wu;
PURIFICATION_extract-EtOAc|bad@purif";

    let tok_res = validate_dsl_with_chemistry(bad_tokens_dsl).unwrap();
    assert!(!tok_res.valid);
    for expected in [
        (
            DslIssueSection::Setup,
            DslIssueCode::UnusualMonitoringMethod,
        ),
        (DslIssueSection::Reaction, DslIssueCode::StrayDecimalNumber),
        (
            DslIssueSection::Reaction,
            DslIssueCode::BareNumberInReaction,
        ),
        (
            DslIssueSection::Reaction,
            DslIssueCode::ConcentrationInReaction,
        ),
        (
            DslIssueSection::Reaction,
            DslIssueCode::InvalidTokenCharacters,
        ),
        (
            DslIssueSection::Reaction,
            DslIssueCode::UndeclaredReagentReference,
        ),
        (
            DslIssueSection::Workup,
            DslIssueCode::ReagentReferenceInWorkup,
        ),
        (
            DslIssueSection::Workup,
            DslIssueCode::ReagentAdditionInWorkup,
        ),
        (DslIssueSection::Workup, DslIssueCode::InventedWorkupToken),
        (
            DslIssueSection::Workup,
            DslIssueCode::InvalidTokenCharacters,
        ),
        (
            DslIssueSection::Purification,
            DslIssueCode::WorkupTokenInPurification,
        ),
        (
            DslIssueSection::Purification,
            DslIssueCode::InvalidTokenCharacters,
        ),
    ] {
        assert!(
            tok_res
                .issues
                .iter()
                .any(|i| i.section == expected.0 && i.code == expected.1),
            "missing {:?} in {:?}",
            expected,
            tok_res.issues
        );
    }

    // format_issues preserves human-readable section labels for correction prompts
    let rendered = format_issues(&tok_res.issues);
    assert!(rendered.contains("- [SETUP_] WARNING:"));
    assert!(rendered.contains("- [REACTION_] ERROR:"));
    assert!(rendered.contains("- [WORKUP_] ERROR:"));
    assert!(rendered.contains("- [PURIFICATION_] ERROR:"));

    // Distillation method keeps typed DistillSpec on PurificationMethod
    let parsed_dist = parse_compact_dsl("PURIFICATION_distill-vacuum-bp78-80|product-oil");
    assert!(matches!(
        &parsed_dist.steps[0].tokens,
        DslStepTokens::Purification(p)
            if matches!(
                &p.info.method,
                Some(PurificationMethod::Distill(spec))
                if spec.is_vacuum && spec.bp_range.as_deref() == Some("78\u{2013}80")
            )
    ));
}

#[test]
fn single_parse_parity_and_boundary_regressions() {
    // 1. Standalone modifiers without leading `_` split cleanly (microwave150_stir30 & sonicate15_stir30)
    let mw_dsl = "\
REAGENTS:
PRODUCT = coupled product
R1 = substrate (100 mg, 1.0 mmol, 1.0 equiv)
solv1 = DCM (5 mL)

SETUP_rbf;
REACTION_solv1+R1 | microwave150_stir30 | sonicate15_stir30 | stir-foo;
WORKUP_none;
PURIFICATION_none";

    let parsed_mw = parse_compact_dsl(mw_dsl);
    assert!(matches!(
        &parsed_mw.steps[1].tokens,
        DslStepTokens::Reaction(r)
            if matches!(
                r.phases[1].tokens.first(),
                Some(ReactionToken::ModifiersOnly {
                    has_leading_underscore: false,
                    valid: false,
                    modifiers,
                    ..
                }) if matches!(
                    modifiers.as_slice(),
                    [
                        ReactionModifier::Temp(ReactionTemp::Microwave(pv)),
                        ReactionModifier::Duration(DurationSpec::Minutes(m)),
                    ] if pv.get().is_some_and(|t| (t.get() - 150.0).abs() < 1e-6) && (*m - 30.0).abs() < 1e-6
                )
            ) && matches!(
                r.phases[2].tokens.first(),
                Some(ReactionToken::ModifiersOnly {
                    has_leading_underscore: false,
                    valid: false,
                    modifiers,
                    ..
                }) if matches!(
                    modifiers.as_slice(),
                    [
                        ReactionModifier::Sonicate(SonicateSpec::Minutes(15)),
                        ReactionModifier::Duration(DurationSpec::Minutes(m)),
                    ] if (*m - 30.0).abs() < 1e-6
                )
            ) && matches!(r.phases[3].tokens.first(), Some(ReactionToken::Raw(raw)) if raw == "stir-foo")
    ));

    let mw_val = validate_dsl_with_chemistry(mw_dsl).unwrap();
    assert!(!mw_val.valid);
    assert!(
        mw_val.issues.iter().any(|i| {
            i.section == DslIssueSection::Chemistry
                && i.code == DslIssueCode::SolventBoilingPointExceeded
        }),
        "expected microwave150_stir30 to trigger SolventBoilingPointExceeded on unsealed DCM: {:?}",
        mw_val.issues
    );
    assert!(mw_val.has_code(DslIssueCode::UnknownReactionToken));
    let mw_prose = decode_dsl_with_table(mw_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        mw_prose.contains("heated under microwave irradiation at 150 \u{00B0}C for 30 min."),
        "prose: {mw_prose}"
    );
    assert!(
        mw_prose.contains("sonicated for 15 min.") && mw_prose.contains("stirred for 30 min."),
        "prose: {mw_prose}"
    );

    // 2. Malformed stock bracket with trailing modifiers ([R9-]_stir30) still catches UndeclaredReagentReference
    let bad_stock_dsl = "\
REAGENTS:
PRODUCT = p
R1 = sub (10 mg, 1.0 mmol, 1.0 equiv)
solv1 = THF

SETUP_rbf;
REACTION_solv1+R1 | [R9-]_stir30;
WORKUP_none;
PURIFICATION_none";
    let stock_res = validate_dsl_with_chemistry(bad_stock_dsl).unwrap();
    assert!(!stock_res.valid);
    assert!(stock_res.has_code(DslIssueCode::UndeclaredReagentReference));
    assert!(stock_res.has_code(DslIssueCode::UnknownReactionToken));

    // 3. Multi-reagent + phase preserves modifiers on non-R# named reagents (solv1+Et3N_dropwise_stir30)
    let named_dsl = "\
REAGENTS:
PRODUCT = product
R1 = alcohol
solv1 = THF

SETUP_rbf;
REACTION_solv1+R1_roomtemp | solv1+Et3N_dropwise_stir30;
WORKUP_none;
PURIFICATION_flash-normal|MeCN/H2O-10%-buffer|product-oil";

    let parsed_named = parse_compact_dsl(named_dsl);
    assert!(matches!(
        &parsed_named.steps[1].tokens,
        DslStepTokens::Reaction(r)
            if matches!(
                r.phases[1].tokens.get(1),
                Some(ReactionToken::NamedReagent { name, modifiers, .. })
                if name == "Et3N"
                    && matches!(
                        modifiers.as_slice(),
                        [
                            ReactionModifier::Delivery(ReactionDelivery::Dropwise { minutes: None, has_add_prefix: false }),
                            ReactionModifier::Duration(DurationSpec::Minutes(m)),
                        ] if (*m - 30.0).abs() < 1e-6
                    )
            )
    ));
    let named_val = validate_compact_dsl(named_dsl, ValidatorOptions::default()).unwrap();
    assert!(named_val.valid);
    assert!(named_val.has_code(DslIssueCode::UnknownReactionToken));
    assert!(named_val.has_code(DslIssueCode::UnknownPurificationToken));
    let named_prose = decode_dsl_with_table(named_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        named_prose.contains("Et3N was dissolved in THF dropwise.")
            && named_prose.contains("The reaction mixture was stirred for 30 min."),
        "prose: {named_prose}"
    );
    assert!(
        named_prose.contains("silica gel flash column chromatography")
            && named_prose.contains("as an oil."),
        "prose: {named_prose}"
    );

    // 4. Header yield (0% and 100% valid vs -1% invalid), 0 mL/mmol/equiv slots, and VesselSize JSON bounds
    let zero_ok = "\
REAGENTS:
PRODUCT = p (0%)
R1 = sub (10 mg, 1.0 mmol, 1.0 equiv)
solv1 = THF

SETUP_rbf;
REACTION_solv1+R1_roomtemp;
WORKUP_none;
PURIFICATION_none";
    assert!(validate_dsl_with_chemistry(zero_ok).unwrap().valid);

    let full_ok = zero_ok.replace("(0%)", "(100%)");
    assert!(validate_dsl_with_chemistry(&full_ok).unwrap().valid);

    let neg_pct = zero_ok.replace("(0%)", "(-1%)");
    let neg_res = validate_dsl_with_chemistry(&neg_pct).unwrap();
    assert!(!neg_res.valid);
    assert!(neg_res.issues.iter().any(|i| {
        i.section == DslIssueSection::Reagents && i.code == DslIssueCode::NonPositiveQuantity
    }));

    let zero_slots = "\
REAGENTS:
PRODUCT = p
R1 = sub (0 mL, 0 mmol, 0 equiv)
solv1 = THF

SETUP_rbf;
REACTION_solv1+R1_roomtemp;
WORKUP_none;
PURIFICATION_none";
    let slot_res = validate_compact_dsl(zero_slots, ValidatorOptions::default()).unwrap();
    assert!(!slot_res.valid);
    assert_eq!(
        slot_res
            .issues
            .iter()
            .filter(|i| i.code == DslIssueCode::NonPositiveQuantity)
            .count(),
        3
    );

    assert!(serde_json::from_str::<VesselSize>(r#"{"unit":"liters","value":-1.0}"#).is_err());
    assert!(serde_json::from_str::<VesselSize>(r#"{"unit":"drams","value":-0.5}"#).is_err());
    let valid_liters: VesselSize =
        serde_json::from_str(r#"{"unit":"liters","value":2.0}"#).unwrap();
    assert_eq!(valid_liters.volume_ml().get(), 2000.0);
}
