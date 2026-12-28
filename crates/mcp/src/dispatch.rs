use crate::manuals::{available_manual_names, get_manual, manuals};
use crate::readable_id::{decode_id, encode_json_uuids};
use base64::Engine as _;
use chrono::Utc;
use image::{ImageFormat, RgbaImage};
use resume_tailor_core::*;
use resume_tailor_render::{list_builtin_templates, RenderEngine};
use resume_tailor_store::{TemplateKind, TemplateStore, WorkspaceStore};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::Cursor;
use uuid::Uuid;

/// Activity event emitted on every MCP tool call so the GUI can display live agent activity.
#[derive(Debug, Clone)]
pub struct ActivityEvent {
    pub tool: String,
    pub summary: String,
    pub ok: bool,
    pub arguments: Option<String>,
    pub error: Option<String>,
}

/// JSON Schema definitions returned by `tools/list`.
pub fn tool_definitions() -> Vec<Value> {
    vec![
        tool_def(
            "list_pulses",
            "List all application pulses (batches, e.g. 'Cycle 2') in the open workspace.",
            json!({ "type": "object", "properties": {} }),
        ),
        tool_def(
            "list_jobs",
            "List jobs in the open workspace, optionally filtered by pulse.",
            json!({
                "type": "object",
                "properties": { "pulse": { "type": "string" } }
            }),
        ),
        tool_def(
            "get_master",
            "Read the master resume (contact, default title/summary, all items, default layout).",
            json!({ "type": "object", "properties": {} }),
        ),
        tool_def(
            "get_effective_resume",
            "Read the resolved resume for a job (master + pulse + job overrides), with every field annotated by source (master|pulse|job) and visible/hidden status.",
            json!({
                "type": "object",
                "required": ["pulse", "handle"],
                "properties": {
                    "pulse": { "type": "string" },
                    "handle": { "type": "string" }
                }
            }),
        ),
        tool_def(
            "get_jd",
            "Read the job description (jd.md) and posting metadata for a job.",
            json!({
                "type": "object",
                "required": ["pulse", "handle"],
                "properties": {
                    "pulse": { "type": "string" },
                    "handle": { "type": "string" }
                }
            }),
        ),
        tool_def(
            "create_pulse",
            "Create a new application pulse (e.g. 'Cycle 3' or a mission code).",
            json!({
                "type": "object",
                "required": ["name"],
                "properties": { "name": { "type": "string" } }
            }),
        ),
        tool_def(
            "create_job",
            "Create a fresh job inside a pulse. Fresh jobs start with empty patches and inherit master/pulse defaults live.",
            json!({
                "type": "object",
                "required": ["pulse", "handle"],
                "properties": {
                    "pulse": { "type": "string" },
                    "handle": { "type": "string" },
                    "company": { "type": "string" },
                    "role": { "type": "string" },
                    "board": { "type": "string" },
                    "posting_id": { "type": "string" },
                    "url": { "type": "string" }
                }
            }),
        ),
        tool_def(
            "set_jd",
            "Set or replace a job's description text (jd.md).",
            json!({
                "type": "object",
                "required": ["pulse", "handle", "text"],
                "properties": {
                    "pulse": { "type": "string" },
                    "handle": { "type": "string" },
                    "text": { "type": "string" }
                }
            }),
        ),
        tool_def(
            "set_resume_header",
            "Set or reset the resume's `title` and/or `summary` at master or job scope. `summary` uses standard Markdown (**bold**, *italic*, [text](url), - bullets); characters like ~, $, #, @, < are rendered literally. Pass `reset_title: true` or `reset_summary: true` on a job to inherit from master. For student/new-grad or generic drafts, call `read_manual('resume-answer-sheet')`; polish AI-sounding prose with `read_manual('humanizer')`.",
            json!({
                "type": "object",
                "required": ["scope"],
                "properties": {
                    "scope": scope_schema(),
                    "title": { "type": "string", "description": "Resume headline/title." },
                    "summary": { "type": "string", "description": "Resume summary in Markdown." },
                    "reset_title": { "type": "boolean", "description": "Reset title override to inherit from master (or clear on master)." },
                    "reset_summary": { "type": "boolean", "description": "Reset summary override to inherit from master (or clear on master)." }
                }
            }),
        ),
        tool_def(
            "set_contact",
            "Set or clear fields on the Master resume's contact header (full_name, email, phone, location, website, linkedin) and optionally replace the custom contact fields (up to 4). Omit a field to leave it unchanged; pass an empty string to clear it, and `custom_fields: []` to remove every custom field. Contact is shared by every resume and cover letter, so there are no pulse or job overrides.",
            json!({
                "type": "object",
                "properties": {
                    "full_name": { "type": "string", "description": "Full name shown at the top of resumes and letters." },
                    "email": { "type": "string" },
                    "phone": { "type": "string" },
                    "location": { "type": "string" },
                    "website": { "type": "string" },
                    "linkedin": { "type": "string" },
                    "custom_fields": {
                        "type": "array",
                        "maxItems": MAX_CONTACT_CUSTOM_FIELDS,
                        "description": "Replaces the whole custom contact field list (e.g. GitHub, portfolio). Pass [] to clear it.",
                        "items": {
                            "type": "object",
                            "required": ["name", "value"],
                            "properties": {
                                "name": { "type": "string", "description": "Field label, e.g. GitHub." },
                                "value": { "type": "string", "description": "Field value, e.g. github.com/user." }
                            }
                        }
                    }
                }
            }),
        ),
        tool_def(
            "set_item_field",
            "Set a field on a resume item (use `set_resume_header` for resume title/summary). Scope is explicit: {kind:'job', pulse, handle} writes a job override (auto-dropped if equal to master); {kind:'master'} edits master directly (supports dry_run:true for impact report). Rich fields (bullets, details, items, body) use standard Markdown (**bold**, *italic*, [text](url), - bullets); characters like ~, $, #, @, < are rendered literally. For student/new-grad or unquantified bullets, call `read_manual('resume-answer-sheet')`; polish AI-sounding prose with `read_manual('humanizer')`.",
            json!({
                "type": "object",
                "required": ["scope", "item_id", "field", "value"],
                "properties": {
                    "scope": scope_schema(),
                    "item_id": { "type": "string" },
                    "field": { "type": "string" },
                    "value": { "type": "string" },
                    "dry_run": { "type": "boolean" }
                }
            }),
        ),
        tool_def(
            "reset_item_field",
            "Revert a job override back to master ('Use master'). Omit `field` to reset all fields of the item.",
            json!({
                "type": "object",
                "required": ["pulse", "handle", "item_id"],
                "properties": {
                    "pulse": { "type": "string" },
                    "handle": { "type": "string" },
                    "item_id": { "type": "string" },
                    "field": { "type": "string" }
                }
            }),
        ),
        tool_def(
            "promote_override_to_master",
            "Apply a job's field override to master ('Apply to master'). Supports dry_run:true to preview which other jobs inherit vs. override the field.",
            json!({
                "type": "object",
                "required": ["pulse", "handle", "item_id", "field"],
                "properties": {
                    "pulse": { "type": "string" },
                    "handle": { "type": "string" },
                    "item_id": { "type": "string" },
                    "field": { "type": "string" },
                    "dry_run": { "type": "boolean" }
                }
            }),
        ),
        tool_def(
            "add_item",
            "Add a new item to master. Set hidden_by_default:true for niche/one-off items that should stay hidden everywhere until explicitly turned on with show_items. If the resume is thin or the user is unsure what to add, call `read_manual('skill-brainstorm')` first.",
            json!({
                "type": "object",
                "required": ["section", "fields"],
                "properties": {
                    "section": { "type": "string", "enum": ["experience", "projects", "education", "skills"] },
                    "id": { "type": "string", "description": "Optional slug ID; auto-generated if omitted." },
                    "hidden_by_default": { "type": "boolean" },
                    "fields": { "type": "object" }
                }
            }),
        ),
        tool_def(
            "move_item",
            "Move one item relative to others in its section without affecting visibility. Returns the resulting resolved section order.",
            json!({
                "type": "object",
                "required": ["scope", "item_id", "position"],
                "properties": {
                    "scope": scope_schema(),
                    "item_id": { "type": "string" },
                    "position": position_schema()
                }
            }),
        ),
        tool_def(
            "move_section",
            "Move one resume section relative to others without affecting visibility or titles. Returns the resulting resolved section order.",
            json!({
                "type": "object",
                "required": ["scope", "section_id", "position"],
                "properties": {
                    "scope": scope_schema(),
                    "section_id": { "type": "string" },
                    "position": position_schema()
                }
            }),
        ),
        tool_def(
            "set_section_settings",
            "Configure a resume section's layout direction ('col' for 1-column vertical list, 'row' for 2-column grid), visibility, or custom heading title at master, pulse, or job scope.",
            json!({
                "type": "object",
                "required": ["scope", "section_id"],
                "properties": {
                    "scope": scope_schema(),
                    "section_id": { "type": "string", "description": "Section ID (e.g. 'summary', 'experience', 'projects', 'education', 'skills', or custom section ID)." },
                    "direction": { "type": "string", "enum": ["col", "row"], "description": "'col' = 1-column vertical list, 'row' = 2-column grid within the section." },
                    "visible": { "type": "boolean", "description": "Show or hide this section." },
                    "title": { "type": "string", "description": "Custom heading title for this section." },
                    "reset_title": { "type": "boolean", "description": "Reset custom heading title back to the default." }
                }
            }),
        ),
        tool_def(
            "set_layout_style",
            "Configure page-level resume layout and style at master, pulse, or job scope (1-column vs 2-column page layout, template, accent color, font, density, paper size).",
            json!({
                "type": "object",
                "required": ["scope"],
                "properties": {
                    "scope": scope_schema(),
                    "columns": { "type": "string", "enum": ["1", "2"], "description": "Page-level column layout ('1' or '2')." },
                    "template": { "type": "string", "description": "Resume template ID (e.g. 'compact', 'classic', 'modern', 'minimal')." },
                    "accent": { "type": "string", "description": "Accent hex color (e.g. '#1e3a5f')." },
                    "font": { "type": "string", "description": "Font preset ('sans', 'serif', 'mono') or font family name." },
                    "reset_font": { "type": "boolean", "description": "Reset font back to template default." },
                    "density": { "type": "number", "minimum": 0.55, "maximum": 1.5, "description": "Spacing density multiplier (0.55 to 1.5; default 1.0)." },
                    "paper": { "type": "string", "enum": ["letter", "a4"], "description": "Paper size ('letter' or 'a4')." }
                }
            }),
        ),
        tool_def(
            "set_item_order",
            "Set a priority-prefix order for items in a section. Omitted IDs are NEVER hidden; they follow in inherited order.",
            json!({
                "type": "object",
                "required": ["scope", "section_id", "item_ids"],
                "properties": {
                    "scope": scope_schema(),
                    "section_id": { "type": "string" },
                    "item_ids": { "type": "array", "items": { "type": "string" } }
                }
            }),
        ),
        tool_def(
            "reset_item_order",
            "Reset item ordering in a section back to inherited order.",
            json!({
                "type": "object",
                "required": ["scope", "section_id"],
                "properties": {
                    "scope": scope_schema(),
                    "section_id": { "type": "string" }
                }
            }),
        ),
        tool_def(
            "show_items",
            "Make one or more items visible at the given scope without changing order.",
            json!({
                "type": "object",
                "required": ["scope", "item_ids"],
                "properties": {
                    "scope": scope_schema(),
                    "item_ids": { "type": "array", "items": { "type": "string" } }
                }
            }),
        ),
        tool_def(
            "hide_items",
            "Hide one or more items at the given scope without changing order.",
            json!({
                "type": "object",
                "required": ["scope", "item_ids"],
                "properties": {
                    "scope": scope_schema(),
                    "item_ids": { "type": "array", "items": { "type": "string" } }
                }
            }),
        ),
        tool_def(
            "set_letter",
            "Update a job's cover letter body (Markdown) and optional signoff/show_re_line. Before drafting for the first time in a session, call `read_manual('cover-letter-writer')`, and polish wording with `read_manual('humanizer')`.",
            json!({
                "type": "object",
                "required": ["pulse", "handle"],
                "properties": {
                    "pulse": { "type": "string" },
                    "handle": { "type": "string" },
                    "body": { "type": "string" },
                    "signoff": { "type": "string" },
                    "show_re_line": { "type": "boolean" }
                }
            }),
        ),
        tool_def(
            "patch_letter",
            "Edit a job's cover letter body (letter.md) with an exact search-and-replace. Rejects the edit without modifying the file if `search` is empty, has zero matches, or matches more than once.",
            json!({
                "type": "object",
                "required": ["pulse", "handle", "search", "replace"],
                "properties": {
                    "pulse": { "type": "string" },
                    "handle": { "type": "string" },
                    "search": { "type": "string", "description": "Exact existing text to replace (must match exactly once)." },
                    "replace": { "type": "string", "description": "Replacement text (may be empty to delete the matched snippet)." }
                }
            }),
        ),
        tool_def(
            "get_additional",
            "Read a job's additional materials document (heading and raw Typst body stored in additional.typ).",
            json!({
                "type": "object",
                "required": ["pulse", "handle"],
                "properties": {
                    "pulse": { "type": "string" },
                    "handle": { "type": "string" }
                }
            }),
        ),
        tool_def(
            "set_additional",
            "Update a job's additional materials document heading and/or raw Typst body (stored in additional.typ). Inherits the job's effective resume accent color, density, and paper size, and the cover letter's font.",
            json!({
                "type": "object",
                "required": ["pulse", "handle"],
                "properties": {
                    "pulse": { "type": "string" },
                    "handle": { "type": "string" },
                    "heading": { "type": "string", "description": "Customizable document heading (e.g. 'Additional Materials', 'Portfolio')." },
                    "body": { "type": "string", "description": "Raw Typst markup body." }
                }
            }),
        ),
        tool_def(
            "patch_additional",
            "Edit a job's additional materials raw Typst body (additional.typ) with an exact search-and-replace. Rejects the edit without modifying the file if `search` is empty, has zero matches, or matches more than once.",
            json!({
                "type": "object",
                "required": ["pulse", "handle", "search", "replace"],
                "properties": {
                    "pulse": { "type": "string" },
                    "handle": { "type": "string" },
                    "search": { "type": "string", "description": "Exact existing text to replace (must match exactly once)." },
                    "replace": { "type": "string", "description": "Replacement text (may be empty to delete the matched snippet)." }
                }
            }),
        ),
        tool_def(
            "finalise_job",
            "Take an immutable snapshot of a job's resolved resume, letter, and template provenance (embedding custom template source) in its History panel.",
            json!({
                "type": "object",
                "required": ["pulse", "handle"],
                "properties": {
                    "pulse": { "type": "string" },
                    "handle": { "type": "string" },
                    "label": { "type": "string" }
                }
            }),
        ),
        tool_def(
            "list_snapshots",
            "List finalised snapshots in a job's history.",
            json!({
                "type": "object",
                "required": ["pulse", "handle"],
                "properties": {
                    "pulse": { "type": "string" },
                    "handle": { "type": "string" }
                }
            }),
        ),
        tool_def(
            "list_notes",
            "List shared workspace notes (notes/*.md).",
            json!({ "type": "object", "properties": {} }),
        ),
        tool_def(
            "set_note",
            "Create or update a shared workspace note (never exported to PDF).",
            json!({
                "type": "object",
                "required": ["id", "title", "body"],
                "properties": {
                    "id": { "type": "string" },
                    "title": { "type": "string" },
                    "body": { "type": "string" }
                }
            }),
        ),
        tool_def(
            "list_templates",
            "List built-in and app-level custom templates.",
            json!({ "type": "object", "properties": {} }),
        ),
        tool_def(
            "validate_field",
            "Dry-run render a Markdown rich-text field to Typst and return any diagnostics before writing.",
            json!({
                "type": "object",
                "required": ["text"],
                "properties": { "text": { "type": "string" } }
            }),
        ),
        tool_def(
            "export_pdf",
            "Compile and write a job's resume, cover letter, or additional materials PDF to its job folder, returning path, page_count, and any field diagnostics.",
            json!({
                "type": "object",
                "required": ["pulse", "handle", "kind"],
                "properties": {
                    "pulse": { "type": "string" },
                    "handle": { "type": "string" },
                    "kind": { "type": "string", "enum": ["resume", "letter", "additional"] }
                }
            }),
        ),
        tool_def(
            "render_preview",
            "Render a resume, cover letter, or additional materials document to PNG page images so you can visually inspect layout, spacing, typography, line wraps, and page breaks. Pass `scope: {kind:'master'}` for master resume, or `scope: {kind:'job', pulse, handle}` (or top-level `pulse` + `handle`) for a job's resume, cover letter, or additional materials. Returns page metadata plus PNG image blocks.",
            json!({
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "enum": ["resume", "letter", "additional"], "description": "Document kind to render (default: 'resume')." },
                    "scope": scope_schema(),
                    "pulse": { "type": "string", "description": "Job pulse name (shorthand when omitting `scope`)." },
                    "handle": { "type": "string", "description": "Job handle (shorthand when omitting `scope`)." },
                    "page": { "type": "integer", "minimum": 1, "description": "Optional 1-based page number; omit to render all pages (up to 4)." },
                    "dpi": { "type": "number", "minimum": 72, "maximum": 216, "description": "Render resolution in DPI (default: 144)." }
                }
            }),
        ),
        tool_def(
            "list_manuals",
            "List bundled Resume Tailor guidance manuals (name, description, character count). Call `read_manual` with a manual's exact name to load its full guidance.",
            json!({ "type": "object", "properties": {} }),
        ),
        tool_def(
            "read_manual",
            "Read one bundled Resume Tailor manual by exact name. Call BEFORE drafting, troubleshooting, or answering software questions (read each relevant manual at most once per session): 'resume-tailor-system' (app/tool mechanics, pulses, overrides, layout), 'cover-letter-writer' (before drafting or editing any cover letter), 'skill-brainstorm' (thin resume, empty section, or user has no ideas), 'resume-answer-sheet' (student/new-grad resume or unquantified/generic bullets), 'humanizer' (before saving bullets, summary, or cover letter prose that sounds AI-written).",
            json!({
                "type": "object",
                "required": ["name"],
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "Exact manual name (e.g. 'resume-tailor-system', 'cover-letter-writer', 'skill-brainstorm', 'resume-answer-sheet', 'humanizer')."
                    }
                }
            }),
        ),
    ]
}

