use chrono::{TimeZone, Utc};
use resume_tailor_core::*;
use std::collections::HashSet;

fn edu(id: &str, school: &str, degree: &str) -> Education {
    Education {
        id: id.into(),
        school: school.into(),
        degree: degree.into(),
        field: "Computer Science".into(),
        start_date: "2022".into(),
        end_date: "2027".into(),
        pursuing: true,
        gpa: "3.9".into(),
        details: String::new(),
    }
}

fn exp(id: &str, role: &str, company: &str, bullets: &str) -> Experience {
    Experience {
        id: id.into(),
        role: role.into(),
        company: company.into(),
        location: "Waterloo, ON".into(),
        start_date: "2025-01".into(),
        end_date: "2025-04".into(),
        current: false,
        bullets: bullets.into(),
    }
}

fn sample_workspace() -> Workspace {
    let mut ws = Workspace::default();
    ws.master.contact.full_name = "Jane Doe".into();
    ws.master.contact.email = "jane@example.com".into();
    ws.master.default_title = "Software Engineering Intern".into();
    ws.master.default_summary = "Systems & full-stack engineer.".into();

    ws.master.education = vec![
        edu("edu-hs", "High School", "Diploma"),
        edu("edu-uw", "University of Waterloo", "BCS"),
    ];
    // Master prefers UW above High School via master.layout.item_order (the old app's bug!).
    ws.master.layout.item_order.insert(
        SectionId::builtin(BuiltinSection::Education),
        vec!["edu-uw".into()],
    );

    ws.master.experience = vec![
        exp("exp-a", "Backend Intern", "Acme", "- Built APIs"),
        exp("exp-b", "Systems Intern", "Beta", "- Wrote Rust"),
        exp("exp-c", "ML Intern", "Gamma", "- Trained models"),
        exp("exp-d", "Frontend Intern", "Delta", "- Built UI"),
    ];

    apply(&mut ws, Action::CreatePulse { name: "Cycle 2".into() }).unwrap();
    apply(
        &mut ws,
        Action::CreateJob {
            pulse: "Cycle 2".into(),
            handle: "493075".into(),
            posting: Posting {
                company: "Acme Corp".into(),
                role: "Rust Systems Intern".into(),
                board: Some("waterlooworks".into()),
                posting_id: Some("493075".into()),
                ..Default::default()
            },
        },
    )
    .unwrap();
    ws
}

#[test]
fn fresh_job_inherits_master_defaults_including_education_order() {
    let ws = sample_workspace();
    let pulse = ws.pulses.get("Cycle 2");
    let job = ws.jobs.get(&("Cycle 2".into(), "493075".into())).unwrap();

    // Job patch is completely empty on creation.
    assert!(job.layout.is_empty());
    assert!(job.overrides.items.is_empty());

    let eff_master = resolve_resume(&ws.master, None, None);
    let eff_job = resolve_resume(&ws.master, pulse, Some(job));
    assert_eq!(eff_master, eff_job);

    // Master's preferred Education order (edu-uw before edu-hs) carried cleanly to the new job.
    let edu_sec = eff_job
        .sections
        .iter()
        .find(|s| s.id == SectionId::builtin(BuiltinSection::Education))
        .unwrap();
    let ids: Vec<&str> = edu_sec.items.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(ids, vec!["edu-uw", "edu-hs"]);
}

#[test]
fn minimal_prefix_compaction_and_inherited_reorders() {
    let mut ws = sample_workspace();
    let job_scope = Scope::Job {
        pulse: "Cycle 2".into(),
        handle: "493075".into(),
    };
    let exp_sec = SectionId::builtin(BuiltinSection::Experience);

    // Move exp-c to top: [exp-c, exp-a, exp-b, exp-d] -> compact prefix is just ["exp-c"].
    apply(
        &mut ws,
        Action::MoveItem {
            scope: job_scope.clone(),
            item_id: "exp-c".into(),
            position: MovePosition::Top,
        },
    )
    .unwrap();

    let job = ws.jobs.get(&("Cycle 2".into(), "493075".into())).unwrap();
    assert_eq!(
        job.layout.item_order.get(&exp_sec),
        Some(&vec!["exp-c".to_string()])
    );

    // Now reorder master: move exp-b before exp-a -> [exp-b, exp-a, exp-c, exp-d].
    // The job should keep exp-c pinned first, AND inherit exp-b before exp-a!
    apply(
        &mut ws,
        Action::MoveItem {
            scope: Scope::Master,
            item_id: "exp-b".into(),
            position: MovePosition::Before("exp-a".into()),
        },
    )
    .unwrap();

    let resolved = resolve_item_order(
        &ws.master,
        ws.pulses.get("Cycle 2"),
        ws.jobs.get(&("Cycle 2".into(), "493075".into())),
        &exp_sec,
    );
    assert_eq!(resolved, vec!["exp-c", "exp-b", "exp-a", "exp-d"]);

    // Moving exp-c back after exp-a matches inherited order -> override is dropped!
    apply(
        &mut ws,
        Action::MoveItem {
            scope: job_scope,
            item_id: "exp-c".into(),
            position: MovePosition::After("exp-a".into()),
        },
    )
    .unwrap();

    let job = ws.jobs.get(&("Cycle 2".into(), "493075".into())).unwrap();
    assert!(!job.layout.item_order.contains_key(&exp_sec));
}

