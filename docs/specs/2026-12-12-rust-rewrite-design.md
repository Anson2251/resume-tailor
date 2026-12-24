# Resume Tailor rewrite: domain model and architecture

Status: approved (v1). Ready for implementation.
Scope: a full rewrite in Rust. Typst + PDFium for rendering, GPUI (`gpui` + `gpui-kit`) for the IDE-style workbench, a `resume-tailor mcp` stdio bridge communicating with the running GUI process, and a file-based workspace.

## 1. Goals and non-goals

Goals
- Pagination in the preview is identical to the exported PDF (one compile, two outputs).
- A domain model that survives change: sparse, layered, versioned, and tested with fixtures.
- Workspace = a directory the user opens (the IDE "work dir" model). Plain text on disk.
- Agent support moves out of the app. Tools are exposed as an MCP server over stdio.
- Lighter app: no Electron/Chromium, no WASM bundle, no provider or key management.

Non-goals (v1)
- In-app chat, background agent runs, provider settings, streaming UI.
- Headless MCP mode (intentionally unsupported — the GUI must be running so the user always sees what the agent is doing).
- Web demo.
- Template asset bundles (images, fonts inside a template). Single-file templates only.

## 2. Architecture

```
core crate (no UI, no I/O policy)
  model · resolve · actions · schema/migrations · validation
store crate     workspace files, atomic write, revision, external-edit file watch
render crate    ResumeView/LetterView -> Typst -> PDF bytes -> PDFium (preview pages) | disk PDF
ipc / mcp       local IPC server inside GUI; `resume-tailor mcp` thin stdio bridge (rmcp)
app (GPUI)      single-owner main process (gpui + gpui-kit dock workbench)
```

- The running GUI process is the **single owner** of workspace state in memory and on disk. Both UI interactions and `resume-tailor mcp` calls go through the same `apply(Action)` path and `resolve` inside the main process. The agent cannot do anything a user cannot, and vice versa.
- The core is synchronous and pure where possible: `resolve(master, pulse, job) -> Effective` and `apply(state, action) -> Result<(state, Effects)>`.
- Rendering runs on a worker with a timeout and cancellation. Typst compiles directly to PDF bytes, and **PDFium** renders those bytes to preview page bitmaps (the same viewer component can also display attached posting PDFs and snapshot PDFs). Edits are debounced; stale compiles are dropped; the last good preview stays on screen while a compile error is shown.

## 3. Workspace layout

The workspace is a directory opened like an IDE folder. Fixed depth: workspace, pulse, job.

```
COOP/                          workspace
  resume-tailor.toml           schema_version, defaults, filename templates
  master.toml                  master content + default layout + default letter style
  notes/                       shared workspace notes (*.md, never exported to PDF)
  <pulse>/                     e.g. "Cycle 2", or any user-chosen code
    pulse.toml                 optional: layout and letter style patch shared by the pulse's jobs
    <job>/                     handle, unique within the pulse
      job.toml                 metadata + posting + layout patch + overrides + tailoring
      jd.md                    job description text
      letter.typ               cover letter body (Typst markup)
      snapshots/               immutable finalised snapshots (resolved resume + letter, section 7.2)
      attachments/             anything else
      resume.pdf               generated output (configurable names)
      cover-letter.pdf
```

Rules
- Pulse name and job handle are free-form, user-chosen. The tool never parses meaning out of them (a posting number like `496258` is a fine handle, so is `falcon-swe`).
- A job handle must be unique within its pulse; the filesystem enforces it.
- Jobs and pulses are discovered by presence of `job.toml` / `pulse.toml`. A folder without `job.toml` is just a folder. "Initialize here" adopts an existing folder (for example an old manual one) and picks up an existing `resume.pdf` and posting PDF as attachments.
- Generated PDFs are outputs, not state. They can be git-ignored. Output names are a template in `resume-tailor.toml` (default `resume.pdf`, `cover-letter.pdf`) so the existing manual folder convention keeps working.
- Files are written atomically (temp file plus rename) by the GUI main process. Each file carries a monotonically increasing `revision` for optimistic concurrency on long-running agent reads/writes.
- The GUI watches the workspace (`notify`) to reload if the user edits plain-text files in an external editor. MCP edits update in-memory state directly with zero multi-process write races.

## 4. Identity

