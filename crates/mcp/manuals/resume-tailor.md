---
name: resume-tailor-system
description: How Resume Tailor works (Master -> Pulse -> Job inheritance, copy-on-write overrides, MCP tools, Markdown-to-Typst rendering, JD, cover letters, notes, snapshots, preview/export). Read whenever the user asks how the software works, why an edit behaved a certain way ("where did my edit go?", "what changed?", "how do pulses work?"), or what the MCP tools can and cannot change.
---

# Resume Tailor System

Resume Tailor is a local desktop application (Rust + GPUI + Typst) with an MCP server (stdio and Streamable HTTP) bridged to the running GUI. It stores **one Master resume** plus **Pulses** (application batches/cycles) and **Jobs** inside a plain-file workspace. Each job is a sparse _override layer_ over its Pulse and the Master — never a detached copy.

## Related manuals

Mechanics live here; for the writing and coaching craft, read the manual that owns it:

- `cover-letter-writer` — drafting or improving any cover letter.
- `skill-brainstorm` — thin resume or blank section: excavate real history before drafting.
- `resume-answer-sheet` — student/new-grad resumes, or archive-style, unquantified, one-size-fits-all drafts.
- `humanizer` — prose that sounds AI-generated; run it over drafts before saving them.

## Core 3-layer model: Master -> Pulse -> Job

1. **Master (`master.toml`)** holds canonical content and defaults:
   - Contact details (name, email, phone, location, website, LinkedIn, up to 4 custom contact fields).
   - Default resume headline (`default_title`) and summary (`default_summary`).
   - Canonical items across built-in sections (`experience`, `projects`, `education`, `skills`) and any user-created `custom_sections`.
   - Default resume `layout` (template, accent, font, 1/2 columns, density, Letter/A4 paper, section order, section settings, item order, and `hidden` defaults) and `letter_defaults` (template, accent, font, density, paper, signoff, `show_re_line`).
2. **Pulse** (e.g. `"Cycle 2"`) is an application batch/campaign. It holds sparse `layout` and `letter_style` overrides shared by every job in that pulse.
3. **Job**, addressed by `{pulse, handle}`, holds per-application tailoring only:
   - Posting metadata (`company`, `role`, `board`, `posting_id`, `url`, `recipient`, `jd_source`) and `jd.md`.
   - Tailored `title`, `summary`, and optional `credential_line` override.
   - Per-item field overrides (copy-on-write), sparse `layout` overrides (order, visibility, section settings, visual style), cover `letter` body/signoff/`show_re_line`, `additional` materials (customizable heading + raw Typst body in `additional.typ`), and immutable History `snapshots`.

## Copy-on-write overrides & inheritance

- **Job scope (`{kind: "job", pulse, handle}`):** `set_item_field` writes a per-job override for that item+field. Master and other jobs are untouched. If you write a value equal to Master's current wording, the redundant override is dropped automatically.
- **Master scope (`{kind: "master"}`):** `set_item_field` edits shared wording directly for every job that does not carry an override for that field. Pass `dry_run: true` first when you want an impact report of which jobs inherit vs. override the field.
- **Reverting & promoting:** `reset_item_field` reverts one field (or all fields of an item) back to Master ("Use master"). `promote_override_to_master` copies a job's override into Master (also supports `dry_run: true`) and drops the now-redundant job override.
- **Readable IDs:** Outbound canonical UUIDs are encoded into bijective human-readable phrases (`uuid-readable-rs`) so you never have to transcribe raw hex UUIDs; pass them back as received and the server decodes them automatically.

## Ordering & visibility (kept separate)

- **Visibility** (`show_items` / `hide_items`) and **ordering** (`move_item`, `move_section`, `set_item_order`, `reset_item_order`) are independent operations.
- `set_item_order` sets a priority prefix; omitted item IDs are **never** hidden — they follow in inherited order.
- `move_item` and `move_section` accept `"top"`, `"bottom"`, `"before:<id>"`, or `"after:<id>"`.
- `add_item` creates a new item in Master (`experience`, `projects`, `education`, or `skills`). Pass `hidden_by_default: true` for niche/one-off items so they stay hidden everywhere until explicitly enabled on a job with `show_items`.
- `set_section_settings` configures a section's `direction` (`"col"` 1-column stack or `"row"` 2-column grid), `visible`, or custom heading `title` / `reset_title` at `master`, `pulse`, or `job` scope.
- `set_layout_style` configures page-level `columns` (`"1"` or `"2"`), `template` (`compact`, `classic`, `modern`, `minimal`, or a custom template from `list_templates`), `accent` hex color, `font` (`sans`, `serif`, `mono`, or a font family), `reset_font`, `density` (`0.55`–`1.5`), and `paper` (`letter` or `a4`) at `master`, `pulse`, or `job` scope.
- **Space-saving tip:** When tightening a resume onto one page, setting `font: "serif"` and using `direction: "row"` (2-column) on compact sections like `education` or `skills` can save noticeable vertical space before cutting content.

## Rich fields: Markdown -> Typst (and raw Typst for Additional Materials)