#[test]
fn renaming_or_hiding_section_does_not_break_section_order_inheritance() {
    let mut ws = sample_workspace();
    let job_scope = Scope::Job {
        pulse: "Cycle 2".into(),
        handle: "493075".into(),
    };
    let exp_sec = SectionId::builtin(BuiltinSection::Experience);
    let proj_sec = SectionId::builtin(BuiltinSection::Projects);

    // Rename Experience on the job.
    apply(
        &mut ws,
        Action::SetSectionSettings {
            scope: job_scope,
            section_id: exp_sec.clone(),
            patch: SectionPatch {
                title: Some(Some("Engineering Experience".into())),
                visible: None,
                direction: None,
            },
        },
    )
    .unwrap();

    // Job's section_order is still None (inherits).
    let job = ws.jobs.get(&("Cycle 2".into(), "493075".into())).unwrap();
    assert!(job.layout.section_order.is_none());

    // Move Projects to top in Master -> job inherits the new section order while keeping its renamed title.
    apply(
        &mut ws,
        Action::MoveSection {
            scope: Scope::Master,
            section_id: proj_sec.clone(),
            position: MovePosition::Top,
        },
    )
    .unwrap();

    let eff = resolve_resume(
        &ws.master,
        ws.pulses.get("Cycle 2"),
        ws.jobs.get(&("Cycle 2".into(), "493075".into())),
    );
    assert_eq!(eff.sections[0].id, proj_sec);
    let eff_exp = eff.sections.iter().find(|s| s.id == exp_sec).unwrap();
    assert_eq!(eff_exp.title.value, "Engineering Experience");
    assert_eq!(eff_exp.title.source, ValueSource::Job);
}

#[test]
fn visibility_exceptions_and_hidden_by_default_opt_in_items() {
    let mut ws = sample_workspace();
    let job_scope = Scope::Job {
        pulse: "Cycle 2".into(),
        handle: "493075".into(),
    };
    let exp_sec = SectionId::builtin(BuiltinSection::Experience);

    // Hide exp-d on the job.
    apply(
        &mut ws,
        Action::HideItems {
            scope: job_scope.clone(),
            item_ids: vec!["exp-d".into()],
        },
    )
    .unwrap();

    // Add a normal master item -> appears automatically; exp-d stays hidden.
    apply(
        &mut ws,
        Action::AddItem {
            item: NewItem::Experience(exp("exp-new", "Compiler Intern", "Zed", "- Wrote GPUI")),
            hidden_by_default: false,
        },
    )
    .unwrap();

    // Add a niche opt-in master item -> hidden everywhere by default!
    apply(
        &mut ws,
        Action::AddItem {
            item: NewItem::Experience(exp("exp-niche", "TA", "UW", "- Graded labs")),
            hidden_by_default: true,
        },
    )
    .unwrap();

    let hidden = resolve_hidden_items(
        &ws.master,
        ws.pulses.get("Cycle 2"),
        ws.jobs.get(&("Cycle 2".into(), "493075".into())),
        &exp_sec,
    );
    assert!(!hidden.contains("exp-new"));
    assert!(hidden.contains("exp-d"));
    assert!(hidden.contains("exp-niche"));

    // Explicitly turn on exp-niche for this job only.
    apply(
        &mut ws,
        Action::ShowItems {
            scope: job_scope,
            item_ids: vec!["exp-niche".into()],
        },
    )
    .unwrap();

    let hidden_after = resolve_hidden_items(
        &ws.master,
        ws.pulses.get("Cycle 2"),
        ws.jobs.get(&("Cycle 2".into(), "493075".into())),
        &exp_sec,
    );
    assert!(!hidden_after.contains("exp-niche"));

    // A brand-new job still keeps exp-niche hidden by default.
    apply(
        &mut ws,
        Action::CreateJob {
            pulse: "Cycle 2".into(),
            handle: "499999".into(),
            posting: Posting::default(),
        },
    )
    .unwrap();
    let hidden_other = resolve_hidden_items(
        &ws.master,
        ws.pulses.get("Cycle 2"),
        ws.jobs.get(&("Cycle 2".into(), "499999".into())),
        &exp_sec,
    );
    assert!(hidden_other.contains("exp-niche"));
}

