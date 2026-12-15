use serde_json::{json, Value};

/// Built-in MCP prompts replacing the old app's in-app agent manuals.
pub fn prompt_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "markdown_syntax_guide",
            "description": "Quick reference for writing Markdown in Resume Tailor rich fields (parsed via mdast and rendered to Typst)."
        }),
        json!({
            "name": "tailor_job",
            "description": "Structured workflow for tailoring a job's resume and cover letter honestly against its JD."
        }),
        json!({
            "name": "cover_letter_craft",
            "description": "Concise, grounded cover-letter writing guidance without AI writing tells."
        }),
    ]
}

pub fn get_prompt(name: &str) -> Result<Value, String> {
    let text = match name {
        "markdown_syntax_guide" | "typst_syntax_guide" => {
            "Resume Tailor rich fields (summary, bullets, details, skills items, letter body) use standard **Markdown** (parsed to AST and rendered safely to Typst):\n\
             - Bold: `**bold**`\n\
             - Italic: `*italic*` or `_italic_`\n\
             - Strikethrough: `~~text~~` (single `~` such as `~82%` or `~13s` renders literally)\n\
             - Links: `[label](https://example.com)`\n\
             - Bullets: `- item` (nested lists supported)\n\
             - Inline code: `` `code` ``\n\
             - Special characters like `~`, `$100k`, `C#`, `@handle`, and `Vec<T>` are automatically escaped for Typst."
        }
        "tailor_job" => {
            "1. Call `get_jd` and `get_effective_resume` for the target `{pulse, handle}`.\n\
             2. Map concrete evidence from master (and `list_notes`) to JD requirements. Never invent facts, metrics, or skills — ask the user when evidence is missing (use `read_manual('skill-brainstorm')` if thin, or `read_manual('resume-answer-sheet')` for student/new-grad or unquantified drafts).\n\
             3. Tailor the headline/summary with `set_resume_header`, reorder relevant items/sections with `move_item` / `move_section` (using `top`, `bottom`, `before:<id>`, `after:<id>`), and hide irrelevant ones with `hide_items`.\n\
             4. Rewrite bullets using `set_item_field` (scope: job) in standard Markdown, and polish AI-sounding prose with `read_manual('humanizer')`.\n\
             5. Draft the cover letter with `set_letter` (see `read_manual('cover-letter-writer')`), visually inspect with `render_preview`, and run `export_pdf` to check page count and field diagnostics."
        }
        "cover_letter_craft" => {
            "Write direct, specific cover letters grounded in real project/work outcomes (call `read_manual('cover-letter-writer')` and `read_manual('humanizer')` for full guidance):\n\
             - Open with the role and one concrete reason you fit — no generic 'I am thrilled to apply' fluff.\n\
             - Use 2-3 short paragraphs or 2-3 crisp bullets tying specific past work to the JD.\n\
             - Avoid AI tells: not-X-but-Y contrasts, inflated claims, forced triads, and buzzword chains.\n\
             - Keep to 1 page and verify with `render_preview(kind: 'letter')` and `export_pdf(kind: 'letter')`."
        }
        other => return Err(format!("unknown prompt: {other}")),
    };

    Ok(json!({
        "description": name,
        "messages": [
            {
                "role": "user",
                "content": { "type": "text", "text": text }
            }
        ]
    }))
}
