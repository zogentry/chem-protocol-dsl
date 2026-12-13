#![deny(clippy::all)]
#![forbid(unsafe_code)]

use chem_protocol_dsl::{evaluate_offline_corpus, render_eval_markdown};
use std::env;
use std::path::Path;
use std::process;

fn main() {
    let args: Vec<String> = env::args().collect();
    let json_mode = args.iter().any(|a| a == "--json");
    let verify_mode = args.iter().any(|a| a == "--verify-fixtures");

    let fixtures_dir = Path::new("fixtures");
    let procedures =
        std::fs::read_to_string(fixtures_dir.join("procedures.json")).unwrap_or_else(|e| {
            eprintln!("missing fixtures/procedures.json: {e}");
            process::exit(1);
        });
    let adversarial = std::fs::read_to_string(fixtures_dir.join("adversarial_llm_outputs.json"))
        .unwrap_or_else(|e| {
            eprintln!("missing fixtures/adversarial_llm_outputs.json: {e}");
            process::exit(1);
        });
    let baselines = std::fs::read_to_string(fixtures_dir.join("raw_llm_baseline.json"))
        .unwrap_or_else(|e| {
            eprintln!("missing fixtures/raw_llm_baseline.json: {e}");
            process::exit(1);
        });

    let report =
        evaluate_offline_corpus(&procedures, &adversarial, &baselines).unwrap_or_else(|e| {
            eprintln!("evaluation failed: {e}");
            process::exit(1);
        });

    if json_mode {
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
    } else {
        print!("{}", render_eval_markdown(&report));
    }

    if verify_mode {
        assert_eq!(
            report.dsl_plus_validator_critic.semantically_valid,
            report.dsl_plus_validator_critic.total,
            "all canonical procedure fixtures must pass validator"
        );
        assert_eq!(
            report.dsl_plus_validator_critic.roundtrip_clean,
            report.dsl_plus_validator_critic.total,
            "all canonical procedure fixtures must round-trip losslessly"
        );
        assert_eq!(
            report.adversarial_caught, report.adversarial_total,
            "all adversarial faults must be caught"
        );
        assert_eq!(
            report.critic_repair_passed, report.critic_repair_total,
            "all critic-repaired fixtures must pass"
        );
    }
}
