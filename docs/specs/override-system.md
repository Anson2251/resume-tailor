# Override System Specification

**Status:** Implemented  
**Primary crates:** `crates/core` (`model.rs`, `resolve.rs`, `order.rs`, `actions.rs`), `crates/store` (`workspace.rs`)

---

## 1. Purpose & Design Goals

Resume Tailor stores **one canonical Master resume** and represents every application batch (**Pulse**) and job application (**Job**) as a **sparse override layer** rather than a detached copy.

The override system guarantees:

1. **Live propagation:** Edits to Master immediately flow to every Pulse and Job that does not explicitly override the edited field.
2. **Isolation:** Tailoring a Job never mutates Master or sibling Jobs.
3. **Minimal diff representation:** Overrides equal to their inherited value are dropped automatically; ordering overrides store only the shortest priority prefix.
4. **Orthogonal concerns:** Content overrides, ordering, visibility, section settings, and visual style resolve independently.
5. **Traceability:** Every resolved field and style property carries a `ValueSource` annotation (`Master`, `Pulse`, or `Job`).

---

## 2. Three-Layer Model

```mermaid
flowchart LR
    M["Master (master.toml)"] --> P["Pulse (pulse.toml)"]
    P --> J["Job (job.toml + jd.md + letter.md + additional.typ)"]
    J --> ER["EffectiveResume"]
    J --> EL["EffectiveLetter"]
    J --> EA["EffectiveAdditional"]
```

| Layer | Storage | Owns |
| --- | --- | --- |
| **Master** | `master.toml` | Canonical `Contact` (shared everywhere, no overrides), `default_title`, `default_summary`, canonical items (`experience`, `projects`, `education`, `skills`, `custom_sections`), full `Layout`, and `LetterDefaults`. |
| **Pulse** | `<pulse>/pulse.toml` | Sparse `LayoutPatch` and sparse `LetterStylePatch` shared across all jobs in that pulse. |
| **Job** | `<pulse>/<handle>/job.toml` + sibling files | `Posting`, `jd.md`, `Tailoring` (`title`, `summary`, `credential_line`), copy-on-write `Overrides`, sparse `LayoutPatch`, `Letter` (`letter.md` + `LetterStylePatch`), `AdditionalMaterials` (`additional.typ` + `heading`), and immutable `snapshots/`. |

There is no Pulse-level content override layer. Content overrides exist only on `Scope::Job`.

---

## 3. Data Types & Precedence

### 3.1 Provenance Annotation

```rust
pub enum ValueSource {
    Master,
    Pulse,
    Job,
}

pub struct Annotated<T> {
    pub value: T,
    pub source: ValueSource,
}
```

For any scalar field resolved across `(base, pulse?, job?)`, precedence is strictly:

```text
Job > Pulse > Master
```

### 3.2 Resolution Matrix by Document

| Document | Resolver | Property | Inheritance Chain |
| --- | --- | --- | --- |
| **Resume** | `resolve_resume` | `contact` | Master only (no overrides) |
| | | `title`, `summary` | `job.tailoring` → `master.default_*` |
| | | `style` (`template`, `accent`, `font`, `columns`, `density`, `paper`) | `job.layout` → `pulse.layout` → `master.layout` |
| | | `section_order` | `job.layout` → `pulse.layout` → `master.layout` → canonical section list |
| | | `section_settings` (`title`, `visible`, `direction`) | `job.layout` → `pulse.layout` → `master.layout` → `SectionProps::default()` |
| | | `item_order` (per section) | `job.layout` → `pulse.layout` → `master.layout` → Master array order |
| | | `hidden` (per section) | `master.layout.hidden` ⊕ `pulse.layout.{hide,show}` ⊕ `job.layout.{hide,show}` |
| | | item fields | `job.overrides.items[item_id][field]` → Master item field |
| **Cover Letter** | `resolve_letter` | `sender` | Master `contact` only |
| | | `style` (`template`, `accent`, `font`, `density`, `paper`) | `job.letter.style` → `pulse.letter_style` → `master.letter_defaults` |
| | | `signoff`, `show_re_line` | `job.letter` → `master.letter_defaults` |
| | | `credential_line` | `job.tailoring.credential_line` → first visible Master `education` entry |
| **Additional Materials** | `resolve_additional` | `sender` | Master `contact` only |
| | | `accent`, `density`, `paper` | Resolved Resume `style` (`job.layout` → `pulse.layout` → `master.layout`) |
| | | `font` | Resolved Cover Letter `style` (`job.letter.style` → `pulse.letter_style` → `master.letter_defaults`) |
| | | `heading`, `body` | Job-local (`job.additional`, persisted in `job.toml` and `additional.typ`) |

