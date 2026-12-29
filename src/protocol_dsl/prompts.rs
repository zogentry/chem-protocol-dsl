//! Verbatim Protocol DSL v5.5 LLM system prompt and validator self-correction prompt.

/// Full Protocol DSL v5.5 system prompt (formal BNF grammar, stackable vessel descriptors,
/// photochemistry, high-pressure reactors, microwave synthesis, stock solutions, eluent
/// additives, 31 core rules, 13 worked examples, 24-item verification checklist, and
/// exact reagent/amount preservation rules).
pub const DSL_SYSTEM_PROMPT_V55: &str = include_str!("../../prompts/protocol-dsl-v5.5.txt");

/// Protocol DSL v5.6 system prompt extending v5.5 with indexed protocol notes (`note-"..."`,
/// `NOTES_...;`), electrochemistry, neat/solvent-free reactions, two-pot `INTERMEDIATE` blocks,
/// and validated `yield-XX%` tokens.
pub const DSL_SYSTEM_PROMPT_V56: &str = include_str!("../../prompts/protocol-dsl-v5.6.txt");

/// Validator self-correction prompt fed back to the LLM when [`super::validate_dsl`]
/// reports structural or token errors.
pub const CORRECTION_PROMPT: &str = include_str!("../../prompts/correction-prompt.txt");

/// Build a ready-to-send correction user prompt from the original bench notes, the
/// LLM's previous DSL output, and formatted validation issues.
#[must_use]
pub fn build_correction_prompt(protocol: &str, dsl: &str, formatted_issues: &str) -> String {
    CORRECTION_PROMPT
        .replace("{protocol}", protocol)
        .replace("{dsl}", dsl)
        .replace("{issues}", formatted_issues)
}
