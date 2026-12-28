<h1>
  <img src="public/icons/favicon.svg" height="48" alt="Resume Tailor icon" />
  Resume Tailor
</h1>

Resume Tailor is a local desktop workbench for maintaining one master resume and tailoring job-specific versions from it. It is built in Rust with GPUI, compiles resumes and cover letters to PDF with Typst, rasterizes previews with MuPDF, and exposes your workspace to external LLM clients over MCP.

Everything is stored as plain TOML, Markdown, and JSON files in a workspace directory on your machine.

![Resume Tailor workbench showing the resume form and live Typst PDF preview](docs/screenshot.png)

## How the workspace is structured

Your workspace has three layers:

1. Master resume (`master.toml`) holds your contact info, summary, education, experience, projects, skills, and any custom sections.
2. Pulses (application cycles) group jobs under folders like `Fall 2026` and can set shared layout defaults.
3. Jobs live inside a pulse (`job.toml`, `jd.md`, `letter.md`, `additional.typ`, `snapshots/`, `attachments/`). Each job records which items are visible, their order, and field-level overrides on top of the master resume.

When you edit an entry inside a job, only the changed fields are saved as overrides. You can promote a job override back to your master resume or revert an entry to inherit from master again.

## Features

### Resume editing and navigation

The resume form follows your section order, with sticky section headers while scrolling and a Contents outline tab beside the Jobs sidebar so you can jump directly to any section or entry. Entries can be reordered by dragging or with up/down buttons, toggled on or off per job, and deleted with confirmation dialogs.

Descriptions, bullets, and summaries accept Markdown (bullet lists, bold, italic, links, and inline code), which is parsed and converted to Typst syntax during rendering. You can also add custom contact fields and custom sections.

### Typst preview, templates, and fonts

Changes compile in the background into a zoomable, pannable PDF preview. In dark mode, the preview dims white page backgrounds so they are easier to read on screen while exported PDFs stay standard white.

Four built-in resume templates are included (`compact`, `classic`, `modern`, and `minimal`) along with three cover letter templates (`classic`, `modern`, and `minimal`). You can write and preview your own `.typ` templates in the Templates tab.

The renderer bundles static open-source fonts across sans-serif (`Libertinus Sans`, `Source Sans 3`, `Lato`, `Atkinson Hyperlegible Next`), serif (`Libertinus Serif`, `EB Garamond`, `CMU Serif`, `TeX Gyre Termes`, `New Computer Modern`), and monospace (`IBM Plex Mono`, `DejaVu Sans Mono`). You can customize the accent color palette, density, paper size (US Letter or A4), page columns, and per-section 1-column or 2-column layout from the preview toolbar.

### Job descriptions, cover letters, additional materials, and snapshots

Each job has a JD tab for editing posting metadata (company, role, posting ID, URL) and the job description text (`jd.md`), with a **Preview | Edit** toggle (rendered as selectable Markdown), a collapsible **Details** form for side-by-side reading, and PDF import to extract text with MuPDF and copy the PDF into the job folder. Updating a job's company or role keeps its display name synced across headers, lists, and cards.

In the **Pulses** view, you can switch between **List** and **Board** (Kanban) modes to track jobs across `Draft`, `Applied`, `Interviewing`, `Offer`, `Rejected`, and `Withdrawn`, hide or show closed columns, select multiple cards with checkboxes to drag-and-drop or bulk-move via right-click menu, and inspect a **Job Brief** confirmation dialog (with a scrollable Markdown JD preview and quick links) before opening a job.

Cover letters (`letter.md`) have their own editor and live preview.

Additional materials (`additional.typ`) provide a formal, plain Typst document per job for portfolios or extra JD requirements, with a customizable heading (stored in `job.toml`) and a raw Typst body. It inherits its accent color, density, and paper size from the job's effective resume style and its font from the job's cover letter style, and exports to `additional-materials.pdf`.

When you are ready to submit an application, you can finalize an immutable snapshot of the resume, cover letter, and template metadata in History, or export the compiled PDF (with an option to reveal it in Finder / File Explorer and remember your preference). Right-clicking any PDF pill in the Jobs sidebar lets you add, rename, reveal, or delete files in the job folder.

