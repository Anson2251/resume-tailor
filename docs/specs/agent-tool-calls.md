# Agent Tool Calls (MCP) Specification

**Status:** Implemented  
**Primary crates:** `crates/mcp` (`dispatch.rs`, `ipc.rs`, `http.rs`, `stdio.rs`, `readable_id.rs`, `manuals.rs`), `crates/app` (`state.rs`, `workbench.rs`)

---

## 1. Architecture & Transports

Resume Tailor exposes workspace operations to external LLM clients over the Model Context Protocol (MCP). All tool calls are executed against the **running desktop GUI's single-owner `AppState`** so edits appear live in the workbench and never race with disk writes.

```mermaid
flowchart LR
    C1["MCP Client (stdio)"] --> S["resume-tailor mcp (stdio bridge)"]
    C2["MCP Client (HTTP)"] --> H["Embedded Streamable HTTP (127.0.0.1:8787/mcp)"]
    S --> IPC["Local IPC Socket (gui.sock)"]
    H --> IPC
    IPC --> APP["Running GUI (AppState + RenderEngine + WorkspaceStore)"]
```

- **Local IPC bridge (`stdio`):** Invoked via `resume-tailor mcp`. Connects to the running GUI's local socket; headless mode is intentionally rejected with `GuiNotRunning`.
- **Streamable HTTP:** Embedded inside the GUI process (enabled by default).
  - Default bind address: `127.0.0.1:8787` (`DEFAULT_HTTP_BIND`)
  - Default path: `/mcp` (`DEFAULT_HTTP_PATH`)
  - Configurable via `--mcp-http <addr>` and `--mcp-http-path <path>`, or disabled via `--no-mcp-http`.
  - Supports stateful session tracking (`LocalSessionManager`) or stateless mode (`NeverSessionManager`).

---

## 2. Wire Conventions

### 2.1 Scope Object
Tools that operate across layers accept a `scope` object:

```json
{ "kind": "master" }
{ "kind": "pulse", "pulse": "Cycle 2" }
{ "kind": "job", "pulse": "Cycle 2", "handle": "acme-swe" }
```

### 2.2 Bijective Readable UUIDs
Outbound canonical 36-character hyphenated UUIDs (both JSON string values and object keys) are encoded by `encode_json_uuids` using `uuid-readable-rs` with `.` as the word separator. This is a stateless, lossless bijection across all $2^{128}$ UUIDs.

Inbound IDs are decoded by `decode_id` / `decode_uuid`:
- Dot-separated readable IDs → canonical UUID
- Space-separated readable sentences → canonical UUID
- Raw canonical UUIDs → accepted as-is
- Human slugs (e.g., `"exp-acme"`) → passed through unchanged

### 2.3 Rich Text vs. Raw Typst
- **Markdown fields** (`summary`, `bullets`, `details`, `items`, custom `body`, cover letter `body`): Parsed as standard Markdown and safely escaped to Typst (`~`, `$`, `#`, `@`, `<`, `>` rendered literally). Use `validate_field` to dry-run check diagnostics.
- **Additional Materials (`additional.typ`)**: Raw Typst markup compiled directly via `include "/body.typ"` inside the `plain` shell template.

### 2.4 Activity Events & UI Display Names
Every dispatched tool call emits an `ActivityEvent`:

```rust
pub struct ActivityEvent {
    pub tool: String,
    pub summary: String,
    pub ok: bool,
    pub arguments: Option<String>,
    pub error: Option<String>,
}
```

The GUI maps internal `snake_case` tool IDs to human-readable labels via `tool_display_name(tool: &str) -> Cow<'static, str>` in `crates/app/src/state.rs` (with a Title Case fallback for unknown IDs). This mapping is shared across:
- Status bar active indicator (`Tailoring: {label} ({display_name})`)
- Activity log popover list (`{display_name}`) and detail header (`{display_name} ({raw_id})`)
- Editor live-focus badge (`LLM · {display_name}`)