- Canonical ID: a `Uuid` (v4), stored in files.
- Readable form: `uuid-readable-rs`. The long form (`generate_from` / `generate_inverse`) is a lossless bijection with the UUID and is used for workspace-level entities (jobs, pulses, templates) at the tool/UI boundary. Core code never handles phrases. Pin the crate version; the word lists are part of the display format, so files store the UUID, never a re-derivable phrase.
- Content items inside master (experience, project, education, skill group, custom item) use short IDs, unique within the master: a slug generated once from the title (`acme-backend-intern`), or a short phrase with a collision check at creation. They are never regenerated when the item is retitled. The 32-bit `short_from` form is not reversible, so it must only be used behind a collision check.
- External posting reference is metadata, not identity: `posting = { board, id, url }`. Duplicate (board, id) in a workspace produces a warning, not an error (reapplying in a later cycle is legitimate).
- A job is addressed by `{pulse, handle}` or by its ID. The internal ID is what keeps references valid across folder renames and moves.
- Unknown or mistyped identifiers return an error with nearest matches. They never resolve silently.

## 5. Content model (master)

Master holds content and default preferences. It is not a profile of any kind.

```rust
struct Master {
    id: Uuid,
    revision: u64,
    contact: Contact,
    default_title: String,          // inherited by jobs unless tailored
    default_summary: String,        // Typst markup
    experience: Vec<Experience>,
    projects: Vec<Project>,
    education: Vec<Education>,
    skills: Vec<SkillGroup>,
    custom_sections: Vec<CustomSection>,   // each with Vec<CustomItem>
    layout: Layout,                 // the default layout (section 6)
    letter_defaults: LetterDefaults,
}
```

- Array order inside master is the canonical item order; the master layout may express a preferred order that overrides it (section 6).
- Shared `notes`: kept at the workspace level (`notes/*.md`, shared across all jobs, never exported to PDF), readable and writable by both the user and MCP clients.
- Rich fields (summary, bullets, details, letter body) are **Typst markup strings**, see section 8.

## 6. Layout and layering (the redesign)

### 6.1 Problem being fixed

The current model stores, for every job, a full resolved view: an exhaustive ordered list of item IDs per section plus a deep copy of section settings and styling taken from whichever profile was active. Consequences observed:
- `createJob` builds the view with master array order and ignores the Master profile's own `view`, so a preferred education order does not carry to new jobs.
- Nothing is inherited after creation; later master changes never reach existing jobs.
- "Absent means hidden" means a new master item is invisible everywhere until copied.
- Master is a `Profile`, so content and preferences are tangled.

### 6.2 Model

Three layers; each stores only what it changes.

```
effective = resolve(master.layout, pulse.layout_patch?, job.layout_patch)
```

```rust
struct Layout {                       // full values; lives in master
    template: TemplateRef, accent: Color, font: Option<FontRef>,
    columns: Columns, density: Density, paper: Paper,
    section_order: Vec<SectionId>,                  // canonical section render order
    section_settings: Map<SectionId, SectionProps>, // title, visible, direction (decoupled from order)
    item_order: Map<SectionId, Vec<ItemId>>,        // preferred item order (priority prefix)
    hidden: Map<SectionId, Set<ItemId>>,            // hidden by exception
}
struct SectionProps { title: Option<String>, visible: bool, direction: Flow }

struct LayoutPatch {                  // sparse; lives in pulse and job
    template: Option<_>, accent: Option<_>, font: Option<Option<_>>, columns: Option<_>,
    density: Option<_>, paper: Option<_>,
    section_order: Option<Vec<SectionId>>,          // priority prefix over inherited section_order
    section_settings: Map<SectionId, SectionPatch>, // per-section title / visible / direction overrides
    item_order: Map<SectionId, Vec<ItemId>>,        // priority prefix per section
    hide: Map<SectionId, Set<ItemId>>,              // added to inherited hidden set
    show: Map<SectionId, Set<ItemId>>,              // removed from inherited hidden set
}
```

