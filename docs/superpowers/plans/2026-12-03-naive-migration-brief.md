# Naive UI migration brief (0.3.0 Phase U)

Read `docs/superpowers/specs/2026-10-19-v03-0-design.md` §4 for the design. This file is
the execution contract for the parallel migration.

## Foundation already landed

- `naive-ui@2.45.3` is installed.
- `src/theme/tokens.ts` (light/dark `GlobalThemeOverrides`), `src/theme/useTheme.ts`
  (shared theme ref), and `src/components/AppThemeProvider.vue` exist.
- `src/main.ts` mounts `AppThemeProvider`, which wraps `App` in `NConfigProvider`,
  `NGlobalStyle`, `NDialogProvider`, and `NMessageProvider`.
- The review page, templates, print CSS, Electron title-bar CSS, `src/style.css`,
  `package.json`, and the lockfile are **not** part of your task.

## File ownership (do not edit outside your set)

| Agent            | Owned files                                                                                                                       |
| ---------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| app-shell        | `src/App.vue`                                                                                                                     |
| settings         | `src/components/SettingsPage.vue`                                                                                                 |
| job-list         | `src/components/JobList.vue`                                                                                                      |
| agent-dialogs    | `src/components/AgentPanel.vue`, `src/components/DialogHost.vue`                                                                  |
| panels           | `src/components/NotebookPanel.vue`, `src/components/SearchPanel.vue`, `src/components/JDViewer.vue`, `src/components/FormNav.vue` |
| forms            | `src/components/ResumeForm.vue`, `src/components/CoverLetterForm.vue`, `src/components/RepeatableList.vue`                        |
| preview-toolbars | `src/components/ResumePreview.vue`, `src/components/LetterPreview.vue` (toolbars only)                                            |

If a change seems to require another file, stop and report it instead of editing that
file.

## Hard rules

- Preserve every public prop, emit, `defineModel`, and parent contract. Parents and
  sibling components still use the old APIs.
- Preserve behavior: state, local persistence, watchers, keyboard handlers, disabled
  states, dialogs, focus behavior, `aria-*`, `title`, `data-*`, and event payloads.
- Preserve the review surface exactly: never touch the `.resume-page` subtree, the
  template components, `print-area`, `no-print`, `@page`, paper sizing, or the
  accent/font inline styles. Preview agents migrate only the toolbar above the page.
- Keep layout classes on wrapper `<div>`/`<section>` elements. Do not style Naive
  internals with Tailwind; use Naive props, slots, `theme-overrides`, and wrapper
  layout.
- Remove the `flowbite-vue` imports from your files when done. Do not remove the global
  Flowbite deps/CSS; that is the root's U4 step.
- Do not import Naive CSS. It is CSS-in-JS; components are imported from `naive-ui`.
- Do not run `pnpm install`, `git commit`, `pnpm format`, a dev server, Chrome/Chromium,
  Chrome DevTools MCP, Playwright, or any other browser self-test. The user reserves
  browser/UI/print smoke for the root. Do not run a repo-wide formatter over files you
  do not own.
- Do not create shared components. If a composite repeats inside your files, keep it
  local to your set.

## Component mapping

| Flowbite                      | Naive                                              |
| ----------------------------- | -------------------------------------------------- |
| `FwbButton`, `FwbButtonGroup` | `NButton`, `NButtonGroup` (or a flex wrapper)      |
| `FwbInput`, `FwbTextarea`     | `NInput` (`type="textarea"` for textarea)          |
| `FwbSelect`                   | `NSelect`                                          |
| `FwbDropdown`                 | `NPopover` for rich content, `NDropdown` for menus |
| `FwbModal`                    | `NModal` (`preset="card"`), or `useDialog()`       |
| `FwbTooltip`                  | `NTooltip`                                         |
| `FwbToggle`                   | `NSwitch`                                          |
| `FwbCheckbox`                 | `NCheckbox`                                        |
| `FwbFileInput`                | `NUpload` / `NUploadDragger`                       |
| `FwbCard`                     | `NCard` or a plain wrapper div                     |
| `FwbBadge`                    | `NTag` / `NBadge`                                  |
| `FwbAutocomplete`             | `NAutoComplete`                                    |

## Prop cheat sheet

- `NInput`: `v-model:value` (not `v-model`), `size="small" | "medium"`, `clearable`,
  `type="textarea"`, `:autosize`, `#prefix`/`#suffix` slots.
- `NSelect`: `v-model:value`, `:options="[{ label, value }]"`, `size`, `clearable`,
  `placeholder`.
- `NSwitch`: `v-model:value` (boolean), `size="small"`.
- `NCheckbox`: `v-model:checked` (boolean).
- `NModal`: `v-model:show`, `preset="card"`, `:title`, `#header`, `#footer`,
  `:style="{ width: '...' }"`, `@update:show`. Do not use `v-if` on the modal; bind
  `:show`.
- `NPopover`: `trigger="click"`/`"hover"`, `placement="bottom-start" | "top-start" |
"left-start"`, `:show-arrow="false"`, `#trigger`, default slot.
- `NDropdown`: `:options`, `trigger="click"`, `@select`; use for menus, not rich panels.
- `NTooltip`: `#trigger`, `placement`.
- `NButton`: `size="tiny" | "small" | "medium"`, `type="primary" | "error" |
"warning" | "success" | "info" | "default"`, `secondary`/`tertiary`/`quaternary`,
  `strong`, `circle`, `loading`, `disabled`, `#icon`. Flowbite `outline` → `secondary`
  or `tertiary`; `color="alternative"` → `secondary`; `color="red"` → `type="error"`.
- `NUpload`: `:default-upload="false"`, `:show-file-list="false"`, `accept`, `@change`
  (`({ file }) => file.file`), or `NUploadDragger` for a dropzone.
- `NAutoComplete`: `v-model:value`, `:options`, `@select`.
- `NCard`: `size="small"`, `:bordered="false"`; keep outer layout classes.
- `NTag`: `size="small"`, `:bordered="false"`, `type`.

## Verification

- Format only your files: `pnpm exec prettier --write <your files>`.
- Run `pnpm typecheck`. Other agents are editing concurrently, so unrelated errors may
  appear; report only errors that name your files and fix those. Do not edit outside
  your set to silence them.
- Report: files changed, Flowbite components replaced, any behavior/layout decisions,
  residual `Fwb*` usage, typecheck notes. No commit.