The GUI also maintains `McpFocusTarget` (`Master`, `JobResume`, `JobLetter`, `JobAdditional`, `JobJd`, `Notes`, `Templates`, `Pulse`) and supports an optional Follow toggle to jump to and highlight the entry being edited.

---

## 3. Tool Reference (37 Tools)

### 3.1 Workspace & Discovery

| Tool | Display Name | Required Args | Optional Args | Purpose |
| --- | --- | --- | --- | --- |
| `list_pulses` | List Pulses | — | — | List all pulses (application batches) in the workspace. |
| `list_jobs` | List Jobs | — | `pulse` | List jobs, optionally filtered by pulse. |
| `get_master` | Read Master Resume | — | — | Read Master contact, defaults, all items, and default layout. |
| `get_effective_resume` | Read Job Resume | `pulse`, `handle` | — | Read resolved resume with `source` annotations and `visible` flags. |
| `get_jd` | Read Job Description | `pulse`, `handle` | — | Read `jd.md` and posting metadata for a job. |
| `get_additional` | Read Additional Materials | `pulse`, `handle` | — | Read `heading`, raw Typst `body`, and inherited `accent`/`font` with sources. |
| `list_snapshots` | List Snapshots | `pulse`, `handle` | — | List finalised immutable snapshots for a job. |
| `list_notes` | List Notes | — | — | List shared workspace notes (`notes/*.md`). |
| `list_templates` | List Templates | — | — | List built-in and app-level custom `.typ` templates. |
| `list_manuals` | List Manuals | — | — | List bundled guidance manuals (name, description, size). |
| `read_manual` | Read Manual | `name` | — | Load full content of a bundled manual by exact name. |

### 3.2 Creating & Job Documents

| Tool | Display Name | Required Args | Optional Args | Purpose |
| --- | --- | --- | --- | --- |
| `create_pulse` | Create Pulse | `name` | — | Create a new pulse directory and `pulse.toml`. |
| `create_job` | Create Job | `pulse`, `handle` | `company`, `role`, `board`, `posting_id`, `url` | Create a fresh job inheriting Master/Pulse defaults live. |
| `set_jd` | Update Job Description | `pulse`, `handle`, `text` | — | Replace a job's `jd.md`. |
| `set_letter` | Update Cover Letter | `pulse`, `handle` | `body`, `signoff`, `show_re_line` | Update a job's cover letter (`letter.md`) and metadata. |
| `patch_letter` | Patch Cover Letter | `pulse`, `handle`, `search`, `replace` | — | Exact search-and-replace on `letter.md`; rejects empty search, zero matches, or multiple matches. |
| `set_additional` | Update Additional Materials | `pulse`, `handle` | `heading`, `body` | Update a job's customizable heading and/or raw Typst body (`additional.typ`). |
| `patch_additional` | Patch Additional Materials | `pulse`, `handle`, `search`, `replace` | — | Exact search-and-replace on `additional.typ`; rejects empty search, zero matches, or multiple matches. |
| `set_note` | Save Note | `id`, `title`, `body` | — | Create or update a shared workspace note (never exported to PDF). |

### 3.3 Resume Content

| Tool | Display Name | Required Args | Optional Args | Purpose |
| --- | --- | --- | --- | --- |
| `set_contact` | Update Contact Info | — | `full_name`, `email`, `phone`, `location`, `website`, `linkedin`, `custom_fields` (max 4) | Update shared Master contact header. Empty string clears a field; `custom_fields` replaces the entire list. |
| `set_resume_header` | Update Resume Header | `scope` | `title`, `summary`, `reset_title`, `reset_summary` | Set or reset resume headline/summary on Master or Job scope. |
| `add_item` | Add Resume Entry | `section`, item fields | `hidden_by_default` | Add an item to Master (`experience`, `projects`, `education`, `skills`). |
| `set_item_field` | Edit Resume Entry | `scope`, `item_id`, `field`, `value` | `dry_run` | Edit Master directly (with optional impact report) or write a copy-on-write Job override. |
| `reset_item_field` | Reset Entry to Master | `pulse`, `handle`, `item_id` | `field` | Drop one field override (or all overrides on the item) to inherit Master. |
| `promote_override_to_master` | Promote Edit to Master | `pulse`, `handle`, `item_id`, `field` | `dry_run` | Copy a Job override to Master and drop the redundant Job override. |

