#![deny(clippy::all)]
#![forbid(unsafe_code)]

use chem_protocol_dsl::{
    auto_format_protocol, build_correction_prompt, clean_dsl_response, compact_dsl_to_protocol_ir,
    decode_dsl, decode_dsl_with_table, encode_protocol, extract_reagents, format_issues,
    is_compact_dsl, parse_compact_dsl, rehydrate_prose, validate_compact_dsl,
    validate_dsl_with_chemistry, validate_partial_dsl, DecoderOptions, DslIssueSeverity,
    EncoderOptions, LlmRequest, ReagentTableEntry, ValidatorOptions, CORRECTION_PROMPT,
    DEFAULT_MODEL, DSL_SYSTEM_PROMPT_V55, MAX_CORRECTION_ATTEMPTS,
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