Rich-text fields (`summary`, `bullets`, `details`, `items`, custom `body`, and cover letter `body`) use standard **Markdown**, parsed to an AST and rendered safely to Typst:

- `**bold**`, `*italic*` / `_italic_`, `~~strikethrough~~`, `[label](https://example.com)`, `` `inline code` ``, and `- bullet` lists (including nested lists).
- Characters that are special in Typst (`~`, `$100k`, `C#`, `@handle`, `Vec<T>`) are escaped automatically. Single `~` (e.g. `~82%`) renders literally.
- Call `validate_field(text)` to dry-run render any rich field and inspect diagnostics before writing.

**Additional Materials (`additional.typ`)** is an exception: its body is **raw Typst markup** compiled directly inside the plain template shell (so `= Headings`, `#table(...)`, `#grid(...)`, `#link(...)`, etc. work natively). It inherits its **accent color**, density, and paper size from the job's effective resume style, and its **font** from the job's effective cover letter style.

## MCP tool summary

- **Workspace & discovery:** `list_pulses`, `list_jobs`, `get_master`, `get_effective_resume`, `get_jd`, `list_templates`, `list_manuals`, `read_manual`.
- **Creating & JD:** `create_pulse`, `create_job`, `set_jd`.
- **Contact:** `set_contact` edits the Master contact header (`full_name`, `email`, `phone`, `location`, `website`, `linkedin`, and up to 4 `custom_fields`). Omitted fields stay as they are, an empty string clears a field, and `custom_fields` replaces the whole list (`[]` clears it). Contact is shared by every resume and cover letter, with no per-job overrides.
- **Resume content:** `set_resume_header`, `set_item_field`, `reset_item_field`, `promote_override_to_master`, `add_item`.
- **Order, visibility & layout:** `move_item`, `move_section`, `set_item_order`, `reset_item_order`, `show_items`, `hide_items`, `set_section_settings`, `set_layout_style`.
- **Cover letter:** `set_letter` (updates Markdown `body` and optional `signoff` / `show_re_line`) and `patch_letter` (exact search-and-replace on `letter.md`; rejects empty search, 0 matches, or multiple matches). Sender contact renders live from Master; recipient, posting metadata, and optional `credential_line` live on the job.
- **Additional materials (`additional.typ`):** `get_additional` (reads `heading`, raw Typst `body`, and inherited `accent`/`font` with sources), `set_additional` (updates customizable `heading` and/or raw Typst `body` for portfolios or extra JD requirements), and `patch_additional` (exact search-and-replace on `additional.typ`; rejects empty search, 0 matches, or multiple matches so you narrow the context instead of guessing).
- **Notes (`notes/*.md`):** `list_notes`, `set_note` — shared workspace notebook for project background, metrics, and interview stories; never exported to PDF. Check notes before asking the user to repeat background.
- **Verification, export & history:** `validate_field`, `render_preview` (returns PNG page images to visually inspect layout, wraps, and page breaks), `export_pdf` (compiles and writes the resume, cover letter, or additional materials PDF to the job folder, returning `path`, `page_count`, and diagnostics), `finalise_job` (saves an immutable snapshot of resolved resume, letter, and template provenance), `list_snapshots`.
- **GUI-only actions:** Deleting items or custom sections, importing a JD from PDF in the UI, and managing custom template files are done in the desktop app UI. Tell the user which panel to use rather than claiming you performed a UI click.

## Job description (JD)

- Each job can store a JD in `jd.md`, either imported/pasted in the GUI or written via `set_jd`.
- If a job has no JD (`get_jd` is empty), say so and ask the user for the posting before tailoring — never tailor against an imagined posting.

## Preview, export & snapshots

- Use `render_preview` (for `master` or a `{pulse, handle}` job, `kind: "resume"`, `"letter"`, or `"additional"`) to inspect visual balance, line wraps, and page count before finishing.
- Use `export_pdf(pulse, handle, kind)` (`"resume"`, `"letter"`, or `"additional"`) to produce the final PDF and check `page_count` and any field diagnostics.
- Use `finalise_job(pulse, handle, label?)` once the user is ready to lock a milestone snapshot into the job's History panel.

## Answering "why did X happen?"

- **"My edit changed every job"** -> Edited at `master` scope (or promoted to Master), affecting every job without a local override for that field.
- **"My edit only changed this job"** -> Saved as a copy-on-write job override; revert with `reset_item_field` or promote with `promote_override_to_master`.
- **"An item disappeared"** -> Hidden via `hide_items` / `hidden_by_default`, or deleted from Master in the GUI. Check `get_effective_resume` to see hidden items and their source.
- **"Cover letter header is wrong"** -> Sender contact comes live from Master `contact` (edit it with `set_contact`); recipient and posting info come from the job's posting metadata.
- **"MCP tool says GUI is not running"** -> Headless MCP mode is intentionally unsupported so the user always sees live edits in the app; open the Resume Tailor desktop app first.

## What not to do

- Don't invent facts, metrics, dates, or skills — ask the user or check `list_notes`.
- Don't claim you clicked, dragged, or opened UI — act through MCP tools and guide the user for GUI-only steps.
- Don't restate this manual verbatim; use it to give concise, accurate answers.
