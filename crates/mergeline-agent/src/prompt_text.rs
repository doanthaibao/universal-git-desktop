//! The words the app sends. Agents answer what they are asked, so the
//! prompts are exact about the shape wanted back.

/// What the commit-message prompt demands.
pub const COMMIT_MESSAGE_INSTRUCTION: &str = "Write a Git commit message for these changes. \
The first line is a short summary in the imperative mood, at most 72 characters. \
If the change needs it, leave one blank line and add a few lines of why, wrapped at 72 characters. \
Answer with the message alone: no explanation, no quoting, no markdown fences, nothing around it. \
Do not use any tools; everything you need is in the diff below.\n\n";

/// What the explain prompt demands.
pub const EXPLAIN_INSTRUCTION: &str = "Explain what this change does in two or three short sentences, \
for someone who knows the codebase but has not seen this diff. Plain prose, no markdown. \
Do not use any tools; everything you need is below.\n\n";

/// A prompt is the instruction, then the material inside clear markers.
pub fn build_prompt(instruction: &str, material: &str) -> String {
    let mut prompt = String::with_capacity(instruction.len() + material.len() + 32);
    prompt.push_str(instruction);
    prompt.push_str("\n---\n");
    prompt.push_str(material);
    prompt.push_str("\n---\n");
    prompt
}
