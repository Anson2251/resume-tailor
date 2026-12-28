# RELEASE NOTES

## 0.4.0

> **Kanban pipeline, Markdown JD reading, Additional Materials, global search, and SEP-2640 Skills over MCP**

`0.4.0` rounds out the Rust + GPUI workbench with faster navigation, multi-select application tracking, cleaner document reading, and native SEP-2640 Skills support for MCP clients.

### What's new

#### Kanban board & Job Brief dialog
- **List | Board toggle in Pulses:** track jobs across `Draft`, `Applied`, `Interviewing`, `Offer`, `Rejected`, and `Withdrawn` in a horizontally scrollable Kanban board, with a **Hide closed / Show closed** toggle for `Rejected` and `Withdrawn`.
- **Multi-select & bulk move:** check multiple cards to drag-and-drop them together between columns (or bulk-move via the right-click context menu).
- **Job Brief confirmation dialog:** clicking a job in either List or Board view opens a compact brief showing status, posting metadata, document summary, a selectable Markdown JD preview, and quick links before opening the editor.

#### JD panel & Additional Materials
- **Markdown JD preview:** `jd.md` now has a **Preview | Edit** toggle rendered with selectable Markdown (defaults to Preview when populated, Edit when empty) and a collapsible **Details** metadata section for side-by-side reading.
- **Additional Materials (`additional.typ`):** a new per-job raw Typst document with a customizable heading that inherits your effective resume accent/density/paper and cover letter font, and exports to `additional-materials.pdf`.
- **Live job display name syncing:** editing a job's company or role updates headers, lists, Kanban cards, and Job Brief dialogs immediately.

#### Search, persistence, and editing polish
- **Global search (`Cmd/Ctrl+K`):** virtualized, debounced search across Master, jobs, and notes.
- **Workspace session persistence:** open tabs and the active pulse are saved per workspace, and jobs sort newest-first by activity time.
- **Degree pursuing checkbox & prefix:** mark in-progress degrees and automatically prefix them with `Pursuing` in rendered PDFs.
- **PDF metadata & error ergonomics:** exported PDFs include title metadata with en dashes, and Typst compile errors are copyable.
- **Consistent monochrome active states:** unified active-item styling (neutral grey fill with crisp white/black border) across the rail, Pulses, Jobs, Notes, and Templates while keeping built-in monochrome primary buttons.

#### MCP: SEP-2640 Skills & patch tools
- **SEP-2640 Skills (`io.modelcontextprotocol/skills`):** bundled manuals are now exposed via `skills/list`, `skills/get`, and `resources/read` (`skill://<name>/SKILL.md` with SHA-256 digests and byte sizes). When the connected client also negotiates `io.modelcontextprotocol/skills`, legacy `list_manuals` / `read_manual` tools are automatically hidden and disabled; clients without the extension keep using them seamlessly.
- **`patch_letter` & `patch_additional`:** exact, unique search-and-replace tools for `letter.md` and `additional.typ` that reject empty, missing, or ambiguous matches.
- **Human-readable MCP tool names** in the workbench activity feed.

### Data & compatibility
- No breaking workspace changes — existing `0.3.0` workspaces open as-is.

## 0.3.0

> **Plain-file workspaces, Mira leaves so your own agent can come, and a native Rust + Typst rewrite**

`0.3.0` is a ground-up rebuild of Resume Tailor. Rather than listing every small UI tweak, here are the changes that actually change how you use the app — and what they mean for your workflow.

### 1. Your workspace is now a real folder of files, not a hidden database

- **What changed:** Previously, your workspace lived inside an app-managed virtual database (`electron/db.ts`). Now every workspace is a normal directory on disk made of plain TOML, Markdown, and JSON files: `master.toml`, pulse folders (e.g. `Cycle 2/`), and per-job folders containing `job.toml`, `jd.md`, `letter.md`, `snapshots/`, and `attachments/`.
- **What it means for you:** Your resumes, cover letters, and application history are never trapped in an opaque database. You can inspect or edit any file in a text editor, version-control your job search with Git, sync it with iCloud/Dropbox, and recover your work even without the app installed.

### 2. Mira leaves; your own agent comes (same tools & manuals over MCP)

