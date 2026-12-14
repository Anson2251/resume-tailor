use chrono::Utc;
use resume_tailor_core::{
    apply, resolve_letter, resolve_resume, Action, BuiltinSection, Columns, EffectiveItem,
    Experience, Flow, LayoutPatch, LetterStylePatch, NewItem, PaperSize, Posting, Scope, SectionId,
    SectionPatch, Status, TemplateProvenance, Workspace,
};
use resume_tailor_store::{
    apply_job_archive_import, export_job_archive, is_job_archive_bytes, plan_job_archive_import,
    read_job_archive, write_job_archive, AutoMatchKind, ImportEntryDecision, WorkspaceStore,
};
use std::collections::{HashMap, HashSet};
use tempfile::tempdir;

fn make_experience(id: &str, company: &str, role: &str, bullets: &str) -> Experience {
    Experience {
        id: id.to_string(),
        company: company.to_string(),
        role: role.to_string(),
        location: "Waterloo, ON".to_string(),
        start_date: "2024-01".to_string(),
        end_date: "2025-01".to_string(),
        current: false,
        bullets: bullets.to_string(),
    }
}

fn default_available_sets() -> (HashSet<String>, HashSet<String>, HashSet<String>) {
    let resume_tpls: HashSet<String> = ["compact", "classic", "modern"]
        .into_iter()
        .map(String::from)
        .collect();
    let letter_tpls: HashSet<String> = ["classic", "modern"]
        .into_iter()
        .map(String::from)
        .collect();
    let fonts: HashSet<String> = ["libertinus serif", "lato", "source sans 3"]
        .into_iter()
        .map(String::from)
        .collect();
    (resume_tpls, letter_tpls, fonts)
}

fn find_exp_item<'a>(
    eff: &'a resume_tailor_core::EffectiveResume,
    id: &str,
) -> Option<&'a EffectiveItem> {
    let sec = eff
        .sections
        .iter()
        .find(|s| s.id == SectionId::builtin(BuiltinSection::Experience))?;
    sec.items.iter().find(|item| item.id == id)
}