Rules
1. An unset key means inherit. Nothing is copied at job creation. A new job's patch is empty and its effective resume equals the inherited layout.
2. Visibility is stored as exceptions (`hidden`, `hide`, `show`) and is **strictly decoupled from ordering**. Normal master items are visible everywhere by default. Items added to master as opt-in (`hidden_by_default = true`) are placed in `master.layout.hidden`, so they never appear in any job until a user or agent explicitly turns them on (`show`) for that job or pulse.
3. **Uniform ordering (sections and items):** Both `section_order` and `item_order[section]` use the exact same priority-prefix algorithm `resolve_order(inherited, patch)`:
   - IDs listed in the patch come first (deduplicated, unknown/deleted IDs ignored).
   - Every remaining ID follows in the inherited order. Omitting an ID can **never** hide or drop it.
   - **Minimal prefix compaction on write:** when a move or reorder produces a target order, we store the shortest prefix that resolves to that order against the inherited list. For example, if master has `[A, B, C, D]` and a job moves `C` to the top (`[C, A, B, D]`), `job.toml` stores only `["C"]` — so `C` stays pinned first while `[A, B, D]` continue inheriting future master reorders. Moving `C` back compacts to empty and drops the override automatically.
4. Precedence per key: job beats pulse beats master. Renaming or hiding a section touches only `section_settings[id]` and never disturbs `section_order`.
5. Setting a key to the value it would otherwise inherit removes it from the patch.
6. "Reset" removes keys. "Duplicate job" is the only operation that copies another job's patch, and it is explicit.
7. There is no "source profile" at creation. A new job inherits from master (and its pulse), full stop.
8. Deleting a master item or a custom section prunes it from every pulse and job patch in the same transaction.

### 6.3 Content overrides

```rust
struct Overrides { items: Map<ItemId, Map<FieldName, String>> }   // whole-field replacement
```
- Granularity is the whole field, never a bullet index. Fields are single Typst markup strings.
- **Job-first editing:** edits made while viewing a job write to the job's overrides (or layout patch) by default. Master is never modified implicitly; promoting a job edit to master requires an explicit **"Apply to master"** action (`promote_override_to_master`), or editing Master directly.
- Items are keyed by stable ID. Master edits never misalign overrides.
- Editing a field back to the inherited value drops the override.
- Optional: store a hash of the master value at override time, so the UI can flag "master changed since overridden".
- No job-local items: every item lives in master. For a niche or one-off entry, add it to master with `hidden_by_default = true` (adds it to `master.layout.hidden`), then explicitly `show` it on the jobs that want it.

### 6.4 Effective resume

`resolve` returns a fully annotated tree: every shown field carries its source (`master | pulse | job`) so the UI and the MCP read tools can show what is inherited or overridden. All consumers (renderer, preview, export, MCP reads) use `resolve` output and never read patches directly.

## 7. Job: what belongs where

A job is a pursuit of one posting. The old model scattered job facts into the cover letter. They now live once, on the job, and the letter reads them.

```rust
struct Job {
    id: Uuid, revision: u64,
    name: String,                       // display label
    status: Status,                     // Draft | Applied | Interviewing | Offer | Rejected | Withdrawn
    posting: Posting,
    layout: LayoutPatch,
    overrides: Overrides,
    tailoring: Tailoring,
    letter: Letter,
}

struct Posting {                        // facts about the opportunity
    company: String,
    role: String,                       // posting's title (was jobTitleTarget and letter.jobTitle)
    board: Option<String>, posting_id: Option<String>,   // external reference (was letter.postingNumber)
    url: Option<String>,
    recipient: Option<Recipient>,       // hiring manager name/title and address (was letter.recipientTitle/Address)
    // JD text lives in jd.md; provenance below
    jd_source: Option<JdSource>,
}

struct Tailoring {                      // resume-facing choices for this job
    title: Option<String>,              // overrides master.default_title
    summary: Option<String>,            // overrides master.default_summary
}

struct Letter {                         // only what is letter-specific
    body_file: "letter.typ",            // Typst markup
    signoff: Option<String>,
    date: DateMode,                     // Auto | Custom(String)
    show_re_line: Option<bool>,         // inherits letter_defaults
    style: Option<LetterStylePatch>,    // template/accent/font/density/paper, inherits
}
```

Changes from the old `CoverLetter` and `Job`:

| Old field | New home | Reason |
|---|---|---|
| `letter.jobTitle` | `posting.role` | Same fact as `jobTitleTarget`; the Re: line derives from it |
| `letter.postingNumber` | `posting.posting_id` (+ `board`) | Posting identity, also useful for dedupe and the Re: line |
| `letter.recipientTitle`, `recipientAddress` | `posting.recipient` | Facts about the employer; also available to the resume if ever needed |
| `letter.credentialLine` | derived from master education at render time, with an optional per-job override in `Tailoring` | Was stored per job and drifted from master |
| `letter.showReLine`, `signoff`, `dateMode`, `dateCustom`, `body` | `Letter` | Genuinely letter-specific |
| `letterTemplate/Accent/Font/Density/PaperSize` | `Letter.style` patch over master `letter_defaults` | Same layering as resume layout, no parallel copy |
| `company`, `jobTitleTarget`, `jobUrl`, `jobDescription`, `jdSource` | `Posting` and `jd.md` | Posting facts |
| `workflow`, `conversations`, `activeConversationId` | removed | Agent state; the agent is out of the app |

The Re: line, salutation context and credential line are computed from `Posting`, `Master` and `Letter` at render time. Nothing is stored twice.

### 7.1 Status

Status is tracked on the job (draft, applied, interviewing, offer, rejected, withdrawn). It is metadata only and does not affect rendering or inheritance.

### 7.2 Finalise & snapshot history

Clicking **Finalise** takes an immutable snapshot of everything needed to reconstruct the exact same resume and cover-letter PDFs (plus timestamp and an optional label/note) and saves it under `<job>/snapshots/`:
- **Contents:** resolved resume data, resolved cover-letter data (including computed date/Re: line/credential line), effective resume layout & letter style, and template provenance.
- **Template snapshotting:** for built-in templates, record `{ kind: "builtin", name, api_version }`; for **custom (user-defined) templates**, embed a copy of the `.typ` template source inside the snapshot so editing or deleting the app-level template later never alters past snapshots.
- **Re-render on demand:** snapshots store structured data (not duplicate PDFs) and re-export to identical PDFs on demand.
- **Live draft:** the job itself stays live and editable; clicking Finalise again simply appends another snapshot (replacing manual `resume-2.pdf` / `resume-3.pdf` variants).
- **History panel:** each job has a History panel listing its snapshots, allowing the user to preview, export PDF, inspect, or restore a snapshot back into the job's overrides/tailoring.

## 8. Content format: Typst markup

