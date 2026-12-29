#![deny(clippy::all)]
#![forbid(unsafe_code)]

use chem_protocol_dsl::{
    compact_dsl_to_protocol_ir, decode_dsl_with_table, decode_freeform, encode_dsl, format_issues,
    format_llm_feedback, is_compact_dsl, parse_compact_dsl, parse_dsl, protocol_ir_json_schema,
    render_markdown, render_si_prose, validate_dsl_with_chemistry, validate_protocol,
    DecoderOptions, ProtocolIr, CORRECTION_PROMPT, DSL_SYSTEM_PROMPT_V55, DSL_SYSTEM_PROMPT_V56,
};
use std::env;
use std::fs;
use std::process;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        print_usage();
        process::exit(2);
    }

    match args[1].as_str() {
        "prompt" => {
            if args.iter().any(|a| a == "--v5.6" || a == "--v56") {
                print!("{DSL_SYSTEM_PROMPT_V56}");
            } else {
                print!("{DSL_SYSTEM_PROMPT_V55}");
            }
        }
        "correction-prompt" => {
            print!("{CORRECTION_PROMPT}");
        }
        "schema" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&protocol_ir_json_schema()).unwrap()
            );
        }
        "validate" => {
            let Some(path) = args.get(2) else {
                eprintln!("usage: chem-protocol-dsl validate <file.dsl|file.json> [--json]");
                process::exit(2);
            };
            let content = read_file(path);
            let as_json = args.iter().any(|a| a == "--json");
            if is_compact_dsl(&content) {
                let res = validate_dsl_with_chemistry(&content).unwrap_or_else(|e| {
                    eprintln!("validation error: {e}");
                    process::exit(1);
                });
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&res).unwrap());
                } else if res.issues.is_empty() {
                    println!(
                        "VALID: Protocol DSL v5.5 passed all grammar, token, and chemistry checks."
                    );
                } else {
                    println!("{}", format_issues(&res.issues));
                }
                if !res.valid {
                    process::exit(1);
                }
            } else {
                let ir = parse_ir_input(path, &content);
                let report = validate_protocol(&ir);
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&report).unwrap());
                } else {
                    println!("{}", format_llm_feedback(&report));
                }
                if !report.valid {
                    process::exit(1);
                }
            }
        }
        "encode" => {
            let Some(path) = args.get(2) else {
                eprintln!("usage: chem-protocol-dsl encode <file.json>");
                process::exit(2);
            };
            let content = read_file(path);
            let ir: ProtocolIr = serde_json::from_str(&content).unwrap_or_else(|e| {
                eprintln!("failed to parse JSON IR '{path}': {e}");
                process::exit(1);
            });
            print!("{}", encode_dsl(&ir));
        }
        "decode" => {
            let Some(path) = args.get(2) else {
                eprintln!("usage: chem-protocol-dsl decode <file.dsl|file.txt>");
                process::exit(2);
            };
            let content = read_file(path);
            if is_compact_dsl(&content) {
                let parsed = parse_compact_dsl(&content);
                let ir = compact_dsl_to_protocol_ir(&parsed);
                println!("{}", serde_json::to_string_pretty(&ir).unwrap());
            } else if path.ends_with(".dsl") || content.contains("@reagent") {
                let ir = parse_dsl(&content).unwrap_or_else(|e| {
                    eprintln!("DSL parse error: {e}");
                    process::exit(1);
                });
                println!("{}", serde_json::to_string_pretty(&ir).unwrap());
            } else {
                let ir = decode_freeform(&content);
                println!("{}", serde_json::to_string_pretty(&ir).unwrap());
            }
        }
        "markdown" => {
            let Some(path) = args.get(2) else {
                eprintln!("usage: chem-protocol-dsl markdown <file.dsl|file.json>");
                process::exit(2);
            };
            let content = read_file(path);
            let ir = parse_ir_input(path, &content);
            let doc = render_markdown(&ir);
            print!("{}", doc.markdown);
        }
        "si" => {
            let Some(path) = args.get(2) else {
                eprintln!("usage: chem-protocol-dsl si <file.dsl|file.json>");
                process::exit(2);
            };
            let content = read_file(path);
            if is_compact_dsl(&content) {
                let prose = decode_dsl_with_table(&content, &[], &DecoderOptions::default())
                    .unwrap_or_else(|e| {
                        eprintln!("Protocol DSL decode error: {e}");
                        process::exit(1);
                    });
                println!("{prose}");
            } else {
                let ir = parse_ir_input(path, &content);
                println!("{}", render_si_prose(&ir));
            }
        }
        other => {
            eprintln!("unknown subcommand '{other}'");
            print_usage();
            process::exit(2);
        }
    }
}

fn read_file(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("failed to read '{path}': {e}");
        process::exit(1);
    })
}

fn parse_ir_input(path: &str, content: &str) -> ProtocolIr {
    if is_compact_dsl(content) {
        compact_dsl_to_protocol_ir(&parse_compact_dsl(content))
    } else if path.ends_with(".json") {
        serde_json::from_str(content).unwrap_or_else(|e| {
            eprintln!("invalid JSON IR in '{path}': {e}");
            process::exit(1);
        })
    } else if path.ends_with(".dsl") || content.contains("@reagent") {
        parse_dsl(content).unwrap_or_else(|e| {
            eprintln!("DSL parse error in '{path}': {e}");
            process::exit(1);
        })
    } else {
        decode_freeform(content)
    }
}

fn print_usage() {
    eprintln!(
        "chem-protocol-dsl CLI\n\
         Subcommands:\n\
         \tprompt [--v5.6]                   Print the Protocol DSL v5.5 (or v5.6) LLM system prompt\n\
         \tcorrection-prompt                 Print the validator self-correction prompt\n\
         \tschema                            Emit Draft 2020-12 JSON Schema for ProtocolIr\n\
         \tvalidate <file> [--json]          Validate Protocol DSL v5.5/v5.6 or ProtocolIr JSON\n\
         \tencode <ir.json>                  Encode JSON IR -> canonical .dsl\n\
         \tdecode <file.dsl|prose.txt>       Decode Protocol DSL v5.5/v5.6 / .dsl / prose -> JSON IR\n\
         \tmarkdown <file.dsl|ir.json>       Render notebook-ready Markdown table & steps\n\
         \tsi <file.dsl|ir.json>             Compile thesis/SI-quality experimental prose"
    );
}