### Job archive export and import

You can export a single job as a `.rtjob.json` archive containing its metadata, JD, cover letter, snapshots, resolved resume entries, theme, layout, and attachments. When importing a job archive, entries are matched per section against your master resume:

- Identical entries reuse the master entry with no override.
- Entries with the same heading are matched as overrides on changed fields.
- Unmatched entries open a reconciliation dialog where you can map each entry to an existing master entry or add it to master (hidden by default, enabled on the imported job).

Legacy `.zip` and `.json` workspace archives can also be imported from the File menu.

### MCP integration

While the app is open, it exposes workspace tools over two MCP transports so external AI assistants can read your master resume and JD, tailor entries, edit cover letters and additional materials (`set_letter` / `patch_letter`, `get_additional` / `set_additional` / `patch_additional`), adjust section layout, and inspect rendered page previews (`render_preview` and `export_pdf` support `resume`, `letter`, and `additional`):

- Local IPC socket bridged via stdio (`resume-tailor mcp`)
- Embedded Streamable HTTP server (enabled by default; configure with `--mcp-http <addr>` and `--mcp-http-path <path>`, or disable with `--no-mcp-http`)

The status bar shows connection details, recent tool calls, and a live indicator with a Follow toggle that scrolls to and highlights the entry an agent is editing.

The MCP server also bundles guidance manuals (`list_manuals` / `read_manual`) covering app mechanics (`resume-tailor-system`), JD-mapped tailoring (`resume-answer-sheet`), cover letters (`cover-letter-writer`), experience brainstorming (`skill-brainstorm`), and removing AI writing tells (`humanizer`).

## Fair use

> [!important]
> Resume Tailor helps you present your real experience in the best light for each role — not to invent a different one. By using this software you agree:
>
> 1. **Everything you export is true** — real employers, dates, degrees, skills, and outcomes you can defend in an interview.
> 2. **You won't fabricate through this tool** — no invented experience, inflated metrics, or implied expertise you don't hold, including stuffing a posting's vocabulary into skills you lack. This covers asking an AI assistant to generate such content as well as typing it in yourself.
> 3. **You understand why** — a job won with invented lines is a job you are not suited for and will struggle in, and each such offer is one a genuinely suitable candidate loses. Employers who discover dishonesty rescind offers and terminate hires.
> 4. **The first-run sample workspace (Bob Smith) is placeholder data** — replace it with your own history before applying anywhere.
> 5. **Check your institution's GenAI policy first.** Many universities and employers restrict AI use in applications. If yours bans it, do not use MCP features. Where AI use is allowed, use it fairly.

## Building and running

Requires a Rust toolchain (edition 2024). On Linux, install the system libraries listed in `.github/workflows/ci.yaml` before building.

```sh
# Run the desktop app (defaults to ./resume-workspace)
cargo run --release -p resume-tailor -- [workspace-dir]

# Run the stdio MCP bridge (connects to the running desktop app)
cargo run --release -p resume-tailor -- mcp

# Run workspace tests
cargo test --workspace
```

## Project layout

```text
crates/
  core/     Domain model, layered resolver, actions, and impact calculation
  store/    TOML/Markdown workspace persistence, template store, legacy and job archives
  render/   Typst compilation, Markdown-to-Typst converter, bundled fonts, MuPDF rasterizer & text extraction
  mcp/      MCP tool server (stdio IPC bridge + Streamable HTTP), bundled manuals, and readable item IDs
  app/      GPUI desktop workbench, panels, dialogs, and OS menu integration
scripts/    Release packaging scripts for macOS, Linux, and Windows
```

## Credits

The bundled MCP manuals draw on the following open-source projects and educational materials:

- **`humanizer`** — adapted from [blader/humanizer](https://github.com/blader/humanizer) (MIT License) and Wikipedia's ["Signs of AI writing"](https://en.wikipedia.org/wiki/Wikipedia:Signs_of_AI_writing).
- **`cover-letter-writer`** — based on the cover letter strategy from University of Waterloo Co-operative and Experiential Education (CEE) workshop slides.
- **`skill-brainstorm`** — question-first excavation approach adapted from [obra/superpowers](https://github.com/obra/superpowers) (MIT License).