- **What changed:** The built-in Mira chat panel has been removed. In its place, Resume Tailor exposes two local MCP endpoints while the app is open — stdio (`resume-tailor mcp`) and an embedded Streamable HTTP server — providing the full tailoring toolset, visual page-preview inspection (`render_preview`), and the same bundled guidance manuals (`list_manuals` / `read_manual`).
- **Why & what it means for you:** Many OAuth-backed AI subscriptions do not allow third-party embedded agents, and maintaining a custom in-app agent harness lags behind dedicated agents. Stepping back to MCP keeps Resume Tailor focused on fast, reliable job tailoring **without requiring AI or API keys**, while letting you connect whichever agent you already use (Claude Desktop, Claude Code, Cursor, Codex, etc.) and watch its edits happen live in the workbench.

### 3. Native Rust + GPUI app with Typst PDF typesetting

- **What changed:** The Electron + Vue 3 stack has been replaced by a native Rust + GPUI desktop app. PDF generation moved from browser print-to-PDF to native Typst compilation with MuPDF preview rendering, 4 resume templates + 3 cover letter templates (plus custom `.typ` templates), and 10 bundled open-source fonts. Rich fields accept standard Markdown and automatically escape Typst special characters.
- **What it means for you:** Much faster startup and lower memory usage, plus identical, publication-grade PDF output across macOS, Linux, and Windows without browser print quirks or missing system fonts.

### 4. Three-layer tailoring, immutable snapshots, and portable job archives

- **What changed:** Workspaces now follow a 3-layer `Master -> Pulse -> Job` inheritance model (so an application cycle can share layout defaults while each job keeps only its field-level overrides). You can import a JD directly from a PDF, lock an immutable History snapshot (including custom template source) when you apply, and export/import single jobs as `.rtjob.json` archives with reconciliation against your Master resume.
- **What it means for you:** Less repetitive formatting across an application cycle, an exact permanent record of what you sent to each employer, and clean sharing or moving of individual applications without duplicating Master entries.

### 5. Licensing & migrating from v0.1–v0.2

- **GNU AGPL v3:** Resume Tailor is now licensed under **AGPL-3.0-or-later** (matching bundled MuPDF). Full license text and bundled font licenses are viewable in-app under **Resume Tailor → Licenses & Notices…**.
- **Bringing over an old workspace:** Export your workspace from the v0.1–v0.2 Electron/Vue app and import the `.zip` or `.json` archive via **File → Import Archive (.zip / .json)…**.
- **Native builds:** Prebuilt binaries with `SHA256SUMS.txt` are published for macOS arm64 (`.dmg`), Linux amd64 (`.tar.gz`), and Windows amd64 (`.zip`).

## 0.2.3

> **Archive tag, not a release — the last commit of the Vue app**

`0.2.3` marks the final commit of the Electron + Vue 3 codebase (`f60e7d9`) so the old app stays reachable after the Rust rewrite that replaced it. Nothing was built from this tag and nothing is published for it. The work below was planned as the Vue app's 0.3.0; the Rust rewrite took over that version number, so it is recorded here.

- **No `v` prefix, on purpose.** Shipped releases are tagged `v0.1.0` through `v0.2.2`; this tag drops the prefix to keep it separate from them.
- **No version bump inside it.** `package.json` still reads `0.2.2`, so any build from this tag would name its artifacts after the previous release.
- **No downloads.** If you want the last installable Vue release, use **v0.2.2** below.
- **Superseded.** Every note below describes the Vue app up to this tag. The Rust + GPUI app starts at `0.3.0` and lives in `crates/`.

### What changed since v0.2.2