#[test]
fn export_write_read_roundtrip_and_exact_match_import() {
    let dir_src = tempdir().unwrap();
    let store_src = WorkspaceStore::new(dir_src.path());
    let (_, mut ws_src) = store_src.init().unwrap();

    ws_src.master.contact.full_name = "Jane Doe".into();
    ws_src
        .master
        .experience
        .push(make_experience("exp-acme", "Acme Corp", "SWE", "- Built widgets"));
    let master_clone = ws_src.master.clone();

    apply(
        &mut ws_src,
        Action::CreatePulse {
            name: "Fall 2026".into(),
        },
    )
    .unwrap();
    apply(
        &mut ws_src,
        Action::CreateJob {
            pulse: "Fall 2026".into(),
            handle: "stripe-swe".into(),
            posting: Posting {
                company: "Stripe".into(),
                role: "Backend Engineer".into(),
                ..Default::default()
            },
        },
    )
    .unwrap();
    apply(
        &mut ws_src,
        Action::SetStatus {
            pulse: "Fall 2026".into(),
            handle: "stripe-swe".into(),
            status: Status::Interviewing,
        },
    )
    .unwrap();
    {
        let job = ws_src
            .jobs
            .get_mut(&("Fall 2026".into(), "stripe-swe".into()))
            .unwrap();
        job.jd = "Build distributed payment systems.".into();
        job.letter.signoff = Some("Best regards,".into());
        job.letter.body = "Excited to apply!".into();
    }
    apply(
        &mut ws_src,
        Action::SetLayoutStyle {
            scope: Scope::Job {
                pulse: "Fall 2026".into(),
                handle: "stripe-swe".into(),
            },
            patch: LayoutPatch {
                template: Some("compact".into()),
                accent: Some("#1E3A5F".into()),
                font: Some(Some("Lato".into())),
                density: Some(0.95),
                columns: Some(Columns::Two),
                paper: Some(PaperSize::A4),
                ..Default::default()
            },
        },
    )
    .unwrap();
    apply(
        &mut ws_src,
        Action::SetSectionSettings {
            scope: Scope::Job {
                pulse: "Fall 2026".into(),
                handle: "stripe-swe".into(),
            },
            section_id: SectionId::builtin(BuiltinSection::Experience),
            patch: SectionPatch {
                direction: Some(Flow::Row),
                ..Default::default()
            },
        },
    )
    .unwrap();
    apply(
        &mut ws_src,
        Action::FinaliseJob {
            pulse: "Fall 2026".into(),
            handle: "stripe-swe".into(),
            label: Some("v1".into()),
            resume_template: TemplateProvenance::Builtin {
                name: "compact".into(),
                api_version: 1,
            },
            letter_template: TemplateProvenance::Builtin {
                name: "classic".into(),
                api_version: 1,
            },
            now: Utc::now(),
        },
    )
    .unwrap();
    store_src.save_workspace(&ws_src).unwrap();

    // Write an attachment file to the source job folder.
    let att_path = store_src
        .job_dir("Fall 2026", "stripe-swe")
        .join("attachments")
        .join("notes.txt");
    resume_tailor_store::atomic::write_atomic(&att_path, b"hello attachment").unwrap();

    let archive =
        export_job_archive(&ws_src, &store_src, None, "Fall 2026", "stripe-swe").unwrap();
    let archive_file = dir_src.path().join("stripe-swe.rtjob.json");
    write_job_archive(&archive, &archive_file).unwrap();

    let raw = std::fs::read(&archive_file).unwrap();
    assert!(is_job_archive_bytes(&raw));
    let loaded = read_job_archive(&archive_file).unwrap();
    assert_eq!(loaded.handle, "stripe-swe");
    assert_eq!(loaded.status, Status::Interviewing);
    assert_eq!(loaded.jd, "Build distributed payment systems.");
    assert_eq!(loaded.snapshots.len(), 1);
    assert_eq!(loaded.attachments.len(), 1);

    // Import into a destination workspace with the same master entry.
    let dir_dst = tempdir().unwrap();
    let store_dst = WorkspaceStore::new(dir_dst.path());
    let mut ws_dst = Workspace {
        master: master_clone,
        ..Default::default()
    };
    let (r_tpls, l_tpls, fonts) = default_available_sets();

    let plan = plan_job_archive_import(&ws_dst.master, &loaded);
    assert!(plan.unmatched.is_empty());
    assert_eq!(plan.auto_matched.len(), 1);
    assert_eq!(plan.auto_matched[0].kind, AutoMatchKind::Exact);

    let report = apply_job_archive_import(
        &mut ws_dst,
        &store_dst,
        &loaded,
        &plan,
        "Imported",
        &HashMap::new(),
        &r_tpls,
        &l_tpls,
        &fonts,
    )
    .unwrap();
    assert_eq!(report.exact_matches, 1);
    assert_eq!(report.overridden_matches, 0);
    assert_eq!(report.new_master_entries, 0);
    assert!(report.warnings.is_empty());

    let imported_job = ws_dst
        .jobs
        .get(&(report.pulse.clone(), report.handle.clone()))
        .unwrap();
    assert!(
        imported_job.overrides.items.is_empty(),
        "exact match should produce zero overrides"
    );
    assert_eq!(imported_job.status, Status::Interviewing);
    assert_eq!(imported_job.jd, "Build distributed payment systems.");
    assert_eq!(imported_job.letter.body, "Excited to apply!");
    assert_eq!(imported_job.snapshots.len(), 1);

    let eff = resolve_resume(
        &ws_dst.master,
        ws_dst.pulses.get(&report.pulse),
        Some(imported_job),
    );
    assert_eq!(eff.style.font.value.as_deref(), Some("Lato"));
    assert_eq!(eff.style.columns.value, Columns::Two);
    assert_eq!(eff.style.paper.value, PaperSize::A4);
    let exp_sec = eff
        .sections
        .iter()
        .find(|s| s.id == SectionId::builtin(BuiltinSection::Experience))
        .unwrap();
    assert_eq!(exp_sec.direction.value, Flow::Row);
}