fn tool_def(name: &str, description: &str, input_schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema,
    })
}

fn scope_schema() -> Value {
    json!({
        "type": "object",
        "required": ["kind"],
        "properties": {
            "kind": { "type": "string", "enum": ["master", "pulse", "job"] },
            "pulse": { "type": "string" },
            "handle": { "type": "string" }
        }
    })
}

fn position_schema() -> Value {
    json!({
        "type": "string",
        "description": "Target position: \"top\", \"bottom\", \"before:<id>\", or \"after:<id>\" (e.g. \"before:experience\", \"after:skills\")."
    })
}

/// Dispatch one MCP tool call against the single-owner workspace inside the GUI main process.
///
/// Outbound canonical UUIDs are encoded into bijective `uuid-readable-rs` sentences so LLMs
/// never have to transcribe raw hex UUIDs; inbound readable sentences are decoded back to their
/// exact underlying UUIDs.
pub fn dispatch_tool(
    ws: &mut Workspace,
    store: &WorkspaceStore,
    engine: &RenderEngine,
    user_templates: Option<&TemplateStore>,
    tool: &str,
    args: &Value,
) -> Result<Value, String> {
    dispatch_tool_inner(ws, store, engine, user_templates, tool, args).map(encode_json_uuids)
}

fn dispatch_tool_inner(
    ws: &mut Workspace,
    store: &WorkspaceStore,
    engine: &RenderEngine,
    user_templates: Option<&TemplateStore>,
    tool: &str,
    args: &Value,
) -> Result<Value, String> {
    match tool {
        "list_pulses" => {
            let pulses: Vec<Value> = ws
                .pulses
                .values()
                .map(|p| {
                    let job_count = ws.jobs.keys().filter(|(pn, _)| pn == &p.name).count();
                    json!({ "name": p.name, "id": p.id, "job_count": job_count })
                })
                .collect();
            Ok(json!({ "pulses": pulses }))
        }

        "list_jobs" => {
            let filter_pulse = args.get("pulse").and_then(Value::as_str);
            let jobs: Vec<Value> = ws
                .jobs
                .iter()
                .filter(|((p, _), _)| filter_pulse.is_none_or(|fp| fp == p))
                .map(|((p, h), j)| {
                    json!({
                        "pulse": p,
                        "handle": h,
                        "id": j.id,
                        "name": j.name,
                        "company": j.posting.company,
                        "role": j.posting.role,
                        "status": j.status,
                        "snapshot_count": j.snapshots.len(),
                    })
                })
                .collect();
            Ok(json!({ "jobs": jobs }))
        }

        "get_master" => serde_json::to_value(&ws.master).map_err(|e| e.to_string()),

        "get_effective_resume" => {
            let (pulse, handle) = req_job_key(args)?;
            let j = ws
                .jobs
                .get(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| format!("job not found: {pulse}/{handle}"))?;
            let eff = resolve_resume(&ws.master, ws.pulses.get(&pulse), Some(j));
            let visible_items: usize = eff
                .sections
                .iter()
                .map(|s| s.items.iter().filter(|i| i.visible).count())
                .sum();
            let has_exp_or_proj = eff
                .sections
                .iter()
                .filter(|s| matches!(s.id.0.as_str(), "experience" | "projects"))
                .any(|s| s.items.iter().any(|i| i.visible));
            let hint = if visible_items <= 2 || !has_exp_or_proj {
                "Thin resume detected — call read_manual('skill-brainstorm') to excavate real experience before adding items, or read_manual('resume-answer-sheet') for JD-mapped tailoring."
            } else {
                "When tailoring bullets or summary, consider read_manual('resume-answer-sheet') (if student/new-grad or unquantified) and read_manual('humanizer') before saving."
            };
            let mut val = serde_json::to_value(&eff).map_err(|e| e.to_string())?;
            if let Some(obj) = val.as_object_mut() {
                obj.insert("_hint".into(), json!(hint));
            }
            Ok(val)
        }

        "get_jd" => {
            let (pulse, handle) = req_job_key(args)?;
            let j = ws
                .jobs
                .get(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| format!("job not found: {pulse}/{handle}"))?;
            let hint = if j.jd.trim().is_empty() {
                "No JD is saved yet — ask the user for the posting text and save it with set_jd before tailoring."
            } else {
                "For tailoring or cover letter drafting, call read_manual('resume-answer-sheet'), read_manual('cover-letter-writer'), and read_manual('humanizer') (once per session as relevant)."
            };
            Ok(json!({
                "posting": j.posting,
                "jd": j.jd,
                "_hint": hint,
            }))
        }

        "create_pulse" => {
            let name = req_str(args, "name")?;
            apply(ws, Action::CreatePulse { name: name.clone() }).map_err(|e| e.to_string())?;
            store.save_pulse(&ws.pulses[&name]).map_err(|e| e.to_string())?;
            Ok(json!({ "created": name }))
        }

        "create_job" => {
            let (pulse, handle) = req_job_key(args)?;
            let posting = Posting {
                company: opt_str(args, "company").unwrap_or_default(),
                role: opt_str(args, "role").unwrap_or_default(),
                board: opt_str(args, "board"),
                posting_id: opt_str(args, "posting_id"),
                url: opt_str(args, "url"),
                ..Default::default()
            };
            apply(
                ws,
                Action::CreateJob {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                    posting,
                },
            )
            .map_err(|e| e.to_string())?;
            let job = &ws.jobs[&(pulse.clone(), handle.clone())];
            store.save_job(&pulse, job).map_err(|e| e.to_string())?;
            Ok(json!({ "pulse": pulse, "handle": handle, "id": job.id }))
        }

        "set_jd" => {
            let (pulse, handle) = req_job_key(args)?;
            let text = req_str(args, "text")?;
            let job = ws
                .jobs
                .get_mut(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| format!("job not found: {pulse}/{handle}"))?;
            job.jd = text;
            job.touch();
            store.save_job(&pulse, job).map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true, "revision": job.revision }))
        }

        "set_resume_header" => {
            let scope = parse_scope(args)?;
            let reset_title = args
                .get("reset_title")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let reset_summary = args
                .get("reset_summary")
                .and_then(Value::as_bool)
                .unwrap_or(false);

            let title = if reset_title {
                Some(None)
            } else {
                opt_str(args, "title").map(Some)
            };
            let summary = if reset_summary {
                Some(None)
            } else {
                opt_str(args, "summary").map(Some)
            };

            if title.is_none() && summary.is_none() {
                return Err(
                    "provide at least one of 'title', 'summary', 'reset_title', or 'reset_summary'"
                        .into(),
                );
            }

            apply(
                ws,
                Action::SetResumeHeader {
                    scope: scope.clone(),
                    title,
                    summary,
                },
            )
            .map_err(|e| e.to_string())?;
            persist_scope(ws, store, &scope)?;

            let eff = match &scope {
                Scope::Master => resolve_resume(&ws.master, None, None),
                Scope::Pulse { pulse } => resolve_resume(&ws.master, ws.pulses.get(pulse), None),
                Scope::Job { pulse, handle } => resolve_resume(
                    &ws.master,
                    ws.pulses.get(pulse),
                    ws.jobs.get(&(pulse.clone(), handle.clone())),
                ),
            };
            Ok(json!({
                "ok": true,
                "title": eff.title,
                "summary": eff.summary,
            }))
        }

        "set_contact" => {
            let custom_fields = match args.get("custom_fields") {
                None | Some(Value::Null) => None,
                Some(Value::Array(items)) => {
                    let mut out = Vec::with_capacity(items.len());
                    for (idx, item) in items.iter().enumerate() {
                        let obj = item.as_object().ok_or_else(|| {
                            format!(
                                "custom_fields[{idx}] must be an object with 'name' and 'value' strings"
                            )
                        })?;
                        let text = |key: &str| -> Result<String, String> {
                            match obj.get(key) {
                                Some(Value::String(s)) => Ok(s.clone()),
                                Some(_) => {
                                    Err(format!("custom_fields[{idx}].{key} must be a string"))
                                }
                                None => Err(format!("custom_fields[{idx}] is missing '{key}'")),
                            }
                        };
                        out.push(ContactCustomField {
                            name: text("name")?,
                            value: text("value")?,
                        });
                    }
                    Some(out)
                }
                Some(_) => {
                    return Err(
                        "'custom_fields' must be an array of {name, value} objects".into()
                    );
                }
            };

            let patch = ContactPatch {
                full_name: opt_str(args, "full_name"),
                email: opt_str(args, "email"),
                phone: opt_str(args, "phone"),
                location: opt_str(args, "location"),
                website: opt_str(args, "website"),
                linkedin: opt_str(args, "linkedin"),
                custom_fields,
            };
            if patch == ContactPatch::default() {
                return Err(
                    "provide at least one of 'full_name', 'email', 'phone', 'location', 'website', 'linkedin', or 'custom_fields'"
                        .into(),
                );
            }

            apply(ws, Action::SetContact { patch }).map_err(|e| e.to_string())?;
            persist_scope(ws, store, &Scope::Master)?;
            Ok(json!({ "ok": true, "contact": ws.master.contact }))
        }

        "set_item_field" => {
            let scope = parse_scope(args)?;
            let item_id = req_id(args, "item_id")?;
            let field = req_str(args, "field")?;
            let value = req_str(args, "value")?;
            let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(false);

            if dry_run && matches!(scope, Scope::Master) {
                let impact = compute_item_field_impact(ws, &item_id, &field);
                return Ok(json!({ "dry_run": true, "impact": impact }));
            }

            let out = apply(
                ws,
                Action::SetItemField {
                    scope: scope.clone(),
                    item_id,
                    field,
                    value,
                },
            )
            .map_err(|e| e.to_string())?;
            persist_scope(ws, store, &scope)?;
            Ok(json!({ "ok": true, "impact": out.impact }))
        }

        "reset_item_field" => {
            let (pulse, handle) = req_job_key(args)?;
            let item_id = req_id(args, "item_id")?;
            let field = opt_str(args, "field");
            apply(
                ws,
                Action::ResetItemField {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                    item_id,
                    field,
                },
            )
            .map_err(|e| e.to_string())?;
            store
                .save_job(&pulse, &ws.jobs[&(pulse.clone(), handle.clone())])
                .map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true }))
        }

        "promote_override_to_master" => {
            let (pulse, handle) = req_job_key(args)?;
            let item_id = req_id(args, "item_id")?;
            let field = req_str(args, "field")?;
            let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(false);

            if dry_run {
                let impact = compute_item_field_impact(ws, &item_id, &field);
                return Ok(json!({ "dry_run": true, "impact": impact }));
            }

            let out = apply(
                ws,
                Action::PromoteOverrideToMaster {
                    pulse,
                    handle,
                    item_id,
                    field,
                },
            )
            .map_err(|e| e.to_string())?;
            store.save_workspace(ws).map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true, "impact": out.impact }))
        }

        "add_item" => {
            let section = req_str(args, "section")?;
            let hidden_by_default = args
                .get("hidden_by_default")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let fields = args
                .get("fields")
                .and_then(Value::as_object)
                .ok_or("missing object 'fields'")?;
            let existing = all_master_item_ids(&ws.master);
            let hint = fields
                .get("role")
                .or_else(|| fields.get("name"))
                .or_else(|| fields.get("school"))
                .or_else(|| fields.get("category"))
                .and_then(Value::as_str)
                .unwrap_or(&section);
            let id = opt_str(args, "id")
                .map(|s| decode_id(&s))
                .unwrap_or_else(|| generate_slug_id(hint, &existing));
            let s = |k: &str| {
                fields
                    .get(k)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            };

            let item = match section.as_str() {
                "experience" => NewItem::Experience(Experience {
                    id: id.clone(),
                    role: s("role"),
                    company: s("company"),
                    location: s("location"),
                    start_date: s("start_date"),
                    end_date: s("end_date"),
                    current: fields.get("current").and_then(Value::as_bool).unwrap_or(false),
                    bullets: s("bullets"),
                }),
                "projects" => NewItem::Project(Project {
                    id: id.clone(),
                    name: s("name"),
                    link: s("link"),
                    tech: s("tech"),
                    start_date: s("start_date"),
                    end_date: s("end_date"),
                    bullets: s("bullets"),
                }),
                "education" => NewItem::Education(Education {
                    id: id.clone(),
                    school: s("school"),
                    degree: s("degree"),
                    field: s("field"),
                    start_date: s("start_date"),
                    end_date: s("end_date"),
                    pursuing: args.get("pursuing").and_then(Value::as_bool).unwrap_or(false),
                    gpa: s("gpa"),
                    details: s("details"),
                }),
                "skills" => NewItem::SkillGroup(SkillGroup {
                    id: id.clone(),
                    category: s("category"),
                    items: s("items"),
                }),
                other => return Err(format!("unsupported section: {other}")),
            };

            apply(ws, Action::AddItem { item, hidden_by_default }).map_err(|e| e.to_string())?;
            store.save_master(&ws.master).map_err(|e| e.to_string())?;
            Ok(json!({ "id": id, "hidden_by_default": hidden_by_default }))
        }

        "move_item" => {
            let scope = parse_scope(args)?;
            let item_id = req_id(args, "item_id")?;
            let position = parse_position_str(args)?;
            let sec = find_item_section(&ws.master, &item_id)
                .ok_or_else(|| format!("item not found: {item_id}"))?;
            apply(
                ws,
                Action::MoveItem {
                    scope: scope.clone(),
                    item_id,
                    position,
                },
            )
            .map_err(|e| e.to_string())?;
            persist_scope(ws, store, &scope)?;
            Ok(describe_section_items(ws, &scope, &sec))
        }

        "move_section" => {
            let scope = parse_scope(args)?;
            let section_id = SectionId(req_id(args, "section_id")?);
            let pos = parse_position_sec(args)?;
            apply(
                ws,
                Action::MoveSection {
                    scope: scope.clone(),
                    section_id,
                    position: pos,
                },
            )
            .map_err(|e| e.to_string())?;
            persist_scope(ws, store, &scope)?;
            Ok(describe_sections(ws, &scope))
        }

        "set_section_settings" => {
            let scope = parse_scope(args)?;
            let section_id = SectionId(req_id(args, "section_id")?);
            let reset_title = args
                .get("reset_title")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let title = if reset_title {
                Some(None)
            } else {
                opt_str(args, "title").map(Some)
            };
            let visible = args.get("visible").and_then(Value::as_bool);
            let direction = match opt_str(args, "direction").as_deref() {
                None => None,
                Some("col" | "1" | "1-col") => Some(Flow::Col),
                Some("row" | "2" | "2-col") => Some(Flow::Row),
                Some(other) => {
                    return Err(format!(
                        "invalid direction '{other}'; expected 'col' (1-column) or 'row' (2-column)"
                    ))
                }
            };

            let patch = SectionPatch {
                title,
                visible,
                direction,
            };
            if patch.is_empty() {
                return Err(
                    "provide at least one of 'direction', 'visible', 'title', or 'reset_title'"
                        .into(),
                );
            }

            apply(
                ws,
                Action::SetSectionSettings {
                    scope: scope.clone(),
                    section_id,
                    patch,
                },
            )
            .map_err(|e| e.to_string())?;
            persist_scope(ws, store, &scope)?;
            Ok(describe_sections(ws, &scope))
        }

        "set_layout_style" => {
            let scope = parse_scope(args)?;
            let mut patch = LayoutPatch::default();
            if let Some(tpl) = opt_str(args, "template") {
                patch.template = Some(tpl);
            }
            if let Some(acc) = opt_str(args, "accent") {
                patch.accent = Some(acc);
            }
            let reset_font = args
                .get("reset_font")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if reset_font {
                patch.font = Some(None);
            } else if let Some(f) = opt_str(args, "font") {
                patch.font = Some(Some(f));
            }
            if let Some(cols) = opt_str(args, "columns") {
                patch.columns = Some(match cols.as_str() {
                    "1" | "one" => Columns::One,
                    "2" | "two" => Columns::Two,
                    other => {
                        return Err(format!(
                            "invalid columns '{other}'; expected '1' or '2'"
                        ))
                    }
                });
            }
            if let Some(d) = args.get("density").and_then(Value::as_f64) {
                patch.density = Some((d as f32).clamp(0.55, 1.5));
            }
            if let Some(p) = opt_str(args, "paper") {
                patch.paper = Some(match p.to_ascii_lowercase().as_str() {
                    "letter" => PaperSize::Letter,
                    "a4" => PaperSize::A4,
                    other => {
                        return Err(format!(
                            "invalid paper '{other}'; expected 'letter' or 'a4'"
                        ))
                    }
                });
            }

            apply(
                ws,
                Action::SetLayoutStyle {
                    scope: scope.clone(),
                    patch,
                },
            )
            .map_err(|e| e.to_string())?;
            persist_scope(ws, store, &scope)?;

            let eff = match &scope {
                Scope::Master => resolve_resume(&ws.master, None, None),
                Scope::Pulse { pulse } => resolve_resume(&ws.master, ws.pulses.get(pulse), None),
                Scope::Job { pulse, handle } => resolve_resume(
                    &ws.master,
                    ws.pulses.get(pulse),
                    ws.jobs.get(&(pulse.clone(), handle.clone())),
                ),
            };
            Ok(json!({ "ok": true, "style": eff.style }))
        }

        "set_item_order" => {
            let scope = parse_scope(args)?;
            let section_id = SectionId(req_id(args, "section_id")?);
            let item_ids = req_id_array(args, "item_ids")?;
            apply(
                ws,
                Action::SetItemOrder {
                    scope: scope.clone(),
                    section_id: section_id.clone(),
                    item_ids,
                },
            )
            .map_err(|e| e.to_string())?;
            persist_scope(ws, store, &scope)?;
            Ok(describe_section_items(ws, &scope, &section_id))
        }

        "reset_item_order" => {
            let scope = parse_scope(args)?;
            let section_id = SectionId(req_id(args, "section_id")?);
            apply(
                ws,
                Action::ResetItemOrder {
                    scope: scope.clone(),
                    section_id: section_id.clone(),
                },
            )
            .map_err(|e| e.to_string())?;
            persist_scope(ws, store, &scope)?;
            Ok(describe_section_items(ws, &scope, &section_id))
        }

        "show_items" => {
            let scope = parse_scope(args)?;
            let item_ids = req_id_array(args, "item_ids")?;
            let first_sec = item_ids
                .first()
                .and_then(|id| find_item_section(&ws.master, id));
            apply(
                ws,
                Action::ShowItems {
                    scope: scope.clone(),
                    item_ids,
                },
            )
            .map_err(|e| e.to_string())?;
            persist_scope(ws, store, &scope)?;
            Ok(first_sec
                .map(|s| describe_section_items(ws, &scope, &s))
                .unwrap_or_else(|| json!({ "ok": true })))
        }

        "hide_items" => {
            let scope = parse_scope(args)?;
            let item_ids = req_id_array(args, "item_ids")?;
            let first_sec = item_ids
                .first()
                .and_then(|id| find_item_section(&ws.master, id));
            apply(
                ws,
                Action::HideItems {
                    scope: scope.clone(),
                    item_ids,
                },
            )
            .map_err(|e| e.to_string())?;
            persist_scope(ws, store, &scope)?;
            Ok(first_sec
                .map(|s| describe_section_items(ws, &scope, &s))
                .unwrap_or_else(|| json!({ "ok": true })))
        }

        "set_letter" => {
            let (pulse, handle) = req_job_key(args)?;
            let job = ws
                .jobs
                .get_mut(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| format!("job not found: {pulse}/{handle}"))?;
            if let Some(body) = opt_str(args, "body") {
                job.letter.body = body;
            }
            if let Some(signoff) = opt_str(args, "signoff") {
                job.letter.signoff = Some(signoff);
            }
            if let Some(show_re) = args.get("show_re_line").and_then(Value::as_bool) {
                job.letter.show_re_line = Some(show_re);
            }
            job.touch();
            store.save_job(&pulse, job).map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true, "revision": job.revision }))
        }

        "patch_letter" => {
            let (pulse, handle) = req_job_key(args)?;
            let search = req_str(args, "search")?;
            let replace = req_str(args, "replace")?;
            let job = ws
                .jobs
                .get_mut(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| format!("job not found: {pulse}/{handle}"))?;
            let before_chars = job.letter.body.chars().count();
            let next = patch_unique_text(&job.letter.body, &search, &replace)?;
            let after_chars = next.chars().count();
            job.letter.body = next;
            job.touch();
            store.save_job(&pulse, job).map_err(|e| e.to_string())?;
            Ok(json!({
                "ok": true,
                "revision": job.revision,
                "before_chars": before_chars,
                "after_chars": after_chars,
            }))
        }

        "get_additional" => {
            let (pulse, handle) = req_job_key(args)?;
            let job = ws
                .jobs
                .get(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| format!("job not found: {pulse}/{handle}"))?;
            let eff = resolve_additional(&ws.master, ws.pulses.get(&pulse), job, Utc::now());
            Ok(json!({
                "heading": job.additional.heading,
                "body": job.additional.body,
                "accent": eff.style.accent.value,
                "accent_source": eff.style.accent.source,
                "font": eff.style.font.value,
                "font_source": eff.style.font.source,
            }))
        }

        "set_additional" => {
            let (pulse, handle) = req_job_key(args)?;
            let heading = opt_str(args, "heading");
            let body = opt_str(args, "body");
            apply(
                ws,
                Action::SetAdditional {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                    heading,
                    body,
                },
            )
            .map_err(|e| e.to_string())?;
            let job = &ws.jobs[&(pulse.clone(), handle.clone())];
            store.save_job(&pulse, job).map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true, "revision": job.revision }))
        }

        "patch_additional" => {
            let (pulse, handle) = req_job_key(args)?;
            let search = req_str(args, "search")?;
            let replace = req_str(args, "replace")?;
            let job = ws
                .jobs
                .get_mut(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| format!("job not found: {pulse}/{handle}"))?;
            let before_chars = job.additional.body.chars().count();
            let next = patch_unique_text(&job.additional.body, &search, &replace)?;
            let after_chars = next.chars().count();
            job.additional.body = next;
            job.touch();
            store.save_job(&pulse, job).map_err(|e| e.to_string())?;
            Ok(json!({
                "ok": true,
                "revision": job.revision,
                "before_chars": before_chars,
                "after_chars": after_chars,
            }))
        }

        "finalise_job" => {
            let (pulse, handle) = req_job_key(args)?;
            let label = opt_str(args, "label");
            let now = Utc::now();
            let job_ref = ws
                .jobs
                .get(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| format!("job not found: {pulse}/{handle}"))?;
            let eff_resume = resolve_resume(&ws.master, ws.pulses.get(&pulse), Some(job_ref));
            let eff_letter = resolve_letter(&ws.master, ws.pulses.get(&pulse), job_ref, now);
            let (_, resume_template, _) =
                engine.resolve_template(TemplateKind::Resume, &eff_resume.style.template.value);
            let (_, letter_template, _) =
                engine.resolve_template(TemplateKind::Letter, &eff_letter.style.template.value);

            let out = apply(
                ws,
                Action::FinaliseJob {
                    pulse: pulse.clone(),
                    handle: handle.clone(),
                    label,
                    resume_template,
                    letter_template,
                    now,
                },
            )
            .map_err(|e| e.to_string())?;
            store
                .save_job(&pulse, &ws.jobs[&(pulse.clone(), handle.clone())])
                .map_err(|e| e.to_string())?;
            Ok(json!({ "snapshot_id": out.snapshot_id }))
        }

        "list_snapshots" => {
            let (pulse, handle) = req_job_key(args)?;
            let job = ws
                .jobs
                .get(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| format!("job not found: {pulse}/{handle}"))?;
            let list: Vec<Value> = job
                .snapshots
                .iter()
                .map(|s| {
                    json!({
                        "id": s.id,
                        "created_at": s.created_at,
                        "label": s.label,
                    })
                })
                .collect();
            Ok(json!({ "snapshots": list }))
        }

        "list_notes" => {
            let notes: Vec<Value> = ws
                .notes
                .values()
                .map(|n| json!({ "id": n.id, "title": n.title, "updated_at": n.updated_at }))
                .collect();
            Ok(json!({ "notes": notes }))
        }

        "set_note" => {
            let id = req_id(args, "id")?;
            let title = req_str(args, "title")?;
            let body = req_str(args, "body")?;
            let note = Note {
                id: id.clone(),
                title,
                body,
                updated_at: Utc::now(),
            };
            store.save_note(&note).map_err(|e| e.to_string())?;
            ws.notes.insert(id.clone(), note);
            Ok(json!({ "ok": true, "id": id }))
        }

        "list_templates" => {
            let mut templates = list_builtin_templates(TemplateKind::Resume);
            templates.extend(list_builtin_templates(TemplateKind::Letter));
            if let Some(tstore) = user_templates {
                if let Ok(user) = tstore.list() {
                    templates.extend(user);
                }
            }
            Ok(json!({ "templates": templates }))
        }

        "validate_field" => {
            let text = req_str(args, "text")?;
            let diags = RenderEngine::validate_field(&text);
            let errors: Vec<Value> = diags
                .into_iter()
                .map(|d| json!({ "message": d.message, "line": d.line, "hints": d.hints }))
                .collect();
            Ok(json!({ "valid": errors.is_empty(), "errors": errors }))
        }

        "export_pdf" => {
            let (pulse, handle) = req_job_key(args)?;
            let kind = req_str(args, "kind")?;
            let job = ws
                .jobs
                .get(&(pulse.clone(), handle.clone()))
                .ok_or_else(|| format!("job not found: {pulse}/{handle}"))?;
            let compiled = match kind.as_str() {
                "resume" => {
                    let eff = resolve_resume(&ws.master, ws.pulses.get(&pulse), Some(job));
                    engine.compile_resume(&eff, None).map_err(|e| e.to_string())?
                }
                "letter" => {
                    let eff = resolve_letter(&ws.master, ws.pulses.get(&pulse), job, Utc::now());
                    engine.compile_letter(&eff, None).map_err(|e| e.to_string())?
                }
                "additional" => {
                    let eff = resolve_additional(&ws.master, ws.pulses.get(&pulse), job, Utc::now());
                    engine.compile_additional(&eff, None).map_err(|e| e.to_string())?
                }
                other => return Err(format!("invalid kind '{other}'; expected 'resume', 'letter', or 'additional'")),
            };

            let out_name = match kind.as_str() {
                "resume" => "resume.pdf",
                "letter" => "cover-letter.pdf",
                _ => "additional-materials.pdf",
            };
            let out_path = store.job_dir(&pulse, &handle).join(out_name);
            resume_tailor_store::atomic::write_atomic(&out_path, &compiled.bytes)
                .map_err(|e| e.to_string())?;
            let field_errors: Vec<Value> = compiled
                .field_errors
                .iter()
                .map(|fe| {
                    json!({
                        "item_id": fe.item_id,
                        "field": fe.field,
                        "message": fe.diagnostic.message,
                        "line": fe.diagnostic.line,
                    })
                })
                .collect();
            Ok(json!({
                "path": out_path,
                "page_count": compiled.page_count,
                "field_errors": field_errors,
                "warnings": compiled.warnings,
            }))
        }

        "render_preview" => {
            let kind = opt_str(args, "kind").unwrap_or_else(|| "resume".to_string());
            let scope = if args.get("scope").is_some() {
                parse_scope(args)?
            } else if let (Some(pulse), Some(handle)) =
                (opt_str(args, "pulse"), opt_str(args, "handle"))
            {
                Scope::Job { pulse, handle }
            } else {
                Scope::Master
            };

            let dpi = args
                .get("dpi")
                .and_then(Value::as_f64)
                .unwrap_or(144.0)
                .clamp(72.0, 216.0) as f32;
            let pixel_per_pt = dpi / 72.0;

            let preview = match kind.as_str() {
                "resume" => {
                    let eff = match &scope {
                        Scope::Master => resolve_resume(&ws.master, None, None),
                        Scope::Pulse { pulse } => {
                            let p = ws
                                .pulses
                                .get(pulse)
                                .ok_or_else(|| format!("pulse not found: {pulse}"))?;
                            resolve_resume(&ws.master, Some(p), None)
                        }
                        Scope::Job { pulse, handle } => {
                            let job = ws
                                .jobs
                                .get(&(pulse.clone(), handle.clone()))
                                .ok_or_else(|| format!("job not found: {pulse}/{handle}"))?;
                            resolve_resume(&ws.master, ws.pulses.get(pulse), Some(job))
                        }
                    };
                    engine
                        .render_resume_preview(&eff, None, pixel_per_pt)
                        .map_err(|e| e.to_string())?
                }
                "letter" => {
                    let (pulse, handle) = match &scope {
                        Scope::Job { pulse, handle } => (pulse.clone(), handle.clone()),
                        _ => {
                            return Err(
                                "cover letter preview requires a job scope ({kind:'job', pulse, handle})"
                                    .into(),
                            )
                        }
                    };
                    let job = ws
                        .jobs
                        .get(&(pulse.clone(), handle.clone()))
                        .ok_or_else(|| format!("job not found: {pulse}/{handle}"))?;
                    let eff = resolve_letter(&ws.master, ws.pulses.get(&pulse), job, Utc::now());
                    engine
                        .render_letter_preview(&eff, None, pixel_per_pt)
                        .map_err(|e| e.to_string())?
                }
                "additional" => {
                    let (pulse, handle) = match &scope {
                        Scope::Job { pulse, handle } => (pulse.clone(), handle.clone()),
                        _ => {
                            return Err(
                                "additional materials preview requires a job scope ({kind:'job', pulse, handle})"
                                    .into(),
                            )
                        }
                    };
                    let job = ws
                        .jobs
                        .get(&(pulse.clone(), handle.clone()))
                        .ok_or_else(|| format!("job not found: {pulse}/{handle}"))?;
                    let eff = resolve_additional(&ws.master, ws.pulses.get(&pulse), job, Utc::now());
                    engine
                        .render_additional_preview(&eff, None, pixel_per_pt)
                        .map_err(|e| e.to_string())?
                }
                other => {
                    return Err(format!(
                        "invalid kind '{other}'; expected 'resume', 'letter', or 'additional'"
                    ))
                }
            };

            let page_count = preview.pages.len();
            let requested_page = args.get("page").and_then(Value::as_u64).map(|p| p as usize);
            let page_indices: Vec<usize> = match requested_page {
                Some(p) => {
                    if p == 0 || p > page_count {
                        return Err(format!(
                            "page {p} out of range (document has {page_count} page(s))"
                        ));
                    }
                    vec![p - 1]
                }
                None => (0..page_count.min(4)).collect(),
            };

            let mut images = Vec::with_capacity(page_indices.len());
            let mut dimensions = Vec::with_capacity(page_indices.len());
            let mut rendered_pages = Vec::with_capacity(page_indices.len());
            for idx in page_indices {
                let page = &preview.pages[idx];
                let img = RgbaImage::from_raw(page.width, page.height, page.rgba.clone())
                    .ok_or_else(|| "failed to construct RGBA image buffer".to_string())?;
                let mut png_bytes = Vec::new();
                img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
                    .map_err(|e| format!("failed to encode PNG: {e}"))?;
                let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
                images.push(json!({
                    "mime_type": "image/png",
                    "data": b64,
                }));
                dimensions.push(json!({
                    "page": idx + 1,
                    "width": page.width,
                    "height": page.height,
                }));
                rendered_pages.push(idx + 1);
            }

            let field_errors: Vec<Value> = preview
                .field_errors
                .iter()
                .map(|fe| {
                    json!({
                        "item_id": fe.item_id,
                        "field": fe.field,
                        "message": fe.diagnostic.message,
                        "line": fe.diagnostic.line,
                    })
                })
                .collect();

            Ok(json!({
                "kind": kind,
                "page_count": page_count,
                "rendered_pages": rendered_pages,
                "dpi": dpi,
                "dimensions": dimensions,
                "field_errors": field_errors,
                "warnings": preview.warnings,
                "_mcp_images": images,
            }))
        }

        "list_manuals" => {
            let items: Vec<Value> = manuals()
                .iter()
                .map(|m| {
                    json!({
                        "name": m.name,
                        "description": m.description,
                        "chars": m.chars,
                    })
                })
                .collect();
            Ok(json!({ "manuals": items }))
        }

        "read_manual" => {
            let name = args
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if name.is_empty() {
                return Err(format!(
                    "Manual name is required. Available: {}.",
                    available_manual_names()
                ));
            }
            let Some(manual) = get_manual(name) else {
                return Err(format!(
                    "Unknown manual \"{name}\". Available: {}.",
                    available_manual_names()
                ));
            };
            Ok(json!({
                "name": manual.name,
                "description": manual.description,
                "chars": manual.chars,
                "body": manual.body,
            }))
        }

        other => Err(format!("unknown tool: {other}")),
    }
}