- **Chrome moved to Naive UI** — Flowbite Vue was not mature enough to build the shell on: theming meant hacking its CSS, and its popovers render in place, so any `overflow-hidden` ancestor clipped them. The shell, settings, agent, job list, forms, panels, and preview toolbars now use Naive UI, with a token bridge that carries the app theme into it instead of per-component CSS overrides. The resume and letter page, the templates, and the print CSS stay outside the chrome, so its styling cannot leak into an export. FormNav also moved into the resume panel and sits inside a teleport beside its cards, so pane overflow can no longer clip its hover list.
- **Search across profiles and notes** — Finding an item meant opening profiles one at a time and scanning. `Cmd/Ctrl+K` or the toolbar button now searches profiles and notes together, with All / Profiles / Notes tabs, labeled meta rows, and highlighted excerpts; picking a hit opens that profile or note.
- **A job starts from the posting** — Creating a job used to mean typing company and role into a blank form and attaching the JD afterwards. The New Job dialog now takes the posting itself (pasted text or PDF, optional URL), and one non-streaming completion (temperature 0, first 8k characters) proposes company, role, and posting number. The proposal lands in editable fields, so the job exists only after you confirm it. With no provider, model, or key the manual form stays available, and a failed or unparseable completion still reaches the confirm step, so extraction never blocks creation.
- **Mira keeps running when you move** — Chat runs were component state, so switching panes or tabs aborted the stream. Runs now live in a module-level registry, each bound to its conversation, so a switch leaves the run going and its output still lands in the original thread. A new job with a JD (and a configured provider/model/key) also gets one unattended first pass: posting, gap map, honest edits, cover letter. The pane shows step progress while it works, then returns to the chat with the transcript.
- **Postings without a PDF** — Not every posting comes as a file. The JD pane now takes pasted text and an optional URL, can replace an attached PDF, and counts characters against the 100k limit. All sources (`pdf`, `pasted`, `import`) go through `setJdContent`, so the provenance label matches what was attached, and swapping a PDF for text drops the orphaned bytes, with a prune on the next restore as backstop.
- **Progress read from the job** — The old checklist asked you to tick stages by hand, and a tick could outlive the work it described. The four stages (import JD, analyze, tailor, cover letter) are now derived from the JD text, the override count, and the letter body. Only `analyzed` is stored, along with whether you or Mira marked it. Replacing the JD clears that mark and warns you to re-check before exporting.
- **Panes keep their place** — Switching panes reset the composer and every scroll position, which hurt most when comparing the resume with the letter. A UI-only module now remembers drafts (per conversation), scroll positions for the chat, forms, and JD text, and the preview offset. No KeepAlive and no state library, so no new state layer was introduced.
- **Sample data only on first run** — "Load sample" was a workspace-replacing action sitting in the UI long after first run. The sample workspace is now seeded only when no workspace exists, so a new install still gets a starting point without a button that replaces your work.
- **Typed font family** — The style popover offered Sans, Serif, and Mono, so matching a specific typeface meant picking the nearest preset. The resume and the letter each accept a typed font-family list, and both still fall back to the template's font. The value is sanitized before it reaches CSS and applied after a 400ms pause, so a stray quote cannot break the declaration and typing does not save on every keystroke.

### Fixes

- **Usage meter** — It counted input tokens only, which understated how full the context was. It now adds cache reads and cache writes.
- **Streaming** — Typing dots appeared before any text arrived, and the forced scroll to the bottom competed with normal scrolling. Dots now wait for the first content token, display writes are batched to 100ms with a flush at turn end, and the scroll-to-bottom waits 200ms.

### Under the hood

