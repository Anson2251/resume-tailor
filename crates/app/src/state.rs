use resume_tailor_core::*;
use resume_tailor_mcp::{decode_id, dispatch_tool, ActivityEvent, IpcRequest, IpcResponse};
use resume_tailor_render::RenderEngine;
use resume_tailor_store::{TemplateStore, WorkspaceStore};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Where the LLM agent is currently reading or tailoring in the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpFocusTarget {
    Master {
        item_id: Option<String>,
        section_id: Option<String>,
        field: Option<String>,
    },
    JobResume {
        pulse: String,
        handle: String,
        item_id: Option<String>,
        section_id: Option<String>,
        field: Option<String>,
    },
    JobLetter {
        pulse: String,
        handle: String,
    },
    JobAdditional {
        pulse: String,
        handle: String,
    },
    JobJd {
        pulse: String,
        handle: String,
    },
    Notes,
    Templates,
    Pulse {
        pulse: String,
    },
}

/// Live snapshot of the most recent MCP client / LLM tailoring activity.
#[derive(Debug, Clone)]
pub struct McpAgentStatus {
    pub last_tool: String,
    pub label: String,
    pub target: Option<McpFocusTarget>,
    pub updated_at: Instant,
    pub seq: u64,
}

impl McpAgentStatus {
    /// Consider the LLM actively tailoring if an MCP call arrived within the last 20 seconds.
    pub fn is_active(&self) -> bool {
        self.updated_at.elapsed() < Duration::from_secs(20)
    }
}

/// Spectrum-sorted default resume accent colors: rich, dignified editorial tones (dark enough
/// for crisp contrast on white paper, clearly chromatic without being neon), ordered
/// Red -> Rust -> Bronze -> Forest -> Teal -> Navy -> Indigo -> Plum -> Slate.
pub const DEFAULT_ACCENT_PALETTE: &[&str] = &[
    "#8f1d2c", // Deep Crimson
    "#9a3e1c", // Burnt Sienna
    "#8c6216", // Rich Bronze
    "#1f704c", // Forest Emerald
    "#12767d", // Deep Teal
    "#1d4d85", // Classic Navy
    "#3d3994", // Deep Indigo
    "#6e2b7a", // Rich Plum
    "#3f444d", // Slate Charcoal
];

/// Shared single-owner application state accessed by both the GPUI workbench and the embedded `IpcServer`.
pub struct AppState {
    pub workspace: Workspace,
    pub store: WorkspaceStore,
    pub template_store: TemplateStore,
    pub engine: RenderEngine,
    pub activity_log: Vec<ActivityEvent>,
    pub mcp_status: Option<McpAgentStatus>,
    pub accent_palette: Vec<String>,
    accent_palette_path: PathBuf,
    pub version: u64,
}

impl AppState {
    pub fn open_or_init(workspace_dir: PathBuf, templates_dir: PathBuf) -> Result<Self, String> {
        let store = WorkspaceStore::new(workspace_dir);
        let (_, mut workspace) = store.init().map_err(|e| e.to_string())?;
        if workspace.master.contact.full_name.is_empty() && workspace.jobs.is_empty() {
            seed_sample_workspace(&mut workspace);
            let _ = store.save_workspace(&workspace);
        }
        let accent_palette_path = templates_dir
            .parent()
            .unwrap_or(&templates_dir)
            .join("accent_colors.json");
        let accent_palette = load_accent_palette(&accent_palette_path);
        let template_store = TemplateStore::new(templates_dir);
        let engine = RenderEngine::new(Some(template_store.clone()));
        Ok(Self {
            workspace,
            store,
            template_store,
            engine,
            activity_log: Vec::new(),
            mcp_status: None,
            accent_palette,
            accent_palette_path,
            version: 1,
        })
    }