#[test]
fn same_heading_auto_matches_as_override_and_unmatched_reconciles() {
    let dir_src = tempdir().unwrap();
    let store_src = WorkspaceStore::new(dir_src.path());
    let (_, mut ws_src) = store_src.init().unwrap();

    // Source workspace has 3 experiences:
    // 1. "Acme Corp" (same heading as dst master, different bullets -> auto-match as override)
    // 2. "Beta Labs" (different heading, user maps to dst master "Beta Research" -> override)
    // 3. "Gamma Startup" (brand new -> user chooses NewEntry -> added to master OFF, enabled in job)
    ws_src.master.experience.push(make_experience(
        "src-acme",
        "Acme Corp",
        "SWE",
        "- Tailored Acme bullet",
    ));
    ws_src.master.experience.push(make_experience(
        "src-beta",
        "Beta Labs",
        "ML Intern",
        "- Tailored Beta bullet",
    ));
    ws_src.master.experience.push(make_experience(
        "src-gamma",
        "Gamma Startup",
        "Founding Eng",
        "- Built MVP",
    ));

    apply(
        &mut ws_src,
        Action::CreatePulse {
            name: "P1".into(),
        },
    )
    .unwrap();
    apply(
        &mut ws_src,
        Action::CreateJob {
            pulse: "P1".into(),
            handle: "job-1".into(),
            posting: Posting {
                company: "TargetCo".into(),
                role: "Eng".into(),
                ..Default::default()
            },
        },
    )
    .unwrap();
    store_src.save_workspace(&ws_src).unwrap();
    let archive = export_job_archive(&ws_src, &store_src, None, "P1", "job-1").unwrap();

    // Destination workspace has "Acme Corp" (different ID, original bullets) and "Beta Research".
    let dir_dst = tempdir().unwrap();
    let store_dst = WorkspaceStore::new(dir_dst.path());
    let (_, mut ws_dst) = store_dst.init().unwrap();
    ws_dst.master.experience.push(make_experience(
        "dst-acme",
        "Acme Corp",
        "SWE",
        "- Original Acme bullet",
    ));
    ws_dst.master.experience.push(make_experience(
        "dst-beta",
        "Beta Research",
        "Research Intern",
        "- Original Beta bullet",
    ));

    let plan = plan_job_archive_import(&ws_dst.master, &archive);
    assert_eq!(plan.auto_matched.len(), 1);
    assert_eq!(plan.auto_matched[0].kind, AutoMatchKind::SameHeading);
    assert_eq!(plan.auto_matched[0].master_item_id, "dst-acme");

    assert_eq!(plan.unmatched.len(), 2);
    // Available master candidates in Experience should only contain dst-beta (dst-acme is claimed).
    let exp_sec = SectionId::builtin(BuiltinSection::Experience);
    let cands = plan.available_master_by_section.get(&exp_sec).unwrap();
    assert_eq!(cands.len(), 1);
    assert_eq!(cands[0].item_id, "dst-beta");

    // User maps "src-beta" -> "dst-beta", and marks "src-gamma" as NewEntry.
    let mut decisions = HashMap::new();
    decisions.insert(
        (exp_sec.clone(), "src-beta".to_string()),
        ImportEntryDecision::MatchMaster("dst-beta".into()),
    );
    decisions.insert(
        (exp_sec.clone(), "src-gamma".to_string()),
        ImportEntryDecision::NewEntry,
    );

    let (r_tpls, l_tpls, fonts) = default_available_sets();
    let report = apply_job_archive_import(
        &mut ws_dst,
        &store_dst,
        &archive,
        &plan,
        "Imported",
        &decisions,
        &r_tpls,
        &l_tpls,
        &fonts,
    )
    .unwrap();

    assert_eq!(report.exact_matches, 0);
    assert_eq!(report.overridden_matches, 2);
    assert_eq!(report.new_master_entries, 1);

    // Master now has 3 experiences; the new Gamma entry must be hidden in master by default.
    assert_eq!(ws_dst.master.experience.len(), 3);
    let gamma_master = ws_dst
        .master
        .experience
        .iter()
        .find(|e| e.company == "Gamma Startup")
        .expect("Gamma Startup added to master");
    assert!(
        ws_dst
            .master
            .layout
            .hidden
            .get(&exp_sec)
            .is_some_and(|ids| ids.contains(&gamma_master.id)),
        "new entry must be OFF (hidden) in master resume"
    );

    // Master effective resume hides Gamma Startup; imported job effective resume shows it!
    let eff_master = resolve_resume(&ws_dst.master, None, None);
    let gamma_in_master = find_exp_item(&eff_master, &gamma_master.id).unwrap();
    assert!(!gamma_in_master.visible);

    let imported_job = ws_dst
        .jobs
        .get(&(report.pulse.clone(), report.handle.clone()))
        .unwrap();
    let eff_job = resolve_resume(
        &ws_dst.master,
        ws_dst.pulses.get(&report.pulse),
        Some(imported_job),
    );
    let gamma_in_job = find_exp_item(&eff_job, &gamma_master.id).unwrap();
    assert!(
        gamma_in_job.visible,
        "new entry must be enabled in the imported job"
    );

    // Check overrides on dst-acme and dst-beta.
    let acme_in_job = find_exp_item(&eff_job, "dst-acme").unwrap();
    assert_eq!(
        acme_in_job.fields.get("bullets").unwrap().value,
        "- Tailored Acme bullet"
    );
    let beta_in_job = find_exp_item(&eff_job, "dst-beta").unwrap();
    assert_eq!(beta_in_job.fields.get("company").unwrap().value, "Beta Labs");
    assert_eq!(
        beta_in_job.fields.get("bullets").unwrap().value,
        "- Tailored Beta bullet"
    );
}

