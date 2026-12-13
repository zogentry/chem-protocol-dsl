#![deny(clippy::all)]
#![forbid(unsafe_code)]

use chem_protocol_dsl::{
    decode_freeform, encode_dsl, format_llm_feedback, parse_dsl, protocol_ir_json_schema,
    render_markdown, render_si_prose, validate_protocol, ProtocolIr,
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
        "schema" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&protocol_ir_json_schema()).unwrap()
            );
        }
        "validate" => {
            let Some(path) = args.get(2) else {
                eprintln!("usage: chem-protocol-dsl validate <file.dsl|file.json>");
                process::exit(2);
            };
            let content = read_file(path);
            let ir = parse_input(path, &content);
            let report = validate_protocol(&ir);
            if args.iter().any(|a| a == "--json") {
                println!("{}", serde_json::to_string_pretty(&report).unwrap());
            } else {
                println!("{}", format_llm_feedback(&report));
            }
            if !report.valid {
                process::exit(1);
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
            let ir = if path.ends_with(".dsl") {
                parse_dsl(&content).unwrap_or_else(|e| {
                    eprintln!("DSL parse error: {e}");
                    process::exit(1);
                })
            } else {
                decode_freeform(&content)
            };
            println!("{}", serde_json::to_string_pretty(&ir).unwrap());
        }
        "markdown" => {
            let Some(path) = args.get(2) else {
                eprintln!("usage: chem-protocol-dsl markdown <file.dsl|file.json>");
                process::exit(2);
            };
            let content = read_file(path);
            let ir = parse_input(path, &content);
            let doc = render_markdown(&ir);
            print!("{}", doc.markdown);
        }
        "si" => {
            let Some(path) = args.get(2) else {
                eprintln!("usage: chem-protocol-dsl si <file.dsl|file.json>");
                process::exit(2);
            };
            let content = read_file(path);
            let ir = parse_input(path, &content);
            println!("{}", render_si_prose(&ir));
        }
        "prompt" => {
            print!("{}", include_str!("../../prompts/extract-protocol-dsl.md"));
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

fn parse_input(path: &str, content: &str) -> ProtocolIr {
    if path.ends_with(".json") {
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
         \tprompt                            Print the reusable LLM prompt & DSL grammar guide\n\
         \tschema                            Emit Draft 2020-12 JSON Schema for ProtocolIr\n\
         \tvalidate <file> [--json]          Run deterministic chemistry validator\n\
         \tencode <ir.json>                  Encode JSON IR -> canonical .dsl\n\
         \tdecode <file.dsl|prose.txt>       Decode .dsl or free-form prose -> JSON IR\n\
         \tmarkdown <file.dsl|ir.json>       Render notebook-ready Markdown table & steps\n\
         \tsi <file.dsl|ir.json>             Compile ACS/JACS Supporting Information (SI) prose"
    );
}
