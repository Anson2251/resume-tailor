use markdown::mdast::Node;
use markdown::{Constructs, ParseOptions};

/// Parse standard Markdown (GFM via `markdown-rs` / mdast) and render it into safe Typst markup.
///
/// - `**bold**` -> `#strong[...]`
/// - `*italic*` / `_italic_` -> `#emph[...]`
/// - `~~strike~~` -> `#strike[...]` (double-tilde only, so `~13s`, `~82%` stay literal)
/// - `` `code` `` -> `#raw("...")`
/// - `[label](url)` -> `#link("...")[...]`
/// - `- bullet` / `1. item` -> Typst `-` / `+` lists (including nested lists)
/// - Plain text escapes Typst specials (`\`, `#`, `$`, `@`, `<`, `>`, `*`, `_`, `` ` ``, `~`,
///   `[`, `]`, `=`, and `//`/`/*`) so prose like `~82%`, `$100k`, `C#`, and `Vec<T>` renders
///   literally without syntax errors or silent non-breaking spaces.
pub fn markdown_to_typst(input: &str) -> String {
    if input.trim().is_empty() {
        return String::new();
    }

    let mut constructs = Constructs::gfm();
    // Keep `<T>`, `<10ms`, etc. as plain text instead of raw HTML.
    constructs.html_flow = false;
    constructs.html_text = false;
    // Avoid accidental 4-space indentation turning bullets into code blocks.
    constructs.code_indented = false;

    let opts = ParseOptions {
        constructs,
        // Never treat single `~` (e.g. `~13s ... ~82%`) as strikethrough.
        gfm_strikethrough_single_tilde: false,
        ..ParseOptions::default()
    };

    let Ok(ast) = markdown::to_mdast(input, &opts) else {
        return escape_typst_text(input);
    };

    let mut out = String::with_capacity(input.len() + 32);
    render_block(&ast, 0, &mut out);
    out.trim_end_matches('\n').to_string()
}

fn render_block(node: &Node, list_depth: usize, out: &mut String) {
    match node {
        Node::Root(root) => {
            render_blocks(&root.children, list_depth, out);
        }
        Node::Paragraph(p) => {
            render_inlines(&p.children, out);
        }
        Node::Heading(h) => {
            out.push_str("#strong[");
            render_inlines(&h.children, out);
            out.push(']');
        }
        Node::List(list) => {
            let marker = if list.ordered { "+ " } else { "- " };
            let indent = "  ".repeat(list_depth);
            for (idx, child) in list.children.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                }
                if let Node::ListItem(item) = child {
                    out.push_str(&indent);
                    out.push_str(marker);
                    render_list_item(&item.children, list_depth, out);
                }
            }
        }
        Node::Blockquote(bq) => {
            out.push_str("#quote[");
            render_blocks(&bq.children, list_depth, out);
            out.push(']');
        }
        Node::Code(code) => {
            out.push_str("#raw(block: true");
            if let Some(lang) = &code.lang {
                if !lang.trim().is_empty() {
                    out.push_str(", lang: \"");
                    escape_typst_string(lang.trim(), out);
                    out.push('"');
                }
            }
            out.push_str(", \"");
            escape_typst_string(&code.value, out);
            out.push_str("\")");
        }
        Node::ThematicBreak(_) => {
            out.push_str("#line(length: 100%, stroke: 0.4pt + luma(180))");
        }
        other => {
            render_inline(other, out);
        }
    }
}

fn render_blocks(nodes: &[Node], list_depth: usize, out: &mut String) {
    let mut first = true;
    for node in nodes {
        let mut piece = String::new();
        render_block(node, list_depth, &mut piece);
        if piece.is_empty() {
            continue;
        }
        if !first {
            out.push_str("\n\n");
        }
        out.push_str(&piece);
        first = false;
    }
}

fn render_list_item(children: &[Node], list_depth: usize, out: &mut String) {
    for (idx, child) in children.iter().enumerate() {
        match child {
            Node::Paragraph(p) => {
                if idx > 0 {
                    out.push_str(" \\\n");
                    out.push_str(&"  ".repeat(list_depth + 1));
                }
                render_inlines(&p.children, out);
            }
            Node::List(_) => {
                if idx > 0 {
                    out.push('\n');
                }
                render_block(child, list_depth + 1, out);
            }
            other => {
                if idx > 0 {
                    out.push('\n');
                    out.push_str(&"  ".repeat(list_depth + 1));
                }
                render_block(other, list_depth + 1, out);
            }
        }
    }
}

fn render_inlines(nodes: &[Node], out: &mut String) {
    for node in nodes {
        render_inline(node, out);
    }
}

fn render_inline(node: &Node, out: &mut String) {
    match node {
        Node::Text(t) => {
            out.push_str(&escape_typst_text(&t.value));
        }
        Node::Strong(s) => {
            out.push_str("#strong[");
            render_inlines(&s.children, out);
            out.push(']');
        }
        Node::Emphasis(e) => {
            out.push_str("#emph[");
            render_inlines(&e.children, out);
            out.push(']');
        }
        Node::Delete(d) => {
            out.push_str("#strike[");
            render_inlines(&d.children, out);
            out.push(']');
        }
        Node::InlineCode(c) => {
            out.push_str("#raw(\"");
            escape_typst_string(&c.value, out);
            out.push_str("\")");
        }
        Node::Link(l) => {
            out.push_str("#link(\"");
            escape_typst_string(&l.url, out);
            out.push_str("\")[");
            if l.children.is_empty() {
                out.push_str(&escape_typst_text(&l.url));
            } else {
                render_inlines(&l.children, out);
            }
            out.push(']');
        }
        Node::Break(_) => {
            out.push_str(" \\\n");
        }
        Node::Image(img) => {
            if !img.alt.is_empty() {
                out.push_str(&escape_typst_text(&img.alt));
            }
        }
        Node::Html(h) => {
            out.push_str(&escape_typst_text(&h.value));
        }
        other => {
            if let Some(children) = other.children() {
                render_inlines(children, out);
            }
        }
    }
}

/// Escape plain text so every character renders literally in Typst markup mode.
pub fn escape_typst_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' | '#' | '$' | '@' | '<' | '>' | '*' | '_' | '`' | '~' | '[' | ']' | '=' => {
                out.push('\\');
                out.push(c);
            }
            '/' => {
                // Prevent `//` line comments and `/*` block comments in Typst markup.
                if matches!(chars.peek(), Some('/' | '*')) {
                    out.push('\\');
                }
                out.push('/');
            }
            _ => out.push(c),
        }
    }
    out
}

fn escape_typst_string(input: &str, out: &mut String) {
    for c in input.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
}