#[test]
fn enforces_strict_one_to_one_bijection_within_section() {
    let dir_src = tempdir().unwrap();
    let store_src = WorkspaceStore::new(dir_src.path());
    let (_, mut ws_src) = store_src.init().unwrap();

    // Source has TWO entries in Experience with completely new headings.
    ws_src
        .master
        .experience
        .push(make_experience("a1", "Alpha One", "SWE", "- 1"));
    ws_src
        .master
        .experience
        .push(make_experience("a2", "Alpha Two", "SWE", "- 2"));
    apply(
        &mut ws_src,
        Action::CreatePulse {
            name: "P1".into(),
        },
    )
    .unwrap();
    apply(
        &mut ws_src,
        Action::CreateJob {
            pulse: "P1".into(),
            handle: "dup-test".into(),
            posting: Posting::default(),
        },
    )
    .unwrap();
    store_src.save_workspace(&ws_src).unwrap();
    let archive = export_job_archive(&ws_src, &store_src, None, "P1", "dup-test").unwrap();

    // Destination has 1 master entry "dst-only".
    let dir_dst = tempdir().unwrap();
    let store_dst = WorkspaceStore::new(dir_dst.path());
    let (_, mut ws_dst) = store_dst.init().unwrap();
    ws_dst
        .master
        .experience
        .push(make_experience("dst-only", "Only Corp", "SWE", "- 0"));

    let plan = plan_job_archive_import(&ws_dst.master, &archive);
    assert_eq!(plan.unmatched.len(), 2);

    // Attempting to map BOTH archive entries to the SAME master entry must fail.
    let exp_sec = SectionId::builtin(BuiltinSection::Experience);
    let mut bad_decisions = HashMap::new();
    bad_decisions.insert(
        (exp_sec.clone(), "a1".to_string()),
        ImportEntryDecision::MatchMaster("dst-only".into()),
    );
    bad_decisions.insert(
        (exp_sec, "a2".to_string()),
        ImportEntryDecision::MatchMaster("dst-only".into()),
    );

    let (r_tpls, l_tpls, fonts) = default_available_sets();
    let err = apply_job_archive_import(
        &mut ws_dst,
        &store_dst,
        &archive,
        &plan,
        "Imported",
        &bad_decisions,
        &r_tpls,
        &l_tpls,
        &fonts,
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("multiple imported entries"),
        "unexpected error: {err}"
    );
}