---

## 4. Copy-on-Write Field Overrides

Item overrides are stored in `Job::overrides`:

```rust
pub struct Overrides {
    pub items: BTreeMap<ItemId, BTreeMap<String, String>>,
}
```

### 4.1 Whole-Field Semantics
- Overrides are keyed by stable `ItemId` and exact field name (e.g., `role`, `company`, `bullets`, `details`, `items`, `body`).
- Editing one field of an item overrides **only that field**; every other field continues inheriting live from Master.
- `Scope::Pulse` rejects `Action::SetItemField` with `CoreError::UnknownField`.

### 4.2 Auto-Drop Invariant
When `Action::SetItemField` runs at `Scope::Job` with `value`:
- If `value == master_value`, the override entry is removed (and if the item's map becomes empty, the item key is removed from `overrides.items`).
- Same invariant applies to `Action::SetResumeHeader` for `title` and `summary`.

### 4.3 Revert & Promote
- **Use master (`Action::ResetItemField`):** Drops a job's override for one field, or all fields of `item_id` when `field: None`.
- **Apply to master (`Action::PromoteOverrideToMaster`):** Writes the job's override value into Master, then removes the now-redundant override from that job. Other jobs that inherit the field update immediately; other jobs with their own override remain unchanged.

### 4.4 Impact Analysis
Before mutating Master in `Action::SetItemField`, `compute_item_field_impact(ws, item_id, field)` computes:

```rust
pub struct ImpactReport {
    pub inheriting_jobs: Vec<(String, String)>, // Will change
    pub overriding_jobs: Vec<(String, String)>, // Unchanged
}
```

### 4.5 Delete Pruning
When `Action::RemoveItem` or `Action::RemoveCustomSection` runs on Master, the same transaction prunes all references to removed IDs from:
- `master.layout.{item_order, hidden, section_order, section_settings}`
- Every pulse's `layout.{item_order, hide, show, section_order, section_settings}`
- Every job's `layout.{item_order, hide, show, section_order, section_settings}` and `overrides.items`

---

## 5. Ordering Overrides (Priority Prefix Compaction)

Ordering is strictly independent from visibility.

### 5.1 Resolution (`resolve_order`)
Given an `inherited` list and an optional `patch` prefix:
1. Emit valid items from `patch` in order (deduplicated; unknown/deleted IDs ignored).
2. Append every remaining item from `inherited` in its inherited order.

**Invariant:** Omitting an ID from `patch` can **never** hide or drop it.

### 5.2 Compaction (`compact_order`)
When writing an order override for a target permutation `target` relative to `inherited`, the engine computes the **shortest** prefix `P` such that:

```text
resolve_order(inherited, Some(P)) == target
```

If `target == inherited`, `compact_order` returns `None` and removes the override completely.

Examples:
- `inherited = [A, B, C, D]`, `target = [C, A, B, D]` → stored prefix `Some([C])`
- `inherited = [A, B, C, D]`, `target = [A, D, B, C]` → stored prefix `Some([A, D])`
- `inherited = [A, B, C, D]`, `target = [A, B, C, D]` → `None` (override dropped)

### 5.3 Relative Moves
`MovePosition<T>` supports `Top`, `Bottom`, `Before(T)`, and `After(T)`. Moves apply to the currently resolved order and then persist via `compact_order`.

---

## 6. Visibility Overrides

Visibility is resolved per section by `resolve_hidden_items`:

1. Start from `master.layout.hidden[section]`.
2. For `pulse` then `job`:
   - Insert every ID in `patch.hide[section]` into the hidden set.
   - Remove every ID in `patch.show[section]` from the hidden set.

Because Master tracks `hidden` (opt-in defaults), new Master items created with `hidden_by_default: false` automatically appear across all existing Jobs. Items created with `hidden_by_default: true` stay hidden everywhere until explicitly enabled via `show_items` at Pulse or Job scope.

All items (visible and hidden) remain present in `EffectiveSection::items` with `visible: bool` so editors and agents can inspect and toggle hidden entries without losing them.

---

## 7. Snapshots & Immutability

`Action::FinaliseJob` captures an immutable `Snapshot` containing:
- Full resolved `EffectiveResume` and `EffectiveLetter`
- `TemplateProvenance` (for `Custom` templates, embeds the full `.typ` source)
- Timestamp and optional label

Subsequent edits to Master, Pulse, Job, or template files never mutate an existing Snapshot. `Action::RestoreSnapshot` restores tailoring, letter body, and item overrides by diffing snapshot values against the **current** Master (automatically dropping any field that already matches Master).