    pub fn add_accent_color(&mut self, hex: String) {
        let norm = normalize_hex_color(&hex);
        if let Some(clean) = norm {
            if !self
                .accent_palette
                .iter()
                .any(|c| c.eq_ignore_ascii_case(&clean))
            {
                self.accent_palette.push(clean);
                save_accent_palette(&self.accent_palette_path, &self.accent_palette);
                self.version += 1;
            }
        }
    }

    pub fn remove_accent_color(&mut self, hex: &str) {
        if self.accent_palette.len() <= 1 {
            return;
        }
        let before = self.accent_palette.len();
        self.accent_palette
            .retain(|c| !c.eq_ignore_ascii_case(hex));
        if self.accent_palette.len() != before {
            save_accent_palette(&self.accent_palette_path, &self.accent_palette);
            self.version += 1;
        }
    }

    pub fn reset_accent_palette(&mut self) {
        self.accent_palette = DEFAULT_ACCENT_PALETTE
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        save_accent_palette(&self.accent_palette_path, &self.accent_palette);
        self.version += 1;
    }

    pub fn apply_action(&mut self, action: Action) -> Result<ApplyOutcome, CoreError> {
        let fs_op = match &action {
            Action::RenamePulse { old_name, new_name } => {
                Some((Some(old_name.clone()), Some(new_name.trim().to_string())))
            }
            Action::DeletePulse { name } => Some((Some(name.clone()), None)),
            _ => None,
        };
        let out = apply(&mut self.workspace, action)?;
        if let Some((Some(old), new_opt)) = fs_op {
            let old_dir = self.store.pulse_dir(&old);
            if old_dir.exists() {
                match new_opt {
                    Some(new) if !new.is_empty() && new != old => {
                        let new_dir = self.store.pulse_dir(&new);
                        let _ = std::fs::rename(old_dir, new_dir);
                    }
                    None => {
                        let _ = std::fs::remove_dir_all(old_dir);
                    }
                    _ => {}
                }
            }
        }
        let _ = self.store.save_workspace(&self.workspace);
        self.version += 1;
        Ok(out)
    }

    pub fn handle_ipc(&mut self, req: IpcRequest) -> IpcResponse {
        let (target, label) = infer_mcp_focus(&req.tool, &req.arguments);
        let next_seq = self.mcp_status.as_ref().map_or(1, |s| s.seq + 1);
        let prev_target = self.mcp_status.as_ref().and_then(|s| s.target.clone());
        self.mcp_status = Some(McpAgentStatus {
            last_tool: req.tool.clone(),
            label: label.clone(),
            target: target.or(prev_target),
            updated_at: Instant::now(),
            seq: next_seq,
        });

        let pretty_args = serde_json::to_string_pretty(&req.arguments).ok();

        match dispatch_tool(
            &mut self.workspace,
            &self.store,
            &self.engine,
            Some(&self.template_store),
            &req.tool,
            &req.arguments,
        ) {
            Ok(val) => {
                // If `add_item` auto-generated an ID, refine the focus target to that new item.
                if req.tool == "add_item" {
                    if let Some(id) = val.get("id").and_then(Value::as_str) {
                        if let Some(st) = &mut self.mcp_status {
                            st.target = Some(McpFocusTarget::Master {
                                item_id: Some(decode_id(id)),
                                section_id: req
                                    .arguments
                                    .get("section")
                                    .and_then(Value::as_str)
                                    .map(ToString::to_string),
                                field: None,
                            });
                        }
                    }
                }
                self.version += 1;
                self.activity_log.push(ActivityEvent {
                    tool: req.tool.clone(),
                    summary: label,
                    ok: true,
                    arguments: pretty_args,
                    error: None,
                });
                if self.activity_log.len() > 50 {
                    self.activity_log.remove(0);
                }
                IpcResponse {
                    id: req.id,
                    ok: true,
                    result: Some(val),
                    error: None,
                }
            }
            Err(err) => {
                self.activity_log.push(ActivityEvent {
                    tool: req.tool.clone(),
                    summary: label,
                    ok: false,
                    arguments: pretty_args,
                    error: Some(err.clone()),
                });
                if self.activity_log.len() > 50 {
                    self.activity_log.remove(0);
                }
                IpcResponse {
                    id: req.id,
                    ok: false,
                    result: None,
                    error: Some(err),
                }
            }
        }
    }
}