- All long-form fields are Typst markup strings (markdown is dropped). A one-time migration converts existing data (section 12).
- Evaluate each field in isolation using `eval(field, mode: "markup")`. A bad field fails locally: that field shows an error marker and the page still renders. One stray character never breaks the whole document.
- Diagnostics: map compiler spans back to (item, field, line) and show them beside the field. Keep the last good preview visible during errors.
- Traps to document in the editor and in MCP tool descriptions:
  - `*x*` is **bold** in Typst (italic is `_x_`); markdown `**x**` produces an empty strong.
  - Links are `#link("url")[text]`, bare URLs auto-link. `[text](url)` is not a link.
  - `#`, `$`, `@`, `<`, `\` start code, math, references or labels (C#, `$100k`). They must be escaped with `\`.
- Provide a lint (`validate_field`) that dry-run compiles a field and returns diagnostics before a write lands.
- Sandbox: compile against a virtual world containing only generated inputs, vendored fonts and the shared template library. No access to the real workspace tree, no network (Typst has none). Compiles run with a timeout on a killable worker.
- Optional: a small editor toolbar (bold, italic, link, bullet) that inserts the correct syntax.

## 9. Templates

- Kinds: `resume` and `letter` (`kind` in metadata).
- Storage is **app-level**, not per-workspace: built-in templates (read-only) ship with the app, and user-created templates live in the app's config/data directory (e.g. `~/.config/resume-tailor/templates/*.typ`), shared across all workspaces.
- A job (or pulse/master default) references a template by name/ID. A missing template falls back to the default with a visible warning, never a hard failure.
- Paper size is a per-layout setting (independent between resume layout and letter style, inherited through master → pulse → job).
- Contract (versioned, `api = 1`):
  - Entry point `#let render(data, style) = { ... }`.
  - `data` is the serialized effective resume (or letter) with sections already ordered, filtered and annotated. `style` carries accent, font, columns, density, paper.
  - Metadata block at the top of the file: name, description, kind, api version, supported options.
  - `#import "@resume/lib.typ": *` gives the shared library (`header`, `section`, `entry`, `skills-block`, flow helpers). The library is versioned together with `api`; incompatible templates are detected and refused with a clear message.
- Management UI: app-level templates panel with sample-rendered thumbnails; add by pasting code with live preview and diagnostics; edit, duplicate, delete user templates; built-ins can only be duplicated ("customize Compact").
- Validate on save: `render` exists; compiles against sample data; compiles against an empty resume; finishes within the time limit.
- Built-in templates are the existing **Compact** (primary/most used), Classic, Modern, and Minimal re-expressed as themes over the shared library; letter templates likewise.
- Fonts: a curated set is vendored so output is identical across machines. Sans and Serif choices map to bundled files.

## 10. MCP server (`resume-tailor mcp`)

Transport and process (Crest Browser bridge model)
- Invoked by MCP clients as `resume-tailor mcp` (a subcommand of the main binary).
- Speaks MCP over stdio (`rmcp`); stdout carries protocol only, logs go to stderr or a file.
- **Thin IPC bridge to the GUI main process:** `resume-tailor mcp` does not open workspace files directly. It connects to the running Resume Tailor GUI over a local IPC socket (Unix domain socket on macOS/Linux; named pipe on Windows) and forwards tool calls to the main process.
- **No headless mode (intentional):** if the GUI is not running (or no workspace is open), `resume-tailor mcp` fails immediately with a clear error asking the user to open Resume Tailor. The user should always see what the agent is doing.
- **Live visibility:** because all MCP calls execute inside the GUI process, edits update the in-memory model and Typst preview immediately, and the GUI shows an MCP activity indicator/feed of what the agent is reading or modifying.

Addressing
- Every write names its scope explicitly: `scope = "master"` or `scope = {pulse, job}`. There is no implicit current job.

Tools (indicative; exact schemas are a follow-up)
- Reads: `list_pulses`, `list_jobs`, `get_master`, `get_job`, `get_effective_resume(job)` (fields annotated `inherited | overridden`), `get_jd(job)`, `list_snapshots(job)`, `get_snapshot(job, snapshot_id)`, `list_notes`, `get_note`, `list_templates`, `get_template`, `list_overrides(item)`.
- Ordering & visibility (scope = `"master"` | `pulse` | `{pulse, job}`; **never conflated**):
  - `move_item(scope, item_id, position)` and `move_section(scope, section_id, position)` where `position` is `"top" | "bottom" | { before: id } | { after: id }`.
  - `set_item_order(scope, section_id, item_ids[])` and `set_section_order(scope, section_ids[])` — priority-prefix bulk setters (omitted IDs are never hidden; they follow in inherited order).
  - `reset_item_order(scope, section_id)` and `reset_section_order(scope)`.
  - `show_items(scope, item_ids[])`, `hide_items(scope, item_ids[])`, `show_section(scope, section_id)`, `hide_section(scope, section_id)`.
  - Every ordering/visibility tool returns the resulting resolved order with human-readable titles next to IDs (and visible/hidden status), so the agent sees the exact outcome without a follow-up read.
- Writes to a job: `set_posting`, `set_jd`, `set_tailoring`, `set_item_field(job, item, field, value)`, `reset_item_field`, `set_section_settings`, `set_layout`, `set_letter`, `set_job_template`, `set_status`, `finalise_job(job, label?)`, `restore_snapshot(job, snapshot_id)`.
- Writes to master / workspace: `set_master_field`, `add_item(hidden_by_default?)`, `remove_item`, `set_default_layout`, `set_note`, `delete_note`.
- Cross-scope: `promote_override_to_master(job, item, field)`, `bulk_apply(jobs[], patch)`.
- Rendering and checks: `validate_field`, `validate_template`, `render_preview(job, page?)` (returns page images), `export_pdf(job, kind)`.
- `create_job(pulse, handle, posting?)`, `create_pulse`, `create_template`.

Safety
- Master writes have wide blast radius. They support `dry_run` and return an impact report: jobs that inherit the field (will change) and jobs that override it (unchanged). Master writes that affect more than one job (and bulk hides above a threshold) require user confirmation — which can be approved natively in the running GUI (or via dry-run + confirm token).
- Single-job writes need no confirmation, and remain visible in the GUI activity feed.
- Writes carry the revision they were based on; stale writes are rejected with a diff of what changed.

Guidance (replaces in-app manuals)
- Cover-letter craft, the answer-sheet method, brainstorming for thin resumes and prose polish become MCP **prompts** or **resources**. Tool descriptions state the Typst markup rules from section 8 and the "ask for evidence, do not invent" policy. Tools that can detect unsupported claims should refuse or warn, since model behavior can no longer be assumed.
- The first-pass autopilot is no longer an app feature. A client can run it as a prompt (analyze the JD, map gaps, edit, draft the letter).

## 11. UI workbench (VS Code / IDE tab & split-pane model)

Replaces the old app's fixed panel toggles and single-active-job constraint with an IDE-style workbench:
- **Workspace explorer (left sidebar):** tree of Master, shared Notes, Pulses → Jobs (plus app-level Templates). Clicking any item opens it as a tab.
- **Everything is a tab:** Master resume, a job's resume editor, live Typst preview (resume or cover letter), cover letter editor, JD (`jd.md`), snapshot history / a specific finalised snapshot, a shared note, or a template editor.
- **Draggable tabs & split panes:** drag any tab to an edge to split side-by-side (bi-panel reading) or reorder tabs. This enables workflows that did not exist before—e.g. JD on the left + cover letter on the right, resume editor + live preview, two jobs side by side, or a finalised snapshot next to the current draft—and direct tab switching across documents.
- **No `activeJobId` in core state:** because multiple jobs and Master can be open simultaneously in tabs, every action carries its explicit target (`master` or `{pulse, job}`), matching the MCP server's explicit `scope` 1:1. Open tabs and split geometry live only in ephemeral UI/session state (not in workspace domain files).
- **Toolkit fit:** this workbench model aligns naturally with GPUI (Zed's native pane-and-tab architecture) as well as dock-capable alternatives.

## 12. Persistence, versioning, migration

- `schema_version` in `resume-tailor.toml` and in every file. Migrations are functions `vN -> vN+1`, applied on open, never in place without a backup.
- Old-app import (one-time): reads the existing JSON export and:
  - maps master content;
  - converts markdown fields to Typst markup (the traps in section 8 are explicit test cases: `*` italic, `**` bold, links, escaping, nested lists, inline code);
  - derives each job's patch by diffing its old `view` and `sections` against the master defaults, so only real differences become patch keys;
  - maps `Job` and `CoverLetter` fields per the table in section 7;
  - drops conversations, workflow and agent state.
- Existing manual folders are adopted by "initialize here", not migrated.

## 13. Testing strategy

- Core: table-driven tests for `resolve` and `apply`, with fixtures as the primary artifact (they outlive the UI).
  - A job with an empty patch renders identically to the master default.
  - Reordering education in master propagates to jobs that do not set their own order; a job with its own order keeps it and new items append.
  - Minimal prefix compaction: moving `C` to top of `[A, B, C, D]` stores only `["C"]`, so subsequent master reorders of `[A, B, D]` still propagate; moving `C` back drops the override.
  - Renaming or hiding a section does not disturb `section_order` inheritance.
  - Hide an item, add a new master item: the new one appears, the hidden one stays hidden.
  - Add a master item with `hidden_by_default = true`: it stays hidden in all existing and new jobs until a job explicitly `show`s it.
  - Reset and "same as inherited" both drop keys.
  - Deleting a master item prunes pulse and job patches.
  - Precedence job > pulse > master per key.
  - Finalised snapshots are immutable and unaffected by later master or job edits.
- Render: snapshot tests of page count and extracted text per template for fixtures (short, long, two-column, empty sections, special characters), which pins down the pagination behavior.
- Markdown to Typst migration: golden tests.
- MCP: contract tests per tool, including stale revision, dry-run impact, and unknown-ID errors.

## 14. Migration order

1. Domain crate (`core`), `resolve`, `compact_order`, fixtures and tests.
2. Store crate (workspace files, atomic writes, revisions, external-edit watch).
3. Render crate: shared Typst library, Compact + Classic templates, PDFium rasterization, snapshot tests.
4. Remaining templates (Modern, Minimal) and letter templates.
5. GPUI app (`gpui` + `gpui-kit` dock workbench, workspace explorer, editor tabs, PDFium preview panel, snapshot history panel).
6. Local IPC server in the GUI + `resume-tailor mcp` stdio bridge (`rmcp`) with live activity feed and native confirmations.
7. Old-data importer; retire the Vue app only at parity.
