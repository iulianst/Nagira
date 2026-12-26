//! Documents with formulas in place of code.

/// `text` with the language `math` for the closed code of [`super::common::nested`].
pub fn with_math(text: &str) -> String {
    let text = text.replace("~~~ rs", "~~~ math");
    let mut out = String::new();
    let mut parts = text.split("```").peekable();
    while let Some(part) = parts.next() {
        out.push_str(part);
        if let Some(next) = parts.peek() {
            let code = next.trim_start_matches(['\r', '\n', ' ', '\t', '>']);
            let is_opening = next.starts_with(['\r', '\n']) && code.starts_with("code");
            out.push_str(if is_opening { "```math" } else { "```" });
        }
    }
    out
}