#[test]
fn overrides_auto_drop_promote_to_master_and_delete_pruning() {
    let mut ws = sample_workspace();
    apply(
        &mut ws,
        Action::CreateJob {
            pulse: "Cycle 2".into(),
            handle: "499000".into(),
            posting: Posting::default(),
        },
    )
    .unwrap();

    let job1 = Scope::Job {
        pulse: "Cycle 2".into(),
        handle: "493075".into(),
    };

    // Edit on job -> lands as override by default.
    apply(
        &mut ws,
        Action::SetItemField {
            scope: job1.clone(),
            item_id: "exp-a".into(),
            field: "bullets".into(),
            value: "- Built high-throughput Rust APIs".into(),
        },
    )
    .unwrap();
    assert_eq!(ws.master.experience[0].bullets, "- Built APIs");

    // Promote override ("Apply to master") -> updates master, drops job1 override, reports impact on job2.
    let outcome = apply(
        &mut ws,
        Action::PromoteOverrideToMaster {
            pulse: "Cycle 2".into(),
            handle: "493075".into(),
            item_id: "exp-a".into(),
            field: "bullets".into(),
        },
    )
    .unwrap();
    assert_eq!(ws.master.experience[0].bullets, "- Built high-throughput Rust APIs");
    assert!(ws
        .jobs
        .get(&("Cycle 2".into(), "493075".into()))
        .unwrap()
        .overrides
        .items
        .is_empty());
    let impact = outcome.impact.unwrap();
    assert_eq!(impact.inheriting_jobs, vec![("Cycle 2".into(), "499000".into())]);
    assert_eq!(impact.overriding_jobs, vec![("Cycle 2".into(), "493075".into())]);

    // Deleting a master item prunes it from all pulse & job patches and overrides.
    apply(
        &mut ws,
        Action::SetItemField {
            scope: job1,
            item_id: "exp-b".into(),
            field: "role".into(),
            value: "Systems Engineer".into(),
        },
    )
    .unwrap();
    apply(&mut ws, Action::RemoveItem { item_id: "exp-b".into() }).unwrap();
    let j1 = ws.jobs.get(&("Cycle 2".into(), "493075".into())).unwrap();
    assert!(!j1.overrides.items.contains_key("exp-b"));
}

#[test]
fn precedence_job_beats_pulse_beats_master_and_letter_resolution() {
    let mut ws = sample_workspace();
    ws.pulses.get_mut("Cycle 2").unwrap().layout.accent = Some("#0055ff".into());
    ws.pulses.get_mut("Cycle 2").unwrap().layout.template = Some("modern".into());
    ws.jobs
        .get_mut(&("Cycle 2".into(), "493075".into()))
        .unwrap()
        .layout
        .accent = Some("#cc0000".into());

    let eff = resolve_resume(
        &ws.master,
        ws.pulses.get("Cycle 2"),
        ws.jobs.get(&("Cycle 2".into(), "493075".into())),
    );
    assert_eq!(eff.style.accent, Annotated::new("#cc0000".into(), ValueSource::Job));
    assert_eq!(eff.style.template, Annotated::new("modern".into(), ValueSource::Pulse));
    assert_eq!(eff.style.paper, Annotated::new(PaperSize::Letter, ValueSource::Master));

    let now = Utc.with_ymd_and_hms(2026, 12, 12, 12, 0, 0).unwrap();
    let letter = resolve_letter(
        &ws.master,
        ws.pulses.get("Cycle 2"),
        ws.jobs.get(&("Cycle 2".into(), "493075".into())).unwrap(),
        now,
    );
    assert_eq!(letter.re_line, "Re: Rust Systems Intern (Posting 493075)");
    assert_eq!(letter.credential_line.value, "BCS Candidate | University of Waterloo");

    // Marking the degree as obtained (not pursuing) omits "Candidate".
    for e in &mut ws.master.education {
        e.pursuing = false;
    }
    let obtained_line = default_credential_line(
        &ws.master,
        ws.pulses.get("Cycle 2"),
        ws.jobs.get(&("Cycle 2".into(), "493075".into())),
    );
    assert_eq!(obtained_line, "BCS | University of Waterloo");
    assert_eq!(letter.date_display, "December 12, 2026");
}