#[test]
fn missing_theme_and_font_fall_back_to_defaults() {
    let dir_src = tempdir().unwrap();
    let store_src = WorkspaceStore::new(dir_src.path());
    let (_, mut ws_src) = store_src.init().unwrap();

    apply(
        &mut ws_src,
        Action::AddItem {
            item: NewItem::Experience(make_experience("e1", "Acme", "SWE", "- hi")),
            hidden_by_default: false,
        },
    )
    .unwrap();
    apply(
        &mut ws_src,
        Action::CreatePulse {
            name: "P1".into(),
        },
    )
    .unwrap();
    apply(
        &mut ws_src,
        Action::CreateJob {
            pulse: "P1".into(),
            handle: "missing-assets".into(),
            posting: Posting::default(),
        },
    )
    .unwrap();
    apply(
        &mut ws_src,
        Action::SetLayoutStyle {
            scope: Scope::Job {
                pulse: "P1".into(),
                handle: "missing-assets".into(),
            },
            patch: LayoutPatch {
                template: Some("nonexistent-theme".into()),
                font: Some(Some("Nonexistent Font".into())),
                ..Default::default()
            },
        },
    )
    .unwrap();
    apply(
        &mut ws_src,
        Action::SetLetterStyle {
            scope: Scope::Job {
                pulse: "P1".into(),
                handle: "missing-assets".into(),
            },
            patch: LetterStylePatch {
                template: Some("nonexistent-letter-theme".into()),
                font: Some(Some("Nonexistent Letter Font".into())),
                ..Default::default()
            },
        },
    )
    .unwrap();
    store_src.save_workspace(&ws_src).unwrap();

    let archive = export_job_archive(&ws_src, &store_src, None, "P1", "missing-assets").unwrap();

    let dir_dst = tempdir().unwrap();
    let store_dst = WorkspaceStore::new(dir_dst.path());
    let mut ws_dst = Workspace {
        master: ws_src.master.clone(),
        ..Default::default()
    };
    let (r_tpls, l_tpls, fonts) = default_available_sets();

    let plan = plan_job_archive_import(&ws_dst.master, &archive);
    let report = apply_job_archive_import(
        &mut ws_dst,
        &store_dst,
        &archive,
        &plan,
        "Imported",
        &HashMap::new(),
        &r_tpls,
        &l_tpls,
        &fonts,
    )
    .unwrap();

    assert_eq!(report.warnings.len(), 4);
    let job = ws_dst
        .jobs
        .get(&(report.pulse.clone(), report.handle.clone()))
        .unwrap();
    let eff_r = resolve_resume(&ws_dst.master, ws_dst.pulses.get(&report.pulse), Some(job));
    assert_eq!(eff_r.style.template.value, "compact");
    assert_eq!(eff_r.style.font.value, None);

    let eff_l = resolve_letter(
        &ws_dst.master,
        ws_dst.pulses.get(&report.pulse),
        job,
        Utc::now(),
    );
    assert_eq!(eff_l.style.template.value, "classic");
    assert_eq!(eff_l.style.font.value, None);
}