### 3.4 Order, Visibility & Layout

| Tool | Display Name | Required Args | Optional Args | Purpose |
| --- | --- | --- | --- | --- |
| `move_item` | Reorder Entry | `scope`, `item_id`, `position` | — | Move an item (`top`, `bottom`, `before:<id>`, `after:<id>`). |
| `move_section` | Reorder Section | `scope`, `section_id`, `position` | — | Move a section relative to others. |
| `set_item_order` | Set Entry Order | `scope`, `section_id`, `item_ids` | — | Set a priority prefix order (omitted IDs are never hidden). |
| `reset_item_order` | Reset Entry Order | `scope`, `section_id` | — | Drop the order override for a section at the given scope. |
| `show_items` | Show Entries | `scope`, `item_ids` | — | Remove items from the effective hidden set at `pulse` or `job` scope. |
| `hide_items` | Hide Entries | `scope`, `item_ids` | — | Add items to the effective hidden set at `pulse` or `job` scope. |
| `set_section_settings` | Update Section Settings | `scope`, `section_id` | `title`, `reset_title`, `visible`, `direction` (`col`\|`row`) | Configure section heading, visibility, and 1/2-column layout. |
| `set_layout_style` | Update Layout Style | `scope` | `template`, `accent`, `font`, `reset_font`, `columns` (`1`\|`2`), `density` (`0.55`–`1.5`), `paper` (`letter`\|`a4`) | Configure visual style overrides at `master`, `pulse`, or `job` scope. |

### 3.5 Verification, Export & History

| Tool | Display Name | Required Args | Optional Args | Purpose |
| --- | --- | --- | --- | --- |
| `validate_field` | Validate Markup | `text` | — | Dry-run compile Markdown rich text to Typst and return diagnostics. |
| `render_preview` | Render Preview | — | `kind` (`resume`\|`letter`\|`additional`), `scope`, `pulse`, `handle`, `page`, `dpi` (`72`–`216`) | Render PNG page images for visual inspection. |
| `export_pdf` | Export PDF | `pulse`, `handle`, `kind` (`resume`\|`letter`\|`additional`) | — | Compile and write `resume.pdf`, `cover-letter.pdf`, or `additional-materials.pdf` into the job folder. |
| `finalise_job` | Save Snapshot | `pulse`, `handle` | `label` | Persist an immutable snapshot of resolved resume, letter, and template provenance. |

---

## 4. Bundled Guidance Manuals

The server exposes domain manuals via `list_manuals` and `read_manual`:
- `resume-tailor-system` — System mechanics, inheritance, MCP tools, and troubleshooting.
- `resume-answer-sheet` — Student/new-grad and JD-mapped bullet tailoring.
- `cover-letter-writer` — Cover letter structure and drafting strategy.
- `skill-brainstorm` — Question-first experience excavation for thin resumes.
- `humanizer` — Removing AI writing tells before saving prose.

---

## 5. Error Handling & Safety

- All mutations run through `resume_tailor_core::apply` (pure state transitions) and persist atomically via `WorkspaceStore` temp-file rename writes.
- Invalid IDs, unknown scopes/fields, missing jobs/pulses, and Typst compile errors return structured MCP tool errors (`ok: false`) with full `file:line: message` diagnostics.
- Destructive Master actions (deleting items/sections), JD PDF import, and custom `.typ` template management are intentionally GUI-only.
