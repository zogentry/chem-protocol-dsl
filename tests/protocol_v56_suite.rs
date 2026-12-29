#![deny(clippy::all)]
#![forbid(unsafe_code)]

use chem_protocol_dsl::{
    compact_dsl_to_protocol_ir, decode_dsl_with_table, format_issues, is_compact_dsl,
    parse_compact_dsl, parse_dsl, protocol_ir_json_schema, render_markdown, render_si_prose,
    validate_canonical_roundtrip, validate_compact_dsl, validate_dsl_with_chemistry,
    DecoderOptions, DslIssueCode, DslIssueSection, DslStepKind, ProtocolSection, ReactionRole,
    StepOp, ValidatorOptions, DSL_SYSTEM_PROMPT_V55, DSL_SYSTEM_PROMPT_V56,
};

#[test]
fn si_and_decoder_fix_product_compound_number_workup_solvents_and_mol_pct() {
    let dsl = "\
REAGENTS:
PRODUCT = 3 (185 mg, 86%)
R1 = 4-bromoanisole (187 mg, 1.0 mmol, 1.00 equiv)
R2 = phenylboronic acid (146 mg, 1.2 mmol, 1.20 equiv)
R3 = 4,4'-bipyridine (1.0 mol%)
solv1 = THF (10 mL)
solv2 = EtOAc (30 mL)
solv3 = H2O (20 mL)
solv4 = brine (20 mL)

SETUP_rbf-50ml_(n2)|=TLC;
REACTION_solv1+R1+R2+R3_temp60_stir120;
WORKUP_transfer-solv2+solv3+solv4|dilute-solv2|dilute-solv2-x10000|extract-solv2-x3|wash-solv3+solv4|dry-Na2SO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/hex-15%|product-3";

    let val = validate_dsl_with_chemistry(dsl).unwrap();
    assert!(val.valid, "issues:\n{}", format_issues(&val.issues));

    let prose = decode_dsl_with_table(dsl, &[], &DecoderOptions::default()).unwrap();
    // Bug 1A: product-3 must NOT render "affording 3 as a 3"
    assert!(
        prose.contains("affording 3 (185 mg, 86% yield)."),
        "expected clean compound number without 'as a 3', got: {prose}"
    );
    assert!(
        !prose.contains("as a 3") && !prose.contains("as an 3"),
        "leaked duplicate product tag: {prose}"
    );

    // Bug 1B: workup solv2+solv3+solv4 and dilute-solv2(-x10000) must resolve declared solvent keys
    assert!(
        !prose.contains("solv2") && !prose.contains("solv3") && !prose.contains("solv4"),
        "leaked literal solv# keys into SI prose: {prose}"
    );
    assert!(
        prose.contains("transferred to a separatory funnel with EtOAc, H\u{2082}O, and brine"),
        "transfer solvents not resolved: {prose}"
    );
    assert!(
        prose.contains("diluted with EtOAc."),
        "dilute-solv2 not resolved: {prose}"
    );
    assert!(
        prose.contains("diluted with EtOAc (10000\u{00D7})."),
        "dilute-solv2-x10000 not resolved: {prose}"
    );
    assert!(
        prose.contains("extracted with EtOAc (3\u{00D7})."),
        "extract-solv2 not resolved: {prose}"
    );
    assert!(
        prose.contains("washed with H\u{2082}O and brine"),
        "wash-solv3+solv4 not resolved: {prose}"
    );

    // Extra 3: mol% catalyst loading is preserved in SI prose, IR, and render_si_prose
    assert!(
        prose.contains("4,4'-bipyridine (1.0 mol%)"),
        "mol% dropped from decoder prose: {prose}"
    );
    let parsed = parse_compact_dsl(dsl);
    let ir = compact_dsl_to_protocol_ir(&parsed);
    let cat = ir.reagents.iter().find(|r| r.id == "R3").unwrap();
    assert_eq!(cat.role, ReactionRole::Catalyst);
    assert_eq!(cat.mol_pct, Some(1.0));
    let ir_si = render_si_prose(&ir);
    assert!(
        ir_si.contains("1 mol%"),
        "mol% dropped from render_si_prose: {ir_si}"
    );

    // Also verify product-2a, product-unknown omit "as a ...", while product-white-solid keeps it
    let dsl_2a = dsl
        .replace("PRODUCT = 3 (185 mg, 86%)", "PRODUCT = 2a")
        .replace("product-3", "product-2a");
    let prose_2a = decode_dsl_with_table(&dsl_2a, &[], &DecoderOptions::default()).unwrap();
    assert!(
        prose_2a.contains("affording 2a.") && !prose_2a.contains("as a 2a"),
        "prose_2a: {prose_2a}"
    );

    let dsl_unk = dsl.replace("product-3", "product-unknown");
    let prose_unk = decode_dsl_with_table(&dsl_unk, &[], &DecoderOptions::default()).unwrap();
    assert!(
        !prose_unk.contains("as an unknown") && !prose_unk.contains("as a unknown"),
        "prose_unk: {prose_unk}"
    );

    let dsl_solid = dsl.replace("product-3", "product-white-solid");
    let prose_solid = decode_dsl_with_table(&dsl_solid, &[], &DecoderOptions::default()).unwrap();
    assert!(
        prose_solid.contains("affording 3 (185 mg, 86% yield) as a white solid."),
        "prose_solid: {prose_solid}"
    );
}