#[test]
fn finalise_snapshot_is_immutable_and_embeds_custom_template() {
    let mut ws = sample_workspace();
    let now = Utc.with_ymd_and_hms(2026, 12, 12, 20, 0, 0).unwrap();

    let out = apply(
        &mut ws,
        Action::FinaliseJob {
            pulse: "Cycle 2".into(),
            handle: "493075".into(),
            label: Some("WaterlooWorks v1".into()),
            resume_template: TemplateProvenance::Custom {
                name: "my-compact".into(),
                api_version: 1,
                source: "#let render(data, style) = [custom]".into(),
            },
            letter_template: TemplateProvenance::Builtin {
                name: "classic".into(),
                api_version: 1,
            },
            now,
        },
    )
    .unwrap();
    let snap_id = out.snapshot_id.unwrap();

    // Mutate master afterwards — snapshot must remain completely unchanged.
    apply(
        &mut ws,
        Action::SetItemField {
            scope: Scope::Master,
            item_id: "exp-a".into(),
            field: "bullets".into(),
            value: "- Completely different bullets".into(),
        },
    )
    .unwrap();

    let job = ws.jobs.get(&("Cycle 2".into(), "493075".into())).unwrap();
    let snap = job.snapshots.iter().find(|s| s.id == snap_id).unwrap();
    let snap_exp_a = snap
        .resume
        .sections
        .iter()
        .find(|s| s.id == SectionId::builtin(BuiltinSection::Experience))
        .unwrap()
        .items
        .iter()
        .find(|i| i.id == "exp-a")
        .unwrap();
    assert_eq!(snap_exp_a.fields["bullets"].value, "- Built APIs");
    assert!(matches!(
        snap.resume_template,
        TemplateProvenance::Custom { ref source, .. } if source.contains("custom")
    ));

    // Restore snapshot brings back the old bullets as a job override (since master changed).
    apply(
        &mut ws,
        Action::RestoreSnapshot {
            pulse: "Cycle 2".into(),
            handle: "493075".into(),
            snapshot_id: snap_id,
        },
    )
    .unwrap();
    let eff = resolve_resume(
        &ws.master,
        ws.pulses.get("Cycle 2"),
        ws.jobs.get(&("Cycle 2".into(), "493075".into())),
    );
    let restored_exp_a = eff
        .sections
        .iter()
        .find(|s| s.id == SectionId::builtin(BuiltinSection::Experience))
        .unwrap()
        .items
        .iter()
        .find(|i| i.id == "exp-a")
        .unwrap();
    assert_eq!(restored_exp_a.fields["bullets"].value, "- Built APIs");
    assert_eq!(restored_exp_a.fields["bullets"].source, ValueSource::Job);
}

#[test]
fn slug_id_generation_avoids_collisions() {
    let mut existing = HashSet::new();
    let id1 = generate_slug_id("Acme Backend Intern", &existing);
    assert_eq!(id1, "acme-backend-intern");
    existing.insert(id1);

    let id2 = generate_slug_id("Acme Backend Intern!", &existing);
    assert_eq!(id2, "acme-backend-intern-2");
}