fn infer_mcp_focus(tool: &str, args: &Value) -> (Option<McpFocusTarget>, String) {
    let str_arg = |k: &str| args.get(k).and_then(Value::as_str).map(ToString::to_string);
    let decoded_item = str_arg("item_id")
        .or_else(|| {
            args.get("item_ids")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .map(ToString::to_string)
        })
        .map(|s| decode_id(&s));
    let section_id = str_arg("section_id").or_else(|| str_arg("section"));

    let field_name = str_arg("field");

    let scope_target = |item_id: Option<String>,
                        sec_id: Option<String>,
                        field: Option<String>|
     -> Option<McpFocusTarget> {
        let scope = args.get("scope")?;
        match scope.get("kind").and_then(Value::as_str) {
            Some("master") => Some(McpFocusTarget::Master {
                item_id,
                section_id: sec_id,
                field,
            }),
            Some("job") => {
                let pulse = scope.get("pulse").and_then(Value::as_str)?.to_string();
                let handle = scope.get("handle").and_then(Value::as_str)?.to_string();
                Some(McpFocusTarget::JobResume {
                    pulse,
                    handle,
                    item_id,
                    section_id: sec_id,
                    field,
                })
            }
            Some("pulse") => {
                let pulse = scope.get("pulse").and_then(Value::as_str)?.to_string();
                Some(McpFocusTarget::Pulse { pulse })
            }
            _ => None,
        }
    };

    let target = match tool {
        "get_master" => Some(McpFocusTarget::Master {
            item_id: None,
            section_id: None,
            field: None,
        }),
        "set_contact" => Some(McpFocusTarget::Master {
            item_id: None,
            section_id: Some("contact".to_string()),
            field: None,
        }),
        "add_item" => Some(McpFocusTarget::Master {
            item_id: str_arg("id").map(|s| decode_id(&s)),
            section_id,
            field: None,
        }),
        "set_resume_header" => {
            let (sec, fld) =
                if args.get("summary").is_some() || args.get("reset_summary").is_some() {
                    (Some("summary".to_string()), Some("summary".to_string()))
                } else if args.get("title").is_some() || args.get("reset_title").is_some() {
                    (Some("contact".to_string()), Some("title".to_string()))
                } else {
                    (None, None)
                };
            scope_target(None, sec, fld)
        }
        "set_item_field"
        | "move_item"
        | "move_section"
        | "set_section_settings"
        | "set_layout_style"
        | "set_item_order"
        | "reset_item_order"
        | "show_items"
        | "hide_items" => scope_target(decoded_item, section_id, field_name),
        "reset_item_field" | "promote_override_to_master" | "get_effective_resume"
        | "finalise_job" | "list_snapshots" => {
            match (str_arg("pulse"), str_arg("handle")) {
                (Some(pulse), Some(handle)) => Some(McpFocusTarget::JobResume {
                    pulse,
                    handle,
                    item_id: decoded_item,
                    section_id: None,
                    field: field_name,
                }),
                _ => None,
            }
        }
        "create_job" => match (str_arg("pulse"), str_arg("handle")) {
            (Some(pulse), Some(handle)) => Some(McpFocusTarget::JobResume {
                pulse,
                handle,
                item_id: None,
                section_id: None,
                field: None,
            }),
            _ => None,
        },
        "set_letter" | "patch_letter" => match (str_arg("pulse"), str_arg("handle")) {
            (Some(pulse), Some(handle)) => Some(McpFocusTarget::JobLetter { pulse, handle }),
            _ => None,
        },
        "get_additional" | "set_additional" | "patch_additional" => {
            match (str_arg("pulse"), str_arg("handle")) {
                (Some(pulse), Some(handle)) => Some(McpFocusTarget::JobAdditional { pulse, handle }),
                _ => None,
            }
        }
        "get_jd" | "set_jd" => match (str_arg("pulse"), str_arg("handle")) {
            (Some(pulse), Some(handle)) => Some(McpFocusTarget::JobJd { pulse, handle }),
            _ => None,
        },
        "export_pdf" => match (str_arg("pulse"), str_arg("handle")) {
            (Some(pulse), Some(handle)) => match str_arg("kind").as_deref() {
                Some("letter") => Some(McpFocusTarget::JobLetter { pulse, handle }),
                Some("additional") => Some(McpFocusTarget::JobAdditional { pulse, handle }),
                _ => Some(McpFocusTarget::JobResume {
                    pulse,
                    handle,
                    item_id: None,
                    section_id: None,
                    field: None,
                }),
            },
            _ => None,
        },
        "render_preview" => {
            let kind = str_arg("kind");
            let is_letter = kind.as_deref() == Some("letter");
            let is_additional = kind.as_deref() == Some("additional");
            if let Some(t) = scope_target(None, None, None) {
                if is_letter {
                    if let McpFocusTarget::JobResume { pulse, handle, .. } = t {
                        Some(McpFocusTarget::JobLetter { pulse, handle })
                    } else {
                        Some(t)
                    }
                } else if is_additional {
                    if let McpFocusTarget::JobResume { pulse, handle, .. } = t {
                        Some(McpFocusTarget::JobAdditional { pulse, handle })
                    } else {
                        Some(t)
                    }
                } else {
                    Some(t)
                }
            } else if let (Some(pulse), Some(handle)) = (str_arg("pulse"), str_arg("handle")) {
                if is_letter {
                    Some(McpFocusTarget::JobLetter { pulse, handle })
                } else if is_additional {
                    Some(McpFocusTarget::JobAdditional { pulse, handle })
                } else {
                    Some(McpFocusTarget::JobResume {
                        pulse,
                        handle,
                        item_id: None,
                        section_id: None,
                        field: None,
                    })
                }
            } else {
                Some(McpFocusTarget::Master {
                    item_id: None,
                    section_id: None,
                    field: None,
                })
            }
        }
        "list_notes" | "set_note" => Some(McpFocusTarget::Notes),
        "list_templates" => Some(McpFocusTarget::Templates),
        "create_pulse" => str_arg("name").map(|pulse| McpFocusTarget::Pulse { pulse }),
        "list_jobs" => str_arg("pulse").map(|pulse| McpFocusTarget::Pulse { pulse }),
        _ => None,
    };

    let label = match &target {
        Some(McpFocusTarget::Master { .. }) => "Master Resume".to_string(),
        Some(McpFocusTarget::JobResume { pulse, handle, .. }) => format!("{pulse} / {handle}"),
        Some(McpFocusTarget::JobLetter { handle, .. }) => format!("Letter · {handle}"),
        Some(McpFocusTarget::JobAdditional { handle, .. }) => format!("Additional · {handle}"),
        Some(McpFocusTarget::JobJd { handle, .. }) => format!("JD · {handle}"),
        Some(McpFocusTarget::Notes) => "Notes".to_string(),
        Some(McpFocusTarget::Templates) => "Templates".to_string(),
        Some(McpFocusTarget::Pulse { pulse }) => pulse.clone(),
        None => tool.to_string(),
    };

    (target, label)
}