#[test]
fn indexed_protocol_notes_inline_and_standalone_across_all_sections() {
    let dsl = "\
REAGENTS:
PRODUCT = diaryl ketone (210 mg, 84%)
R1 = benzoyl chloride (141 mg, 1.0 mmol, 1.00 equiv)
R2 = AlCl3 (160 mg, 1.2 mmol, 1.20 equiv)
solv1 = DCM (10 mL)

SETUP_~rbf-50ml_(n2)|note-\"glassware dried at 120 °C!\"|=TLC;
NOTES_\"initial charge was pale yellow\";
REACTION_~solv1+R1_temp0 | note-exotherm | R2_portions_stir60 | note-\"solution turned dark red; gas evolution!\";
NOTES_\"TLC showed full consumption\"|\"cooled before quench\";
WORKUP_quench-ice|note-\"white precipitate formed\"|extract-DCM-x3|dry-Na2SO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/hex-10%|note-\"product eluted slowly\"|product-white-solid";

    assert!(is_compact_dsl("NOTES_\"standalone note\";"));

    let val = validate_dsl_with_chemistry(dsl).unwrap();
    assert!(
        val.valid && val.issues.is_empty(),
        "issues:\n{}",
        format_issues(&val.issues)
    );

    let parsed = parse_compact_dsl(dsl);
    assert!(parsed.steps.iter().any(|s| s.kind == DslStepKind::Notes));
    let ir = compact_dsl_to_protocol_ir(&parsed);
    assert_eq!(ir.notes.len(), 8, "notes: {:?}", ir.notes);
    assert_eq!(ir.notes[0].section, ProtocolSection::Setup);
    assert_eq!(ir.notes[1].section, ProtocolSection::Setup);
    assert_eq!(ir.notes[2].section, ProtocolSection::Reaction);
    assert_eq!(ir.notes[3].section, ProtocolSection::Reaction);
    assert_eq!(ir.notes[4].section, ProtocolSection::Reaction);
    assert_eq!(ir.notes[5].section, ProtocolSection::Reaction);
    assert_eq!(ir.notes[6].section, ProtocolSection::Workup);
    assert_eq!(ir.notes[7].section, ProtocolSection::Purification);
    assert_eq!(ir.notes[7].text, "product eluted slowly");

    // Step indices are strictly increasing and anchored to exact StepOp::Note steps
    for window in ir.notes.windows(2) {
        assert!(window[0].step_index < window[1].step_index);
    }
    for note in &ir.notes {
        let step = &ir.steps[note.step_index];
        assert_eq!(step.op, StepOp::Note);
        assert_eq!(step.section, note.section);
        assert_eq!(step.details.as_deref(), Some(note.text.as_str()));
    }

    // Check SI prose (decoder) and render_si_prose and Markdown never leak raw `note-"` syntax
    let prose = decode_dsl_with_table(dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(!prose.contains("note-"), "raw note token leaked: {prose}");
    assert!(
        prose.contains("Note: solution turned dark red; gas evolution!"),
        "prose: {prose}"
    );
    assert!(
        prose.contains("Note: white precipitate formed."),
        "prose: {prose}"
    );
    assert!(
        prose.contains("Note: product eluted slowly."),
        "prose: {prose}"
    );

    let ir_si = render_si_prose(&ir);
    assert!(
        !ir_si.contains("note-"),
        "raw note token leaked in si.rs: {ir_si}"
    );
    assert!(
        ir_si.contains("Note: white precipitate formed."),
        "ir_si: {ir_si}"
    );

    let md = render_markdown(&ir);
    assert!(
        !md.markdown.contains("note-"),
        "raw note token leaked in markdown:\n{}",
        md.markdown
    );
    assert!(md.markdown.contains("## Notes"), "md:\n{}", md.markdown);
    assert!(
        md.markdown.contains("**Note:** white precipitate formed"),
        "md:\n{}",
        md.markdown
    );

    // JSON serialization includes `notes` when present and omits it when empty
    let json_val = serde_json::to_value(&ir).unwrap();
    assert_eq!(json_val["notes"].as_array().unwrap().len(), 8);

    let no_notes_dsl = "\
REAGENTS:
PRODUCT = target
R1 = sub (100 mg, 1.0 mmol, 1.0 equiv)
solv1 = THF (5 mL)

SETUP_rbf;
REACTION_solv1+R1_roomtemp_stir30;
WORKUP_conc;
PURIFICATION_none";
    let ir_no_notes = compact_dsl_to_protocol_ir(&parse_compact_dsl(no_notes_dsl));
    let json_no_notes = serde_json::to_value(&ir_no_notes).unwrap();
    assert!(json_no_notes.get("notes").is_none());
}

#[test]
fn electrochemistry_and_singular_h_durations_validate_and_decode() {
    let dsl = "\
REAGENTS:
PRODUCT = coupled biaryl (185 mg, 78%)
R1 = arene substrate (150 mg, 1.0 mmol, 1.00 equiv)
R2 = n-Bu4NPF6 (387 mg, 1.0 mmol, 1.00 equiv)
solv1 = MeCN (10 mL)

SETUP_undivided-cell-10ml_(n2)|anode-graphite|cathode-Pt|=TLC;
REACTION_solv1+R1+R2_roomtemp | electrolysis-10mA_12hr | charge-2.5F;
WORKUP_dilute-EtOAc|wash-water|wash-brine|dry-Na2SO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/hex-15%|yield-78%|product-white-solid";

    let val = validate_dsl_with_chemistry(dsl).unwrap();
    assert!(
        val.valid && val.issues.is_empty(),
        "electrochem issues:\n{}",
        format_issues(&val.issues)
    );

    let parsed = parse_compact_dsl(dsl);
    let ir = compact_dsl_to_protocol_ir(&parsed);
    assert_eq!(ir.vessel.as_deref(), Some("undivided electrochemical cell"));
    assert_eq!(ir.conditions.duration_min, Some(720.0));
    assert!(ir
        .steps
        .iter()
        .any(|s| s.duration_min == Some(720.0) && s.section == ProtocolSection::Reaction));

    let prose = decode_dsl_with_table(dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        prose.contains("undivided electrochemical cell"),
        "prose: {prose}"
    );
    assert!(prose.contains("a graphite anode"), "prose: {prose}");
    assert!(prose.contains("a Pt cathode"), "prose: {prose}");
    assert!(
        prose.contains("electrolyzed at a constant current of 10 mA for 12 h."),
        "prose: {prose}"
    );
    assert!(prose.contains("2.5 F"), "prose: {prose}");

    // Also test divided-cell, constant potential, stir720, bare minutes, and singular `h` (`stir14h`, `stir1.5h`)
    let dsl2 = "\
REAGENTS:
PRODUCT = oxidized product
R1 = substrate (100 mg, 1.0 mmol, 1.00 equiv)
solv1 = MeCN (10 mL)

SETUP_divided-cell_(ar)|anode-RVC|cathode-Ni;
REACTION_solv1+R1_stir1.5h | electrolysis-2.5V_charge-3F_stir720 | _stir14h;
WORKUP_conc;
PURIFICATION_|product-unknown";

    let val2 = validate_dsl_with_chemistry(dsl2).unwrap();
    assert!(
        val2.valid && val2.issues.is_empty(),
        "dsl2 issues:\n{}",
        format_issues(&val2.issues)
    );
    let ir2 = compact_dsl_to_protocol_ir(&parse_compact_dsl(dsl2));
    assert_eq!(ir2.vessel.as_deref(), Some("divided electrochemical cell"));
    // 1.5 h (90 min) + 720 min + 14 h (840 min) = 1650 min
    assert_eq!(ir2.conditions.duration_min, Some(1650.0));
    let prose2 = decode_dsl_with_table(dsl2, &[], &DecoderOptions::default()).unwrap();
    assert!(
        prose2.contains("constant potential of 2.5 V (3 F) for 12 h."),
        "prose2: {prose2}"
    );
    assert!(prose2.contains("stirred for 14 h."), "prose2: {prose2}");
}

#[test]
fn neat_solvent_free_reactions_validate_and_decode_cleanly() {
    // 1. Neat in SETUP_ with zero solvents
    let dsl_setup_neat = "\
REAGENTS:
PRODUCT = fused heterocycle (240 mg, 88%)
R1 = diamine (108 mg, 1.0 mmol, 1.00 equiv)
R2 = carboxylic acid (122 mg, 1.0 mmol, 1.00 equiv)

SETUP_rbf-25ml|neat|=TLC;
REACTION_R1+R2_temp160_stir4hr;
WORKUP_cool-to-roomtemp|triturate-Et2O;
PURIFICATION_recryst-EtOH|product-white-crystals";

    let val1 = validate_dsl_with_chemistry(dsl_setup_neat).unwrap();
    assert!(
        val1.valid && val1.issues.is_empty(),
        "setup neat issues:\n{}",
        format_issues(&val1.issues)
    );
    let ir1 = compact_dsl_to_protocol_ir(&parse_compact_dsl(dsl_setup_neat));
    assert!(ir1.conditions.neat);
    assert_eq!(ir1.conditions.solvent, None);
    assert_eq!(ir1.conditions.temperature_c, Some(160.0));
    assert_eq!(ir1.conditions.duration_min, Some(240.0));
    let prose1 = decode_dsl_with_table(dsl_setup_neat, &[], &DecoderOptions::default()).unwrap();
    assert!(prose1.contains("neat"), "prose1: {prose1}");
    assert!(!prose1.contains("To a flask."), "prose1: {prose1}");

    // 2. Neat in REACTION_ (`REACTION_neat | ...`) even when a workup solvent `solv1 = EtOAc` is declared
    let dsl_rxn_neat = "\
REAGENTS:
PRODUCT = melt product (180 mg, 90%)
R1 = solid A (100 mg, 1.0 mmol, 1.00 equiv)
R2 = solid B (100 mg, 1.0 mmol, 1.00 equiv)
solv1 = EtOAc (30 mL)

SETUP_rbf;
REACTION_neat | R1+R2_temp180_stir2hr;
WORKUP_cool-to-roomtemp|dilute-solv1|wash-brine|dry-Na2SO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/hex-10%|product-white-solid";

    // Must NOT fail EtOAc boiling point (77 °C < 180 °C) because the reaction itself is neat!
    let val2 = validate_dsl_with_chemistry(dsl_rxn_neat).unwrap();
    assert!(
        val2.valid && val2.issues.is_empty(),
        "rxn neat issues:\n{}",
        format_issues(&val2.issues)
    );
    let ir2 = compact_dsl_to_protocol_ir(&parse_compact_dsl(dsl_rxn_neat));
    assert!(ir2.conditions.neat);
    assert_eq!(ir2.conditions.solvent, None);
    let prose2 = decode_dsl_with_table(dsl_rxn_neat, &[], &DecoderOptions::default()).unwrap();
    assert!(prose2.contains("neat"), "prose2: {prose2}");
    assert!(prose2.contains("diluted with EtOAc."), "prose2: {prose2}");

    // Canonical DSL roundtrip with neat=true
    let canonical = "\
# Neat Fusion
@version 1.0.0
@conditions temp=160C duration=240min neat=true
@reagent R1 name=diamine role=starting mass=108mg mmol=1 equiv=1 limiting=true
[Reaction]
heat @R1 temp=160C duration=240min :: \"Heated neat at 160 °C for 4 h.\"
";
    let parsed_can = parse_dsl(canonical).unwrap();
    assert!(parsed_can.conditions.neat);
    assert!(validate_canonical_roundtrip(&parsed_can).unwrap());
    let md = render_markdown(&parsed_can);
    assert!(md.markdown.contains("neat"), "md: {}", md.markdown);
}

#[test]
fn two_pot_telescoped_with_intermediate_and_per_pot_boiling_points() {
    let dsl = "\
REAGENTS:
PRODUCT = N-phenylbenzamide (1.62 g, 82%)
INTERMEDIATE = benzoyl chloride intermediate (1.33 g, 95%)
R1 = benzoic acid (1.22 g, 10.0 mmol, 1.00 equiv)
R2 = SOCl2 (1.43 g, 12.0 mmol, 1.20 equiv)
R3 = aniline (1.12 g, 12.0 mmol, 1.20 equiv)
solv1 = DCM (30 mL)
solv2 = DMF (30 mL)

SETUP_~rbf-100ml_(n2)|=TLC;
REACTION_~solv1+R1_temp0 | R2_dropwise_stir60;
WORKUP_conc;
SETUP_~rbf-100ml_(n2);
REACTION_~solv2+INTERMEDIATE_temp0 | R3_dropwise | warm-to-100_stir120;
WORKUP_quench-water|extract-EtOAc-x3|wash-brine|dry-Na2SO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/hex-20%|yield-82%|product-white-solid";

    // Pot 1 is DCM @ 0 °C (valid), Pot 2 is DMF @ 100 °C unsealed (valid, bp DMF = 153 °C)
    let val = validate_dsl_with_chemistry(dsl).unwrap();
    assert!(
        val.valid && val.issues.is_empty(),
        "two-pot issues:\n{}",
        format_issues(&val.issues)
    );

    let parsed = parse_compact_dsl(dsl);
    assert!(parsed.intermediates.contains_key("INTERMEDIATE"));
    let ir = compact_dsl_to_protocol_ir(&parsed);

    let inter = ir.reagents.iter().find(|r| r.id == "INTERMEDIATE").unwrap();
    assert_eq!(inter.role, ReactionRole::Intermediate);
    assert_eq!(inter.name, "benzoyl chloride intermediate");

    let prod = ir.reagents.iter().find(|r| r.id == "PRODUCT").unwrap();
    assert_eq!(prod.role, ReactionRole::Product);
    assert_eq!(prod.name, "N-phenylbenzamide");

    // Step order preserves Pot 1 reaction -> Pot 1 workup -> Pot 2 setup -> Pot 2 reaction -> Pot 2 workup -> purification
    let pot2_step = ir
        .steps
        .iter()
        .find(|s| s.refs.iter().any(|r| r == "INTERMEDIATE"))
        .expect("expected step referencing INTERMEDIATE");
    assert_eq!(pot2_step.solvent.as_deref(), Some("DMF"));

    let prose = decode_dsl_with_table(dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        prose.contains("benzoyl chloride intermediate"),
        "prose: {prose}"
    );
    assert!(prose.contains("N-phenylbenzamide"), "prose: {prose}");

    // Undeclared INTERMEDIATE2 must fail validation
    let bad_ref = dsl.replace("~solv2+INTERMEDIATE_temp0", "~solv2+INTERMEDIATE2_temp0");
    let bad_ref_val = validate_dsl_with_chemistry(&bad_ref).unwrap();
    assert!(!bad_ref_val.valid);
    assert!(bad_ref_val.has_code(DslIssueCode::UndeclaredReagentReference));

    // Pot 2 running in DCM at 100 °C unsealed must STILL fail SolventBoilingPointExceeded
    let bad_bp = dsl.replace("solv2 = DMF (30 mL)", "solv2 = DCM (30 mL)");
    let bad_bp_val = validate_dsl_with_chemistry(&bad_bp).unwrap();
    assert!(!bad_bp_val.valid);
    assert!(bad_bp_val.has_code(DslIssueCode::SolventBoilingPointExceeded));
}

#[test]
fn isolated_yield_pct_in_purification_and_header_validation() {
    // Valid yield-85% in PURIFICATION_ without yield on PRODUCT =
    let ok_dsl = "\
REAGENTS:
PRODUCT = target ester (170 mg)
R1 = acid (150 mg, 1.0 mmol, 1.00 equiv)
solv1 = THF (10 mL)

SETUP_rbf;
REACTION_solv1+R1_roomtemp_stir60;
WORKUP_conc;
PURIFICATION_flash-normal|EtOAc/hex-20%|yield-85%|product-colorless-oil";

    let ok_val = validate_dsl_with_chemistry(ok_dsl).unwrap();
    assert!(
        ok_val.valid && ok_val.issues.is_empty(),
        "issues:\n{}",
        format_issues(&ok_val.issues)
    );
    let ok_ir = compact_dsl_to_protocol_ir(&parse_compact_dsl(ok_dsl));
    assert_eq!(
        ok_ir.isolated_yield.as_ref().and_then(|y| y.isolated_pct),
        Some(85.0)
    );
    let ok_prose = decode_dsl_with_table(ok_dsl, &[], &DecoderOptions::default()).unwrap();
    assert!(
        ok_prose.contains("target ester (170 mg, 85% yield) as a colorless oil."),
        "ok_prose: {ok_prose}"
    );

    // Over 100% in PURIFICATION_ -> yield_over_100 error
    let over_dsl = ok_dsl.replace("yield-85%", "yield-115%");
    let over_val = validate_compact_dsl(&over_dsl, ValidatorOptions::default()).unwrap();
    assert!(!over_val.valid);
    assert!(over_val.has_code(DslIssueCode::YieldOver100));
    let over_json = serde_json::to_value(&over_val).unwrap();
    assert!(over_json["issues"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["code"] == "yield_over_100"));

    // Over 100% in PRODUCT header -> yield_over_100 error even without chemistry pass
    let over_hdr = ok_dsl
        .replace(
            "PRODUCT = target ester (170 mg)",
            "PRODUCT = target ester (170 mg, 125%)",
        )
        .replace("|yield-85%", "");
    let over_hdr_val = validate_compact_dsl(&over_hdr, ValidatorOptions::default()).unwrap();
    assert!(!over_hdr_val.valid);
    assert!(over_hdr_val.has_code(DslIssueCode::YieldOver100));

    // Zero or negative yield in PURIFICATION_ -> non_positive_quantity error
    for bad_tok in ["yield-0%", "yield--5%"] {
        let bad_dsl = ok_dsl.replace("yield-85%", bad_tok);
        let bad_val = validate_compact_dsl(&bad_dsl, ValidatorOptions::default()).unwrap();
        assert!(!bad_val.valid, "{bad_tok} must fail validation");
        assert!(
            bad_val.issues.iter().any(|i| {
                i.section == DslIssueSection::Purification
                    && i.code == DslIssueCode::NonPositiveQuantity
            }),
            "expected NonPositiveQuantity for {bad_tok}: {:?}",
            bad_val.issues
        );
    }
}

#[test]
fn v56_prompt_and_schema_extensions_preserve_v55_compatibility() {
    assert!(DSL_SYSTEM_PROMPT_V55.contains("Protocol DSL v5.5"));
    assert!(DSL_SYSTEM_PROMPT_V56.contains("Protocol DSL v5.6"));
    assert!(DSL_SYSTEM_PROMPT_V56.contains("undivided-cell"));
    assert!(DSL_SYSTEM_PROMPT_V56.contains("electrolysis-10mA"));
    assert!(DSL_SYSTEM_PROMPT_V56.contains("INTERMEDIATE"));
    assert!(DSL_SYSTEM_PROMPT_V56.contains("NOTES_"));
    assert!(DSL_SYSTEM_PROMPT_V56.contains("yield-"));

    let schema = protocol_ir_json_schema();
    assert!(schema["properties"]["notes"].is_object());
    assert!(schema["properties"]["conditions"]["properties"]["neat"].is_object());
    assert!(schema["properties"]["reagents"]["items"]["properties"]["mol_pct"].is_object());
    let role_enum = schema["properties"]["reagents"]["items"]["properties"]["role"]["enum"]
        .as_array()
        .unwrap();
    assert!(role_enum.iter().any(|v| v == "intermediate"));
    assert!(DSL_SYSTEM_PROMPT_V56.contains("SAFETY:"));
}

#[test]
fn pressurized_superheated_vessel_warns_until_safety_note_is_present() {
    let without_note = "\
REAGENTS:
PRODUCT = coupled biaryl (150 mg, 82%)
R1 = aryl bromide (187 mg, 1.0 mmol, 1.00 equiv)
solv1 = THF (5 mL)

SETUP_sealed-tube-15ml_(ar)|=TLC;
REACTION_solv1+R1_temp120_stir2hr;
WORKUP_cool-to-roomtemp|conc;
PURIFICATION_flash-normal|EtOAc/hex-15%|yield-82%|product-white-solid";

    let warn_val = validate_dsl_with_chemistry(without_note).unwrap();
    // Valid pressurized chemistry, but emits a Warning prompting an explicit safety note
    assert!(warn_val.valid, "sealed tube at 120 C should remain valid");
    assert!(
        warn_val.issues.iter().any(|i| {
            i.code == DslIssueCode::PressurizedSuperheatedMissingSafetyNote
                && i.severity == chem_protocol_dsl::DslIssueSeverity::Warning
                && i.message.contains("66")
        }),
        "expected pressurized superheated safety-note warning, got: {:?}",
        warn_val.issues
    );

    let with_note = without_note.replace(
        "REACTION_solv1+R1_temp120_stir2hr;",
        "REACTION_solv1+R1_temp120_stir2hr | note-\"SAFETY: THF heated to 120 °C (atmospheric bp 66 °C) in sealed tube — pressure buildup hazard\";",
    );
    let ok_val = validate_dsl_with_chemistry(&with_note).unwrap();
    assert!(
        ok_val.valid && ok_val.issues.is_empty(),
        "safety note should clear warning, got:\n{}",
        format_issues(&ok_val.issues)
    );

    let ir = compact_dsl_to_protocol_ir(&parse_compact_dsl(&with_note));
    assert_eq!(ir.notes.len(), 1);
    assert!(ir.notes[0].text.starts_with("SAFETY:"));
}

#[test]
fn pyrophoric_incompatible_and_toxic_gas_hazards_warn_until_safety_note_added() {
    // 1a) Extreme pyrophoric (t-BuLi) warns even under N2 until safety note is present.
    let tbuli_no_note = "\
REAGENTS:
PRODUCT = lithiated adduct (120 mg, 75%)
R1 = aryl bromide (180 mg, 1.0 mmol, 1.00 equiv)
R2 = t-BuLi (1.7 M in pentane, 1.2 mL, 2.0 mmol, 2.00 equiv)
solv1 = THF (10 mL)

SETUP_rbf-25ml_(n2)|=TLC;
REACTION_solv1+R1_temp-78 | R2_dropwise_stir30;
WORKUP_quench-NH4Cl|extract-EtOAc|dry-Na2SO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/hex-10%|yield-75%|product-white-solid";
    let v1 = validate_dsl_with_chemistry(tbuli_no_note).unwrap();
    assert!(v1.valid);
    assert!(v1
        .issues
        .iter()
        .any(|i| i.code == DslIssueCode::PyrophoricMissingSafetyNote));

    let tbuli_with_note = tbuli_no_note.replace(
        "R2_dropwise_stir30;",
        "R2_dropwise_stir30 | note-\"SAFETY: t-BuLi is pyrophoric — cannula transfer under Ar\";",
    );
    let v1_ok = validate_dsl_with_chemistry(&tbuli_with_note).unwrap();
    assert!(v1_ok.valid && v1_ok.issues.is_empty(), "{:?}", v1_ok.issues);

    // 1b) NaH under N2 does NOT false-positive, while NaH without inert atmosphere DOES warn;
    //     and NaHCO3 without N2 must NOT false-positive on the 'nah' token!
    let nah_no_n2 = "\
REAGENTS:
PRODUCT = ether (110 mg, 80%)
R1 = alcohol (100 mg, 1.0 mmol, 1.00 equiv)
R2 = NaH (48 mg, 1.2 mmol, 1.20 equiv)
solv1 = DMF (5 mL)

SETUP_rbf-25ml|=TLC;
REACTION_solv1+R1+R2_temp0_stir60;
WORKUP_quench-water|extract-EtOAc|conc;
PURIFICATION_flash-normal|EtOAc/hex-20%|yield-80%|product-oil";
    let v_nah = validate_dsl_with_chemistry(nah_no_n2).unwrap();
    assert!(v_nah.valid);
    assert!(v_nah
        .issues
        .iter()
        .any(|i| i.code == DslIssueCode::PyrophoricMissingSafetyNote));

    let nah_with_n2 = nah_no_n2.replace("SETUP_rbf-25ml|=TLC;", "SETUP_rbf-25ml_(n2)|=TLC;");
    let v_nah_ok = validate_dsl_with_chemistry(&nah_with_n2).unwrap();
    assert!(
        v_nah_ok.valid && v_nah_ok.issues.is_empty(),
        "{:?}",
        v_nah_ok.issues
    );

    let nahco3 = nah_no_n2.replace("R2 = NaH", "R2 = NaHCO3");
    let v_nahco3 = validate_dsl_with_chemistry(&nahco3).unwrap();
    assert!(
        v_nahco3.valid && v_nahco3.issues.is_empty(),
        "NaHCO3 must not false-trigger pyrophoric check: {:?}",
        v_nahco3.issues
    );

    // 2) Incompatible hazard: NaN3 + DCM warns until safety note added.
    let azide_dcm = "\
REAGENTS:
PRODUCT = alkyl azide (100 mg, 85%)
R1 = alkyl bromide (150 mg, 1.0 mmol, 1.00 equiv)
R2 = NaN3 (98 mg, 1.5 mmol, 1.50 equiv)
solv1 = DCM (10 mL)

SETUP_rbf-25ml|=TLC;
REACTION_solv1+R1+R2_roomtemp_stir4hr;
WORKUP_wash-water|dry-Na2SO4|filter|conc;
PURIFICATION_flash-normal|EtOAc/hex-10%|yield-85%|product-oil";
    let v_az = validate_dsl_with_chemistry(azide_dcm).unwrap();
    assert!(v_az.valid);
    assert!(v_az
        .issues
        .iter()
        .any(|i| i.code == DslIssueCode::IncompatibleHazardMissingSafetyNote));

    let azide_dcm_ok = azide_dcm.replace(
        "REACTION_solv1+R1+R2_roomtemp_stir4hr;",
        "REACTION_solv1+R1+R2_roomtemp_stir4hr | note-\"SAFETY: NaN3 with DCM can form explosive diazidomethane — avoid concentration\";",
    );
    assert!(validate_dsl_with_chemistry(&azide_dcm_ok)
        .unwrap()
        .issues
        .is_empty());

    // 3) Toxic gas evolution: NaCN + HCl warns until safety note added.
    let cyanide_acid = "\
REAGENTS:
PRODUCT = nitrile (90 mg, 78%)
R1 = ketone (120 mg, 1.0 mmol, 1.00 equiv)
R2 = NaCN (74 mg, 1.5 mmol, 1.50 equiv)
R3 = HCl (1.5 mmol, 1.50 equiv)
solv1 = EtOH (10 mL)

SETUP_rbf-25ml|=TLC;
REACTION_solv1+R1+R2+R3_roomtemp_stir2hr;
WORKUP_extract-EtOAc|wash-brine|conc;
PURIFICATION_flash-normal|EtOAc/hex-15%|yield-78%|product-white-solid";
    let v_cn = validate_dsl_with_chemistry(cyanide_acid).unwrap();
    assert!(v_cn.valid);
    assert!(v_cn
        .issues
        .iter()
        .any(|i| i.code == DslIssueCode::ToxicGasMissingSafetyNote));

    let cyanide_ok = cyanide_acid.replace(
        "REACTION_solv1+R1+R2+R3_roomtemp_stir2hr;",
        "REACTION_solv1+R1+R2+R3_roomtemp_stir2hr | note-\"SAFETY: HCN toxic gas hazard — perform in vented fume hood\";",
    );
    assert!(validate_dsl_with_chemistry(&cyanide_ok)
        .unwrap()
        .issues
        .is_empty());
}