- **Workspace state out of `App.vue`** — Layout, persistence, mutations, and undo all lived in one component, so nothing outside the view could use or test them. Reactive state, debounced persistence, restore, job and item operations, overrides, undo, and serialization moved into a `useWorkspace` module singleton; `App.vue` keeps layout, panes, dialogs, and print/export, with the same debounce, 5s undo window, and first-run migration path.
- **One write path for edits** — `AgentPanel` kept its own copy of the job mutations beside a duplicated `findMasterItem`, so every change had two places to update. The store now owns `jobMutations(job, master)` and one add-item helper (`addBlankItem` for the UI, `addItemWithFields` for Mira's tools), and the panel keeps only its hide-confirm dialog.
- **Tools split by domain** — `tools.ts` held 17 tools in 717 lines. They now live under `src/agent/tools/` by domain, with `tools.ts` still the public entry, so no caller changed. A temporary harness compared metadata fingerprints and 98 execution scenarios against the old closure before the move.
- **One section walker** — The preview text and the agent snapshot each walked the resume on their own, which let the two views drift. `serialize.ts` walks once and renders either form, with the snapshot bytes pinned by goldens captured before the move.
- **Tests in CI** — The repo had 170 tests and no way to run them in CI. `pnpm test` and a checks workflow (typecheck, tests, formatting) now run on push and pull requests, with coverage added for the JD ingest path and `jdSource` normalization.

### Data & compatibility

- Jobs gained a persisted `workflow` block (`analyzed`, `analyzedBy`); old saves normalize to all-false and a stale `analyzedBy` is dropped. Replacing a JD resets the declarations, keeps the overrides and the letter, and warns "Posting changed — re-check before exporting." when there was something to reset.
- `jdSource` gained `sourceKind`; legacy saves normalize to `pdf` and keep an empty `pdfRefId` for pasted entries. Old workspaces keep loading.

## 0.2.2

> **Mira works everywhere again, and Settings gets out of the way 🛠️**

A fixes-only follow-up to v0.2.1: pi-ai calls that failed in dev or against opencode-style backends now go through, think on/off models get a proper switch, and the Providers/Agent surfaces guide instead of nagging.

### What's new

#### Thinking switch for think on/off models

- Reasoning models without a multi-level effort map (Claude Sonnet 4.5 — the default model — o3, Gemini flash, Kimi, Qwen, GLM, …) or with a single mapped level now show a **Think switch** instead of hiding the control entirely. Multi-level models (e.g. GPT-5) keep the effort slider.
- Switching models preserves your on/off intent — it never silently turns thinking off.

#### Context window usage in the agent panel

- The footer now shows live usage (`12.3k/200k · 6%`) with a thin progress bar (amber at 70%, red at 90%). Numbers come from the API response; before the first reply it estimates from the transcript (marked `≈`). Hover for the input/output/cache breakdown.

#### Providers & models sort themselves

- Providers and models with enabled entries float to the top, alphabetical within each group. Providers with enabled models get an enabled-count badge.

#### Quieter key management, better first run

- A stored API key collapses to a single yellow **Reconfigure key** button; clicking it returns to the input without deleting the stored key.
- With no model enabled at all, the agent panel guides you to Settings (add a key + enable models) instead of prompting for one provider's key.

### Fixes

- **pi-ai in dev —** providers without CORS headers (e.g. opencode.ai zen) failed preflight from the Vite dev origin. Dev-only bypass in the Electron main process (packaged builds unaffected, `webSecurity` stays on).
- **opencode 400 `MissingSessionID` —** the `x-opencode-session` routing header is now sent, bound to the active conversation.
- **Template typecheck —** `vue-tsc` pinned to `3.3.11`; 3.3.13 falsely reported 16 `Cannot find name` errors in `ResumeForm.vue` (file untouched, runtime unaffected).

### Data & compatibility

- No breaking change and no migration — old workspaces and settings carry over as-is.

### Downloads

| Platform              | File                          |
| --------------------- | ----------------------------- |
| macOS (Apple Silicon) | Resume Tailor-0.2.2-arm64.dmg |
| Windows               | Resume Tailor Setup 0.2.2.exe |
| Linux                 | Resume Tailor-0.2.2.AppImage  |

> [!important]
> Same as v0.2.1 — **please read before applying anywhere**
>
> - Fair use / honest by design still applies — everything you export must be true and interview-defensible.
> - GenAI policy — check university/employer rules first; verify every Mira suggestion.
> - Notebook is private by design — stored locally (IndexedDB / SQLite), never included in resume/letter PDFs.

### Known limitations (unchanged)

- Desktop builds are unsigned: macOS Gatekeeper / Windows SmartScreen will warn on first launch (right-click → Open).
- macOS build is Apple Silicon only; Intel/universal binary planned.
- No in-app auto-update yet — grab new versions from this page.

## 0.2.1

> **A4 or Letter, cleaner exports, and Mira drafts entries ✍️**

A small, sharp follow-up to v0.2.0: pick your page size, ship PDFs with real document metadata, edit a job's company and role after creating it, and let Mira add the entries you tell her about.

### What's new

#### Page size — A4 or Letter, per document

- Choose **A4** (210 × 297 mm) or **US Letter** (8.5 × 11 in) from the Style popover — set independently for a job's **resume** and its **cover letter**.
- Wired through the whole path: a `.paper-letter` page box in the preview, matching `@page` / print rules, and Electron `printToPDF`'s `pageSize`. The default stays A4, so nothing changes until you pick Letter.

#### Exports — real PDF metadata and per-document names

- Exported PDFs now carry proper document info instead of blank fields:
  - **Title** — `Resume - <Name>` or `Cover letter - <Name>`
  - **Author** — your master contact name
  - **Subject** — `<Resume|Cover letter> - <Company> - <Role>`
- The save dialog and default filenames now distinguish document kind (`resume.pdf` / `cover-letter.pdf`), and the dialog title says which document you're exporting.

#### Edit a job's company and role

- The job dialog now edits **Company**, **Role**, and **Name** — previously only the name could be changed. (The Master keeps a name-only edit.)

#### Mira

- **New tools —** `add_experience_item` and `add_project_item`. After you confirm the true facts, Mira can create one new experience or project entry (allowed on Master; saved to the shared Master and shown on the active job). She still refuses to invent anything.
- **See hidden items —** `read_resume` accepts `includeHidden:true` to reveal Master items hidden on the current job (useful for suggesting a strategic unhide).
- **Full manuals —** manual reads are no longer truncated; Mira gets the whole body.
- **A better notebook habit —** the system prompt now tells Mira to check notes _before_ asking you to repeat yourself, to save reusable facts immediately, and to patch notes instead of duplicating them.
- **Apply to master —** a new action on a job override pushes the tailored wording back into the shared Master and drops the now-redundant override.

#### Model picker

- The Model tab sorts enabled models (provider → label → id) and auto-selects the first as the default — unless your stored default is still enabled, which wins.

### Fixes

- **macOS dock re-open crash —** clicking the dock icon after closing the window re-ran startup, which re-registered IPC handlers (a hard throw) and left stale splash flags. IPC now registers once and window-opening is a repeatable, state-reset routine.
- **Much smaller installers —** every build-time-only dependency (Vue, Flowbite, remark, unpdf, localforage, …) moved to `devDependencies`, so electron-builder stops bundling them (Vite already inlines them into `dist/`). Only `pdf-lib` ships as a runtime dependency, cutting the packaged size substantially.

### Data & compatibility

- Each profile now stores `paperSize` and each job stores `letterPaperSize` (both default to `a4`). Old workspaces migrate automatically via `normalizePaperSize` — no breaking change; existing `.json` / `.zip` imports keep working.

### Downloads

| Platform              | File                          |
| --------------------- | ----------------------------- |
| macOS (Apple Silicon) | Resume Tailor-0.2.1-arm64.dmg |
| Windows               | Resume Tailor Setup 0.2.1.exe |
| Linux                 | Resume Tailor-0.2.1.AppImage  |

> [!important]
> Same as v0.2.0 — **please read before applying anywhere**
>
> - Fair use / honest by design still applies — everything you export must be true and interview-defensible.
> - GenAI policy — check university/employer rules first; verify every Mira suggestion.
> - Notebook is private by design — stored locally (IndexedDB / SQLite), never included in resume/letter PDFs.

### Known limitations (unchanged)

- Desktop builds are unsigned: macOS Gatekeeper / Windows SmartScreen will warn on first launch (right-click → Open).
- macOS build is Apple Silicon only; Intel/universal binary planned.
- No in-app auto-update yet — grab new versions from this page.

## 0.2.0

> **Compact, roomier, and Mira remembers 📓**

A focused follow-up to v0.1.0: a dense 1-page template, a more flexible workspace, and a private Notebook so Mira stops asking you the same background twice.

### What's new

#### 4th template — Compact (Jake's Resume)

- New **Compact** template based on [Jake's Resume on Overleaf](https://www.overleaf.com/latex/templates/jakes-resume/syzfjbzwjncs) — centered serif header, ruled small-caps sections, tight bullets, inline skills, `9mm 12mm 10mm` page padding.
- Built for the 1-page constraint: `10.5–11px` type, `1.35` leading, two-line entries (title/company + date), respects the same per-job visibility / order / overrides as the other templates.
- Now 4 templates: **Modern / Classic / Minimal / Compact**, all with 1/2-column and per-job style.

#### Workspace — collapsible rail + resizable split

- **Collapse the profile rail** — chevron button hides the left Job List to give the two panes more room. Persists in `localStorage` (`rt:railCollapsed`).
- **Draggable divider** between the two panes — drag, double-click to reset to 50/50, or nudge with arrow keys. Clamped `20–80%`, persisted as `rt:splitPct`. Stacks vertically on mobile as before.
- Both pane switcher popovers now `start-align` (fixes clipping on the right pane).

#### Mira — Private Notebook + Answer-Sheet guidance

##### Notebook (local-only, never exported)

- New **Notebook** pane (`notes` view) — user-titled markdown notes stored on `MasterResume.notes` (`id / title / body / updatedAt`, `120` / `8000` char limits). Create / edit / delete in the UI, autosaves on change.
- **Index-only injection** — every job prompt now includes `Notebook: N notes — title | title | …` plus a nudge to check `list_notes` / `search_notes` / `read_note` before asking the user to repeat background. Full bodies stay behind `read_note` (`NOTE_BODY_CHARS: 4000`).
- **6 new agent tools:** `list_notes` (index + 120-char previews), `read_note` (by `id` or exact `title`), `search_notes` (full-text with `…snippet…`), `save_note` (upsert by `id` else exact `title`, never invents), `patch_note` (exact-phrase `search→replace`, refuses on 0 or 2+ matches so Mira narrows the string), `delete_note`. Shared pure helper `patchNoteInList` for panel + agent.
- Notes survive import/export/migration via `normalizeNotes` and are excluded from preview/PDF.

##### New manual — `resume-answer-sheet`

- Includes 4-step method: `① Inventory (from self) → ② Requirements (from JD) → ③ Translate-trim → ④ Assemble-check`, bullet formula `Verb + method/tool + quantified result`, 5 self-checks (30s retell, name-cover, company-swap, numbers, deletion), and a diagnosis table.
- Mira reads it when the user is/likely is a student/new-grad or the resume shows classic pitfalls (archive-style listing, no numbers, one-size-fits-all). Prompt now notes notes are user-editable and asks Mira to clarify contradictions.

#### Branding & polish

- **App icons** — `ResumeStackIcon` / `ResumeStackIconSmall` in header (`28px`), favicons (`16/32/svg`), `apple-touch-icon`, `icon-192/512`, `icon.icns`/`icon.ico`, `site.webmanifest`, Electron bundle icons.
- **External links** — GitHub button now calls `shell.openExternal` via `window.electronAPI.openExternal` on desktop (validated `http(s)` in `electron/main.ts`) so it never navigates the app window; falls back to `window.open` on web.
- **Print fix** — `#panes` / `.pane-col` forced to `display:block`, `gap:0`, `box-shadow:none` in `@media print` — fixes the `gap-6` white strip that pushed the resume onto a second page at print width (~794px).
- **Release workflow** — drops `release/builder-debug.yml` from artifacts.

### Data & compatibility

- `MasterResume` now has `notes: MemoryNote[]`. `normalizeWorkspace` migrates old workspaces (empty array if missing, dedupes `id`, trims limits). No breaking change — existing `.json` imports keep working.

### Downloads

| Platform              | File                          |
| --------------------- | ----------------------------- |
| macOS (Apple Silicon) | Resume Tailor-0.2.0-arm64.dmg |
| Windows               | Resume Tailor Setup 0.2.0.exe |
| Linux                 | Resume Tailor-0.2.0.AppImage  |

> [!important]
> Same as v0.1.0 — **please read before applying anywhere**
>
> - Fair use / honest by design still applies — everything you export must be true and interview-defensible.
> - GenAI policy — check university/employer rules first; verify every Mira suggestion.
> - Notebook is private by design — stored locally (IndexedDB / SQLite), never included in resume/letter PDFs.

### Known limitations (unchanged)

- Desktop builds are unsigned: macOS Gatekeeper / Windows SmartScreen will warn on first launch (right-click → Open).
- macOS build is Apple Silicon only; Intel/universal binary planned.
- No in-app auto-update yet — grab new versions from this page.

## 0.1.0

> **First release 🎉**

### What's inside

#### Core

- Master resume + one profile per job: each job keeps its own visible items and order, per-item overrides, title, summary, and visual style
- Live A4 preview with 3 templates (Modern, Classic, Minimal), 1/2-column layout, per-job style, sections panel with custom sections (Certifications, Languages, …)
- Structured cover letters with independent styling, live preview, and separate PDF export
- PDF export with crisp selectable text (print-to-PDF on web, direct save on desktop)

#### Mira, the tailoring agent (BYOK)

- Per-job chat with threaded, retryable conversations
- Attach the posting PDF — suggestions stay grounded in the JD
- Drafts bullet rewrites, titles, summaries, and cover letters as the same overrides you'd make by hand
- Honest by design: asks for evidence, never invents experience, flags gaps you don't meet
- Bring your own API key — stored in the OS keychain on desktop, session memory on web

**Private by design** — workspace auto-saves locally (IndexedDB / SQLite), import/export for moving between machines, light/dark workspace.

### Downloads

| Platform              | File                          |
| --------------------- | ----------------------------- |
| macOS (Apple Silicon) | Resume Tailor-0.1.0-arm64.dmg |
| Windows               | Resume Tailor Setup 0.1.0.exe |
| Linux                 | Resume Tailor-0.1.0.AppImage  |

> [!important]
> **Please read before applying anywhere**
>
> - Fair use: everything you export must be true and interview-defensible. The app shows the full terms on first launch.
> - GenAI policy: check your university/employer rules first — if AI use is banned, don't use Mira. Where allowed, verify every suggestion; models hallucinate, and you own every line.
> - Sample data: the built-in Bob Smith workspace is placeholder content — replace it with your history.

### Known limitations

- Desktop builds are unsigned: macOS Gatekeeper / Windows SmartScreen will warn on first launch (right-click → Open, or equivalent).
- macOS build is Apple Silicon only in this release; Intel Mac support (universal binary) is planned.
- No in-app auto-update yet — grab new versions from this page.