#[test]
fn set_contact_patches_master_fields_and_caps_custom_fields() {
    let mut ws = sample_workspace();
    let rev = ws.master.revision;

    apply(
        &mut ws,
        Action::SetContact {
            patch: ContactPatch {
                phone: Some("+1 519-555-0100".into()),
                linkedin: Some("linkedin.com/in/jane".into()),
                custom_fields: Some(vec![
                    ContactCustomField {
                        name: "GitHub".into(),
                        value: "github.com/jane".into(),
                    },
                    ContactCustomField {
                        name: "Portfolio".into(),
                        value: "jane.dev".into(),
                    },
                ]),
                ..Default::default()
            },
        },
    )
    .unwrap();

    // Only the supplied fields change; the rest of Master contact stays intact.
    assert_eq!(ws.master.contact.full_name, "Jane Doe");
    assert_eq!(ws.master.contact.email, "jane@example.com");
    assert_eq!(ws.master.contact.phone, "+1 519-555-0100");
    assert_eq!(ws.master.contact.linkedin, "linkedin.com/in/jane");
    assert_eq!(ws.master.contact.custom_fields.len(), 2);
    assert_eq!(ws.master.revision, rev + 1);

    // An empty patch is a no-op.
    apply(
        &mut ws,
        Action::SetContact {
            patch: ContactPatch::default(),
        },
    )
    .unwrap();
    assert_eq!(ws.master.revision, rev + 1);

    // Too many custom fields is rejected before anything changes.
    let too_many: Vec<ContactCustomField> = (0..=MAX_CONTACT_CUSTOM_FIELDS)
        .map(|i| ContactCustomField {
            name: format!("Field{i}"),
            value: format!("v{i}"),
        })
        .collect();
    let err = apply(
        &mut ws,
        Action::SetContact {
            patch: ContactPatch {
                email: Some("changed@example.com".into()),
                custom_fields: Some(too_many),
                ..Default::default()
            },
        },
    )
    .unwrap_err();
    assert!(matches!(err, CoreError::InvalidAction(_)));
    assert_eq!(ws.master.contact.email, "jane@example.com");
    assert_eq!(ws.master.contact.custom_fields.len(), 2);
}

#[test]
fn additional_materials_inherits_accent_and_updates_heading_and_body() {
    let mut ws = sample_workspace();
    ws.master.layout.accent = "#12767d".into();

    let job = ws.jobs.get(&("Cycle 2".into(), "493075".into())).unwrap();
    let eff_master = resolve_additional(&ws.master, ws.pulses.get("Cycle 2"), job, Utc::now());
    assert_eq!(eff_master.heading, DEFAULT_ADDITIONAL_HEADING);
    assert_eq!(eff_master.style.accent.value, "#12767d");
    assert_eq!(eff_master.style.accent.source, ValueSource::Master);

    // Job accent override flows through to additional materials.
    apply(
        &mut ws,
        Action::SetLayoutStyle {
            scope: Scope::Job {
                pulse: "Cycle 2".into(),
                handle: "493075".into(),
            },
            patch: LayoutPatch {
                accent: Some("#8f1d2c".into()),
                ..Default::default()
            },
        },
    )
    .unwrap();
    apply(
        &mut ws,
        Action::SetAdditional {
            pulse: "Cycle 2".into(),
            handle: "493075".into(),
            heading: Some("Selected Portfolio".into()),
            body: Some("= Project Alpha\nBuilt a compiler.".into()),
        },
    )
    .unwrap();

    let job = ws.jobs.get(&("Cycle 2".into(), "493075".into())).unwrap();
    let eff_job = resolve_additional(&ws.master, ws.pulses.get("Cycle 2"), job, Utc::now());
    assert_eq!(eff_job.heading, "Selected Portfolio");
    assert_eq!(eff_job.body, "= Project Alpha\nBuilt a compiler.");
    assert_eq!(eff_job.style.accent.value, "#8f1d2c");
    assert_eq!(eff_job.style.accent.source, ValueSource::Job);

    // Font follows the cover letter's resolved font, not the resume's font.
    apply(
        &mut ws,
        Action::SetLayoutStyle {
            scope: Scope::Job {
                pulse: "Cycle 2".into(),
                handle: "493075".into(),
            },
            patch: LayoutPatch {
                font: Some(Some("mono".into())),
                ..Default::default()
            },
        },
    )
    .unwrap();
    apply(
        &mut ws,
        Action::SetLetterStyle {
            scope: Scope::Job {
                pulse: "Cycle 2".into(),
                handle: "493075".into(),
            },
            patch: LetterStylePatch {
                font: Some(Some("sans".into())),
                ..Default::default()
            },
        },
    )
    .unwrap();
    let job = ws.jobs.get(&("Cycle 2".into(), "493075".into())).unwrap();
    let eff_font = resolve_additional(&ws.master, ws.pulses.get("Cycle 2"), job, Utc::now());
    assert_eq!(eff_font.style.font.value.as_deref(), Some("sans"));
    assert_eq!(eff_font.style.font.source, ValueSource::Job);
}