fn persist_scope(ws: &Workspace, store: &WorkspaceStore, scope: &Scope) -> Result<(), String> {
    match scope {
        Scope::Master => store.save_master(&ws.master).map_err(|e| e.to_string()),
        Scope::Pulse { pulse } => store.save_pulse(&ws.pulses[pulse]).map_err(|e| e.to_string()),
        Scope::Job { pulse, handle } => store
            .save_job(pulse, &ws.jobs[&(pulse.clone(), handle.clone())])
            .map_err(|e| e.to_string()),
    }
}

fn describe_sections(ws: &Workspace, scope: &Scope) -> Value {
    let (p, j) = scope_refs(ws, scope);
    let eff = resolve_resume(&ws.master, p, j);
    let sections: Vec<Value> = eff
        .sections
        .iter()
        .enumerate()
        .map(|(idx, s)| {
            json!({
                "position": idx + 1,
                "id": s.id,
                "title": s.title.value,
                "visible": s.visible.value,
                "direction": match s.direction.value {
                    Flow::Col => "col",
                    Flow::Row => "row",
                },
            })
        })
        .collect();
    json!({ "sections": sections })
}

fn describe_section_items(ws: &Workspace, scope: &Scope, section_id: &SectionId) -> Value {
    let (p, j) = scope_refs(ws, scope);
    let eff = resolve_resume(&ws.master, p, j);
    let items: Vec<Value> = eff
        .sections
        .iter()
        .find(|s| &s.id == section_id)
        .map(|s| {
            s.items
                .iter()
                .enumerate()
                .map(|(idx, it)| {
                    let label = it
                        .fields
                        .get("role")
                        .or_else(|| it.fields.get("name"))
                        .or_else(|| it.fields.get("school"))
                        .or_else(|| it.fields.get("category"))
                        .or_else(|| it.fields.get("heading"))
                        .map(|a| a.value.as_str())
                        .unwrap_or("");
                    json!({
                        "position": idx + 1,
                        "id": it.id,
                        "label": label,
                        "visible": it.visible,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({ "section": section_id, "items": items })
}

fn scope_refs<'a>(ws: &'a Workspace, scope: &Scope) -> (Option<&'a Pulse>, Option<&'a Job>) {
    match scope {
        Scope::Master => (None, None),
        Scope::Pulse { pulse } => (ws.pulses.get(pulse), None),
        Scope::Job { pulse, handle } => (
            ws.pulses.get(pulse),
            ws.jobs.get(&(pulse.clone(), handle.clone())),
        ),
    }
}

fn all_master_item_ids(master: &Master) -> HashSet<String> {
    let mut set = HashSet::new();
    for x in &master.experience {
        set.insert(x.id.clone());
    }
    for x in &master.projects {
        set.insert(x.id.clone());
    }
    for x in &master.education {
        set.insert(x.id.clone());
    }
    for x in &master.skills {
        set.insert(x.id.clone());
    }
    for cs in &master.custom_sections {
        for x in &cs.items {
            set.insert(x.id.clone());
        }
    }
    set
}

/// Exact search-and-replace requiring a unique match. Rejects empty search strings,
/// zero matches, or multiple matches without modifying the caller's text.
fn patch_unique_text(body: &str, search: &str, replace: &str) -> Result<String, String> {
    if search.is_empty() {
        return Err("patch rejected: 'search' must not be empty".to_string());
    }
    let matches = body.matches(search).count();
    match matches {
        0 => Err("patch rejected: search text not found (0 matches)".to_string()),
        1 => Ok(body.replacen(search, replace, 1)),
        n => Err(format!(
            "patch rejected: search text matched {n} times; provide more context to make it unique"
        )),
    }
}

fn req_str(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .ok_or_else(|| format!("missing string argument '{key}'"))
}

fn req_id(args: &Value, key: &str) -> Result<String, String> {
    Ok(decode_id(&req_str(args, key)?))
}

fn opt_str(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(Value::as_str).map(ToString::to_string)
}

fn req_job_key(args: &Value) -> Result<(String, String), String> {
    Ok((req_str(args, "pulse")?, req_str(args, "handle")?))
}

fn req_str_array(args: &Value, key: &str) -> Result<Vec<String>, String> {
    let arr = args
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("missing array argument '{key}'"))?;
    arr.iter()
        .map(|v| {
            v.as_str()
                .map(ToString::to_string)
                .ok_or_else(|| format!("all elements of '{key}' must be strings"))
        })
        .collect()
}

fn req_id_array(args: &Value, key: &str) -> Result<Vec<String>, String> {
    Ok(req_str_array(args, key)?
        .into_iter()
        .map(|s| decode_id(&s))
        .collect())
}

fn parse_scope(args: &Value) -> Result<Scope, String> {
    let scope_val = args.get("scope").ok_or("missing 'scope'")?;
    serde_json::from_value(scope_val.clone()).map_err(|e| format!("invalid scope: {e}"))
}

fn parse_position_str(args: &Value) -> Result<MovePosition<String>, String> {
    let pos = args.get("position").ok_or("missing 'position'")?;
    parse_position_value(pos)
}

fn parse_position_value(pos: &Value) -> Result<MovePosition<String>, String> {
    if let Some(raw) = pos.as_str() {
        let s = raw.trim();
        if s == "top" {
            return Ok(MovePosition::Top);
        }
        if s == "bottom" {
            return Ok(MovePosition::Bottom);
        }
        if let Some(id) = s.strip_prefix("before:") {
            let id = id.trim();
            if !id.is_empty() {
                return Ok(MovePosition::Before(decode_id(id)));
            }
        }
        if let Some(id) = s.strip_prefix("after:") {
            let id = id.trim();
            if !id.is_empty() {
                return Ok(MovePosition::After(decode_id(id)));
            }
        }
        // Some MCP clients stringify object arguments (e.g. "{\"before\":\"experience\"}").
        if s.starts_with('{') {
            if let Ok(parsed) = serde_json::from_str::<Value>(s) {
                if parsed.is_object() {
                    return parse_position_value(&parsed);
                }
            }
        }
        return Err(format!(
            "invalid position '{raw}' (expected 'top', 'bottom', 'before:<id>', or 'after:<id>')"
        ));
    }
    if let Some(b) = pos.get("before").and_then(Value::as_str) {
        let b = b.trim();
        if !b.is_empty() {
            return Ok(MovePosition::Before(decode_id(b)));
        }
    }
    if let Some(a) = pos.get("after").and_then(Value::as_str) {
        let a = a.trim();
        if !a.is_empty() {
            return Ok(MovePosition::After(decode_id(a)));
        }
    }
    Err("position must be 'top', 'bottom', 'before:<id>', 'after:<id>', {before: id}, or {after: id}".into())
}

fn parse_position_sec(args: &Value) -> Result<MovePosition<SectionId>, String> {
    let p = parse_position_str(args)?;
    Ok(match p {
        MovePosition::Top => MovePosition::Top,
        MovePosition::Bottom => MovePosition::Bottom,
        MovePosition::Before(s) => MovePosition::Before(SectionId(s)),
        MovePosition::After(s) => MovePosition::After(SectionId(s)),
    })
}

#[allow(dead_code)]
fn _parse_uuid(s: &str) -> Result<Uuid, String> {
    Uuid::parse_str(s).map_err(|e| format!("invalid UUID: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_workspace() -> (tempfile::TempDir, WorkspaceStore, RenderEngine, Workspace) {
        let dir = tempfile::TempDir::new().unwrap();
        let store = WorkspaceStore::new(dir.path());
        let (_, mut ws) = store.init().unwrap();
        apply(
            &mut ws,
            Action::CreatePulse {
                name: "Cycle 1".into(),
            },
        )
        .unwrap();
        apply(
            &mut ws,
            Action::CreateJob {
                pulse: "Cycle 1".into(),
                handle: "acme".into(),
                posting: Posting::default(),
            },
        )
        .unwrap();
        let engine = RenderEngine::new(None);
        (dir, store, engine, ws)
    }

    #[test]
    fn patch_unique_text_replaces_once_and_rejects_ambiguous_or_missing() {
        assert_eq!(
            patch_unique_text("alpha beta gamma", "beta", "BETA").unwrap(),
            "alpha BETA gamma"
        );
        // Empty replacement deletes the matched snippet.
        assert_eq!(
            patch_unique_text("alpha beta gamma", " beta", "").unwrap(),
            "alpha gamma"
        );
        assert!(patch_unique_text("alpha beta", "", "x").is_err());
        assert!(patch_unique_text("alpha beta", "missing", "x").is_err());
        let multi = patch_unique_text("foo bar foo", "foo", "baz").unwrap_err();
        assert!(multi.contains("matched 2 times"), "unexpected error: {multi}");
    }

    #[test]
    fn patch_additional_and_patch_letter_reject_without_mutating() {
        let (_dir, store, engine, mut ws) = test_workspace();
        let key = ("Cycle 1".to_string(), "acme".to_string());
        ws.jobs.get_mut(&key).unwrap().additional.body =
            "= Portfolio\nBuilt with Rust.\nShipped with Rust.".into();
        ws.jobs.get_mut(&key).unwrap().letter.body =
            "I built fast tools in Rust.\nThank you for your time.".into();
        store.save_job("Cycle 1", &ws.jobs[&key]).unwrap();

        // Ambiguous search on additional.typ must fail and leave body untouched.
        let rev_before = ws.jobs[&key].revision;
        let err = dispatch_tool(
            &mut ws,
            &store,
            &engine,
            None,
            "patch_additional",
            &json!({
                "pulse": "Cycle 1",
                "handle": "acme",
                "search": "with Rust",
                "replace": "in Rust",
            }),
        )
        .unwrap_err();
        assert!(err.contains("2 times"));
        assert_eq!(ws.jobs[&key].revision, rev_before);
        assert!(ws.jobs[&key].additional.body.contains("Built with Rust."));

        // Narrowed unique search succeeds and persists to additional.typ.
        let ok = dispatch_tool(
            &mut ws,
            &store,
            &engine,
            None,
            "patch_additional",
            &json!({
                "pulse": "Cycle 1",
                "handle": "acme",
                "search": "Built with Rust.",
                "replace": "Built with Rust and Typst.",
            }),
        )
        .unwrap();
        assert_eq!(ok["ok"], true);
        let on_disk = std::fs::read_to_string(store.job_dir("Cycle 1", "acme").join("additional.typ"))
            .unwrap();
        assert_eq!(
            on_disk,
            "= Portfolio\nBuilt with Rust and Typst.\nShipped with Rust."
        );

        // Missing search on letter.md fails without mutating.
        let letter_rev = ws.jobs[&key].revision;
        assert!(dispatch_tool(
            &mut ws,
            &store,
            &engine,
            None,
            "patch_letter",
            &json!({
                "pulse": "Cycle 1",
                "handle": "acme",
                "search": "nonexistent phrase",
                "replace": "x",
            }),
        )
        .is_err());
        assert_eq!(ws.jobs[&key].revision, letter_rev);

        // Unique search on letter.md succeeds and persists.
        let ok_l = dispatch_tool(
            &mut ws,
            &store,
            &engine,
            None,
            "patch_letter",
            &json!({
                "pulse": "Cycle 1",
                "handle": "acme",
                "search": "fast tools in Rust",
                "replace": "reliable desktop tools in Rust",
            }),
        )
        .unwrap();
        assert_eq!(ok_l["ok"], true);
        let letter_disk =
            std::fs::read_to_string(store.job_dir("Cycle 1", "acme").join("letter.md")).unwrap();
        assert!(letter_disk.contains("reliable desktop tools in Rust"));
    }
}