/// Human-readable display name for an MCP tool ID shown in the status bar, activity log,
/// and editor live-focus badges. Unknown IDs fall back to Title Case.
pub fn tool_display_name(tool: &str) -> std::borrow::Cow<'static, str> {
    use std::borrow::Cow;
    let label = match tool {
        // Workspace & Discovery
        "list_pulses" => "List Pulses",
        "list_jobs" => "List Jobs",
        "get_master" => "Read Master Resume",
        "get_effective_resume" => "Read Job Resume",
        "get_jd" => "Read Job Description",
        "get_additional" => "Read Additional Materials",
        "list_snapshots" => "List Snapshots",
        "list_notes" => "List Notes",
        "list_templates" => "List Templates",
        "list_manuals" => "List Manuals",
        "read_manual" => "Read Manual",
        // Creating & Job Documents
        "create_pulse" => "Create Pulse",
        "create_job" => "Create Job",
        "set_jd" => "Update Job Description",
        "set_letter" => "Update Cover Letter",
        "patch_letter" => "Patch Cover Letter",
        "set_additional" => "Update Additional Materials",
        "patch_additional" => "Patch Additional Materials",
        "set_note" => "Save Note",
        // Resume Content
        "set_contact" => "Update Contact Info",
        "set_resume_header" => "Update Resume Header",
        "add_item" => "Add Resume Entry",
        "set_item_field" => "Edit Resume Entry",
        "reset_item_field" => "Reset Entry to Master",
        "promote_override_to_master" => "Promote Edit to Master",
        // Order, Visibility & Layout
        "move_item" => "Reorder Entry",
        "move_section" => "Reorder Section",
        "set_item_order" => "Set Entry Order",
        "reset_item_order" => "Reset Entry Order",
        "show_items" => "Show Entries",
        "hide_items" => "Hide Entries",
        "set_section_settings" => "Update Section Settings",
        "set_layout_style" => "Update Layout Style",
        // Verification, Export & History
        "validate_field" => "Validate Markup",
        "render_preview" => "Render Preview",
        "export_pdf" => "Export PDF",
        "finalise_job" => "Save Snapshot",
        _ => {
            let titled = tool
                .split(['_', '-'])
                .filter(|s| !s.is_empty())
                .map(|word| {
                    let mut chars = word.chars();
                    match chars.next() {
                        Some(first) => {
                            let mut out = first.to_uppercase().to_string();
                            out.push_str(chars.as_str());
                            out
                        }
                        None => String::new(),
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            return Cow::Owned(if titled.is_empty() {
                tool.to_string()
            } else {
                titled
            });
        }
    };
    Cow::Borrowed(label)
}

pub type SharedAppState = Arc<Mutex<AppState>>;

/// Build a rich sample showcase workspace (Bob Smith) demonstrating every resume & cover letter
/// capability: custom contact fields, multi-paragraph summary, section-level 2-column row layouts,
/// Typst rich markup, custom sections, and a full cover letter with recipient, Re: line, and bullets.
pub fn sample_showcase_workspace() -> Workspace {
    let mut ws = Workspace::default();
    seed_sample_workspace(&mut ws);
    ws
}

fn seed_sample_workspace(ws: &mut Workspace) {
    ws.master.contact = Contact {
        full_name: "Bob Smith".into(),
        email: "bob.smith@example.com".into(),
        phone: "+33 6 12 34 56 78".into(),
        location: "Paris, France".into(),
        website: "bobsmith.example.com".into(),
        linkedin: "linkedin.com/in/bob-smith-example".into(),
        custom_fields: vec![
            ContactCustomField {
                name: "GitHub".into(),
                value: "github.com/bobsmith".into(),
            },
            ContactCustomField {
                name: "Work Auth".into(),
                value: "EU & Canadian Citizen".into(),
            },
        ],
    };
    ws.master.default_title = "Senior Frontend & Design-Systems Engineer".into();
    ws.master.default_summary = "**Frontend engineer** with **5+ years** of experience building fast, accessible web applications with **Vue**, **React**, and **TypeScript**.\n\nFocused on design systems, rendering performance, and turning ambiguous product ideas into crisp, reliable user experiences.".into();

    ws.master.experience.push(Experience {
        id: "exp-acme".into(),
        role: "Senior Frontend Engineer".into(),
        company: "Acme Corp".into(),
        location: "Paris, France".into(),
        start_date: "Jan 2022".into(),
        end_date: String::new(),
        current: true,
        bullets: "- Led migration of a legacy jQuery analytics dashboard to **Vue 3 + TypeScript**, cutting p95 page load time by **45%**.\n- Architected a token-driven component library (`@acme/ui`) adopted by **4 product teams** across 12 apps.\n- Mentored 3 junior engineers through design reviews, accessibility audits, and automated visual regression testing.".into(),
    });
    ws.master.experience.push(Experience {
        id: "exp-bright".into(),
        role: "Frontend Developer".into(),
        company: "Bright Studio".into(),
        location: "Remote".into(),
        start_date: "Jun 2020".into(),
        end_date: "Dec 2021".into(),
        current: false,
        bullets: "- Shipped a multi-region marketing site and checkout flow serving **200k+ monthly visitors**.\n- Raised Lighthouse performance score from 62 to **94** via code-splitting, image pipelines, and edge caching.\n- Partnered with designers to establish a *Tailwind CSS* design system with dark-mode support.".into(),
    });

    ws.master.projects.push(Project {
        id: "proj-portfolio".into(),
        name: "Typst Studio".into(),
        link: "https://github.com/bobsmith/typst-studio".into(),
        tech: "Rust, Typst, GPUI, SQLite".into(),
        start_date: "2024".into(),
        end_date: "Present".into(),
        bullets: "- Built a native desktop document editor with live incremental Typst previews and instant PDF export.\n- Implemented custom layout controls including per-section two-column grids and token-based theming.".into(),
    });
    ws.master.projects.push(Project {
        id: "proj-designkit".into(),
        name: "Prism Design Tokens".into(),
        link: "bobsmith.example.com/prism".into(),
        tech: "TypeScript, CSS Variables, Vite, Playwright, Storybook".into(),
        start_date: "2023".into(),
        end_date: "2024".into(),
        bullets: "- Created an open-source token compiler generating typed CSS, Figma, and native theme bundles.\n- Featured in *Frontend Focus*; technical write-up on rendering performance reached **15k+ readers**.".into(),
    });

    ws.master.education.push(Education {
        id: "edu-state".into(),
        school: "State University".into(),
        degree: "B.S.".into(),
        field: "Computer Science".into(),
        start_date: "2016".into(),
        end_date: "2020".into(),
        pursuing: false,
        gpa: "3.8/4.0".into(),
        details: "Coursework: **Data Structures**, Compilers, HCI".into(),
    });
    ws.master.education.push(Education {
        id: "edu-exchange".into(),
        school: "Polytechnique Lyon".into(),
        degree: "Exchange Term".into(),
        field: "Software Systems".into(),
        start_date: "Fall 2018".into(),
        end_date: String::new(),
        pursuing: false,
        gpa: String::new(),
        details: "Dean's International Honours List".into(),
    });

    ws.master.skills.push(SkillGroup {
        id: "sk-lang".into(),
        category: "Languages".into(),
        items: "TypeScript, JavaScript, Rust, HTML, CSS, SQL".into(),
    });
    ws.master.skills.push(SkillGroup {
        id: "sk-fw".into(),
        category: "Frameworks".into(),
        items: "Vue 3, React, Tailwind CSS, Vite, Next.js".into(),
    });
    ws.master.skills.push(SkillGroup {
        id: "sk-tools".into(),
        category: "Tools".into(),
        items: "Git, Figma, Playwright, Docker, GitHub Actions".into(),
    });
    ws.master.skills.push(SkillGroup {
        id: "sk-systems".into(),
        category: "Focus".into(),
        items: "Design Systems, Accessibility, Web Performance, Typst".into(),
    });

    ws.master.custom_sections.push(CustomSection {
        id: "talks".into(),
        title: "Speaking & Open Source".into(),
        items: vec![CustomItem {
            id: "talk-parisjs".into(),
            heading: "ParisJS Meetup — Fast Design Systems at Scale".into(),
            sub: "Invited Speaker".into(),
            dates: "Oct 2024".into(),
            body: "- Presented practical profiling workflows for keeping large component libraries under a 50ms interaction budget.".into(),
        }],
    });
    ws.master.layout.section_order.push(SectionId::custom("talks"));

    // Showcase section-level 2-column layout on Education & Skills
    ws.master.layout.section_settings.insert(
        SectionId::builtin(BuiltinSection::Education),
        SectionProps {
            title: None,
            visible: true,
            direction: Flow::Row,
        },
    );
    ws.master.layout.section_settings.insert(
        SectionId::builtin(BuiltinSection::Skills),
        SectionProps {
            title: None,
            visible: true,
            direction: Flow::Row,
        },
    );

    let _ = apply(ws, Action::CreatePulse { name: "Cycle 1".into() });
    let _ = apply(
        ws,
        Action::CreateJob {
            pulse: "Cycle 1".into(),
            handle: "frontend-engineer".into(),
            posting: Posting {
                company: "Acme Corp".into(),
                role: "Staff Frontend Engineer".into(),
                posting_id: Some("REQ-2026-409".into()),
                recipient: Some(Recipient {
                    name_or_title: "Hiring Manager".into(),
                    address: "Acme Corp\n42 Rue de Rivoli, 75004 Paris".into(),
                }),
                ..Default::default()
            },
        },
    );
    if let Some(job) = ws
        .jobs
        .get_mut(&("Cycle 1".into(), "frontend-engineer".into()))
    {
        job.tailoring.credential_line =
            Some("B.S. Computer Science · Senior Frontend Engineer".into());
        job.letter.body = "Dear Hiring Manager,\n\nI am applying for the **Staff Frontend Engineer** role at Acme Corp. Over the past five years I have led design-system architecture and rendering performance initiatives across Vue, React, and TypeScript applications serving hundreds of thousands of monthly users.\n\nIn my current role, I migrated a legacy analytics suite to Vue 3 and TypeScript while introducing a shared token-driven component library adopted across four product teams. A few highlights that map directly to your roadmap:\n\n- **Key achievement:** Cut p95 dashboard load times by **~45%** and raised Lighthouse scores from 62 to **94** through bundle splitting and incremental rendering.\n- **Technical leadership:** Built and maintained `@acme/ui` across 12 production apps with automated visual regression testing and WCAG AA accessibility audits.\n- **Cross-functional impact:** Partnered closely with product designers to ship an open-source design-token compiler generating typed CSS, Figma, and native theme bundles.\n\nI enjoy working at the intersection of crisp visual craft and measurable browser performance, and I would welcome the chance to help scale Acme's frontend platform.\n\nThank you for your time and consideration—I look forward to speaking with your team.".into();
    }
}

/// Convenience helper returning Bob Smith's showcase `Master` and sample `Job` for template previews.
pub fn sample_showcase_data() -> (Master, Job) {
    let ws = sample_showcase_workspace();
    let job = ws
        .jobs
        .get(&("Cycle 1".into(), "frontend-engineer".into()))
        .cloned()
        .unwrap_or_else(|| Job::new("frontend-engineer", Posting::default()));
    (ws.master, job)
}

fn normalize_hex_color(raw: &str) -> Option<String> {
    let s = raw.trim().trim_start_matches('#');
    if s.len() == 6 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("#{}", s.to_ascii_lowercase()))
    } else {
        None
    }
}

fn load_accent_palette(path: &std::path::Path) -> Vec<String> {
    if let Ok(raw) = std::fs::read_to_string(path) {
        if let Ok(list) = serde_json::from_str::<Vec<String>>(&raw) {
            let cleaned: Vec<String> = list
                .into_iter()
                .filter_map(|s| normalize_hex_color(&s))
                .collect();
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
    }
    DEFAULT_ACCENT_PALETTE
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

fn save_accent_palette(path: &std::path::Path, palette: &[String]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(palette) {
        let _ = std::fs::write(path, json);
    }
}
