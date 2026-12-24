use chrono::{TimeZone, Utc};
use resume_tailor_core::*;
use resume_tailor_store::*;
use std::fs;
use tempfile::TempDir;

#[test]
fn workspace_save_and_load_roundtrip_including_notes_and_snapshots() {
    let dir = TempDir::new().unwrap();
    let store = WorkspaceStore::new(dir.path());
    let (cfg, mut ws) = store.init().unwrap();
    assert_eq!(cfg.resume_output_name, "resume.pdf");

    ws.master.contact.full_name = "Jane Doe".into();
    ws.master.default_title = "Software Intern".into();
    ws.master.education.push(Education {
        id: "edu-uw".into(),
        school: "University of Waterloo".into(),
        degree: "BCS".into(),
        field: "CS".into(),
        start_date: "2022".into(),
        end_date: "2027".into(),
        pursuing: true,
        gpa: "3.9".into(),
        details: String::new(),
    });
    ws.master.experience.push(Experience {
        id: "exp-acme".into(),
        role: "Backend Intern".into(),
        company: "Acme".into(),
        location: "Toronto".into(),
        start_date: "2025-01".into(),
        end_date: "2025-04".into(),
        current: false,
        bullets: "- Built *fast* Rust services".into(),
    });

    ws.notes.insert(
        "interview-stories".into(),
        Note {
            id: "interview-stories".into(),
            title: "Interview Stories".into(),
            body: "- Story 1: debugged race condition".into(),
            updated_at: Utc::now(),
        },
    );

    apply(&mut ws, Action::CreatePulse { name: "Cycle 2".into() }).unwrap();
    ws.pulses.get_mut("Cycle 2").unwrap().layout.template = Some("compact".into());

    apply(
        &mut ws,
        Action::CreateJob {
            pulse: "Cycle 2".into(),
            handle: "493075".into(),
            posting: Posting {
                company: "Acme".into(),
                role: "Systems Intern".into(),
                board: Some("waterlooworks".into()),
                posting_id: Some("493075".into()),
                ..Default::default()
            },
        },
    )
    .unwrap();

    let job = ws.jobs.get_mut(&("Cycle 2".into(), "493075".into())).unwrap();
    job.jd = "We are looking for a Rust intern.".into();
    job.letter.body = "Dear Hiring Team,\n\nI love systems programming.".into();

    let now = Utc.with_ymd_and_hms(2026, 12, 12, 20, 0, 0).unwrap();
    apply(
        &mut ws,
        Action::FinaliseJob {
            pulse: "Cycle 2".into(),
            handle: "493075".into(),
            label: Some("Submission 1".into()),
            resume_template: TemplateProvenance::Custom {
                name: "my-compact".into(),
                api_version: 1,
                source: "#let render(data, style) = [ok]".into(),
            },
            letter_template: TemplateProvenance::Builtin {
                name: "classic".into(),
                api_version: 1,
            },
            now,
        },
    )
    .unwrap();

    store.save_workspace(&ws).unwrap();

    // Reload from disk and verify everything round-tripped cleanly.
    let loaded = store.load_workspace().unwrap();
    assert_eq!(loaded.master, ws.master);
    assert_eq!(loaded.pulses["Cycle 2"].layout.template.as_deref(), Some("compact"));

    let loaded_job = &loaded.jobs[&("Cycle 2".into(), "493075".into())];
    assert_eq!(loaded_job.jd, "We are looking for a Rust intern.");
    assert_eq!(
        loaded_job.letter.body,
        "Dear Hiring Team,\n\nI love systems programming."
    );
    assert_eq!(loaded_job.snapshots.len(), 1);
    assert_eq!(loaded_job.snapshots[0].label.as_deref(), Some("Submission 1"));
    assert!(matches!(
        loaded_job.snapshots[0].resume_template,
        TemplateProvenance::Custom { ref source, .. } if source.contains("render")
    ));

    let loaded_note = &loaded.notes["interview-stories"];
    assert_eq!(loaded_note.title, "Interview Stories");
    assert_eq!(loaded_note.body, "- Story 1: debugged race condition");
}

#[test]
fn pulse_without_pulse_toml_and_adopt_manual_folder_in_place() {
    let dir = TempDir::new().unwrap();
    let store = WorkspaceStore::new(dir.path());
    store.init().unwrap();

    // Simulate an existing manual COOP/Cycle 3/496258 folder with existing PDFs and Word lock file.
    let manual_job = dir.path().join("Cycle 3").join("496258");
    fs::create_dir_all(&manual_job).unwrap();
    fs::write(manual_job.join("resume.pdf"), b"%PDF-1.4 fake").unwrap();
    fs::write(manual_job.join("Engineering Assistant-496258.pdf"), b"%PDF-1.4 jd").unwrap();
    fs::write(manual_job.join("~$cover-letter.docx"), b"lock").unwrap();

    // Unmanaged folder is ignored until adopted.
    let before = store.load_workspace().unwrap();
    assert!(before.pulses.is_empty());
    assert!(before.jobs.is_empty());

    // Adopt in place without creating pulse.toml and without touching existing PDFs.
    store
        .init_job_in_place(
            "Cycle 3",
            "496258",
            Posting {
                role: "Engineering Assistant".into(),
                posting_id: Some("496258".into()),
                ..Default::default()
            },
        )
        .unwrap();

    let after = store.load_workspace().unwrap();
    assert!(after.pulses.contains_key("Cycle 3"));
    assert!(after.jobs.contains_key(&("Cycle 3".into(), "496258".into())));

    // Existing PDFs untouched; Word lock file filtered out of attachments.
    assert_eq!(fs::read(manual_job.join("resume.pdf")).unwrap(), b"%PDF-1.4 fake");
    let attachments = store.list_attachments("Cycle 3", "496258").unwrap();
    let names: Vec<&str> = attachments
        .iter()
        .filter_map(|p| p.file_name().and_then(|n| n.to_str()))
        .collect();
    assert_eq!(names, vec!["Engineering Assistant-496258.pdf", "resume.pdf"]);
}

#[test]
fn app_level_template_store_parses_metadata_and_crud() {
    let dir = TempDir::new().unwrap();
    let tstore = TemplateStore::new(dir.path());

    let src = r#"// @name: My Compact
// @kind: resume
// @api: 1
// @description: Tight single-page engineering resume
#let render(data, style) = [Hello]
"#;

    let meta = tstore.save("my-compact", src).unwrap();
    assert_eq!(meta.name, "My Compact");
    assert_eq!(meta.kind, TemplateKind::Resume);
    assert_eq!(meta.api_version, 1);
    assert_eq!(meta.description, "Tight single-page engineering resume");
    assert!(!meta.builtin);

    let list = tstore.list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "my-compact");

    let loaded = tstore.get("my-compact").unwrap();
    assert_eq!(loaded.source, src);

    // Invalid names (path traversal) are rejected.
    assert!(tstore.save("../evil", "x").is_err());

    tstore.delete("my-compact").unwrap();
    assert!(tstore.list().unwrap().is_empty());
}

#[test]
fn import_legacy_zip_archive_with_deflate_and_jd_pdf_blob() {
    use flate2::write::DeflateEncoder;
    use flate2::Compression;
    use std::io::Write;

    // Minimal valid ZIP builder (Deflate method 8) matching fflate's `.resume-tailor.zip` export.
    fn make_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cd = Vec::new();
        for (name, raw) in files {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(raw).unwrap();
            let comp = enc.finish().unwrap();

            let local_off = out.len() as u32;
            let name_bytes = name.as_bytes();
            // Local file header
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&8u16.to_le_bytes()); // Deflate
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes()); // crc
            out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(&comp);

            // Central directory header
            cd.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&8u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(raw.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&local_off.to_le_bytes());
            cd.extend_from_slice(name_bytes);
        }
        let cd_off = out.len() as u32;
        let cd_len = cd.len() as u32;
        out.extend_from_slice(&cd);
        // EOCD
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_len.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    let ws_json = serde_json::json!({
        "version": 3,
        "master": {
            "contact": {
                "fullName": "Bob Smith",
                "email": "bob@example.com",
                "phone": "555-0100",
                "location": "Paris",
                "website": "bob.example.com",
                "linkedin": "linkedin.com/in/bob"
            },
            "experience": [
                {
                    "id": "exp-1",
                    "role": "Senior Frontend Engineer",
                    "company": "Acme Corp",
                    "location": "Paris",
                    "startDate": "Jan 2022",
                    "endDate": "",
                    "current": true,
                    "bullets": "- Cut load time by **45%** saving $50k"
                }
            ],
            "projects": [],
            "education": [],
            "skills": [],
            "customSections": [],
            "notes": [
                {
                    "id": "note-1",
                    "title": "Prep",
                    "body": "Remember metrics",
                    "updatedAt": 1700000000000i64
                }
            ]
        },
        "jobs": [
            {
                "id": "m",
                "name": "Master",
                "master": true,
                "kind": "master",
                "template": "compact",
                "accent": "#1e3a5f",
                "columns": 1,
                "density": 1.0,
                "paperSize": "letter",
                "font": null,
                "title": "Frontend Engineer",
                "summary": "Building **fast** apps",
                "sections": [],
                "view": { "experience": ["exp-1"], "projects": [], "education": [], "skills": [], "custom": {} },
                "overrides": {}
            },
            {
                "id": "j1",
                "name": "Stripe FE",
                "master": false,
                "kind": "job",
                "template": "modern",
                "accent": "#1d4ed8",
                "columns": 1,
                "density": 0.96,
                "paperSize": "a4",
                "font": "sans",
                "title": "Staff Frontend Engineer",
                "summary": "Tailored **summary**",
                "company": "Stripe",
                "jobTitleTarget": "Staff Frontend Engineer",
                "jobDescription": "Build checkout UI.",
                "jobUrl": "https://stripe.com/jobs/123",
                "sections": [],
                "view": { "experience": ["exp-1"], "projects": [], "education": [], "skills": [], "custom": {} },
                "overrides": {
                    "exp-1": { "bullets": "- Shipped **Stripe** integration" }
                },
                "letter": {
                    "recipientTitle": "Hiring Manager",
                    "recipientAddress": "San Francisco",
                    "jobTitle": "Staff Frontend Engineer",
                    "postingNumber": "493075",
                    "showReLine": true,
                    "body": "Dear team, I built **fast** UIs.",
                    "signoff": "Best,",
                    "dateMode": "auto",
                    "dateCustom": "",
                    "credentialLine": ""
                },
                "letterTemplate": "modern",
                "letterAccent": "#1d4ed8",
                "letterFont": null,
                "letterDensity": 1.0,
                "letterPaperSize": "letter",
                "jdSource": {
                    "sourceKind": "pdf",
                    "filename": "stripe-jd.pdf",
                    "pageCount": 2,
                    "extractedAt": "2026-01-01T00:00:00Z",
                    "pdfRefId": "blob-123"
                }
            }
        ]
    });

    let zip_bytes = make_zip(&[
        ("workspace.json", ws_json.to_string().as_bytes()),
        ("settings.json", b"{}"),
        ("jd/blob-123", b"%PDF-1.4 stripe-jd-bytes"),
    ]);

    let dir = TempDir::new().unwrap();
    let archive_path = dir.path().join("export.resume-tailor.zip");
    fs::write(&archive_path, &zip_bytes).unwrap();

    let ws_dir = dir.path().join("workspace");
    let store = WorkspaceStore::new(&ws_dir);
    store.init().unwrap();

    let (ws, report) =
        resume_tailor_store::import_legacy_archive_into_store(&archive_path, &store, "Imported")
            .unwrap();

    assert_eq!(report.job_count, 1);
    assert_eq!(report.note_count, 1);
    assert_eq!(report.attachment_count, 1);
    assert_eq!(ws.master.contact.full_name, "Bob Smith");
    assert_eq!(
        ws.master.experience[0].bullets,
        "- Cut load time by *45%* saving \\$50k"
    );

    let job = &ws.jobs[&("Imported".into(), "493075".into())];
    assert_eq!(job.posting.company, "Stripe");
    assert_eq!(job.posting.role, "Staff Frontend Engineer");
    assert_eq!(job.posting.posting_id.as_deref(), Some("493075"));
    assert_eq!(job.jd, "Build checkout UI.");
    assert_eq!(job.letter.body, "Dear team, I built *fast* UIs.");
    assert_eq!(
        job.overrides.items["exp-1"]["bullets"],
        "- Shipped *Stripe* integration"
    );

    // Verify PDF attachment was extracted and saved into the job's attachments folder
    let atts = store.list_attachments("Imported", "493075").unwrap();
    assert_eq!(atts.len(), 1);
    assert_eq!(fs::read(&atts[0]).unwrap(), b"%PDF-1.4 stripe-jd-bytes");
}

#[test]
fn legacy_letter_typ_loads_and_migrates_to_letter_md_on_save() {
    let dir = TempDir::new().unwrap();
    let store = WorkspaceStore::new(dir.path());
    let (_, mut ws) = store.init().unwrap();

    let pulse = Pulse::new("Cycle 1");
    store.save_pulse(&pulse).unwrap();
    let job = Job::new("acme", Posting::default());
    store.save_job("Cycle 1", &job).unwrap();

    // Simulate a legacy workspace that only has `letter.typ` (no `letter.md`).
    let job_dir = store.job_dir("Cycle 1", "acme");
    fs::remove_file(job_dir.join("letter.md")).unwrap();
    fs::write(job_dir.join("letter.typ"), "Dear hiring team,\n\nLegacy letter.").unwrap();

    // Legacy `letter.typ` should not show up as an attachment and should load cleanly.
    assert!(store.list_attachments("Cycle 1", "acme").unwrap().is_empty());
    let loaded = store.load_workspace().unwrap();
    let loaded_job = &loaded.jobs[&("Cycle 1".into(), "acme".into())];
    assert_eq!(loaded_job.letter.body, "Dear hiring team,\n\nLegacy letter.");

    // Saving migrates to `letter.md` and removes the stale `letter.typ`.
    ws.jobs.insert(("Cycle 1".into(), "acme".into()), loaded_job.clone());
    store.save_job("Cycle 1", loaded_job).unwrap();
    assert!(job_dir.join("letter.md").exists());
    assert!(!job_dir.join("letter.typ").exists());
    assert_eq!(
        fs::read_to_string(job_dir.join("letter.md")).unwrap(),
        "Dear hiring team,\n\nLegacy letter."
    );
}

#[test]
fn additional_materials_roundtrips_and_is_excluded_from_attachments() {
    let dir = TempDir::new().unwrap();
    let store = WorkspaceStore::new(dir.path());
    store.init().unwrap();

    let pulse = Pulse::new("Cycle 1");
    store.save_pulse(&pulse).unwrap();
    let mut job = Job::new("portfolio-role", Posting::default());
    job.additional.heading = "Design Portfolio".into();
    job.additional.body = "= Selected Work\n- Item A\n- Item B\n".into();
    store.save_job("Cycle 1", &job).unwrap();

    let job_dir = store.job_dir("Cycle 1", "portfolio-role");
    assert!(job_dir.join("additional.typ").exists());
    assert!(store
        .list_attachments("Cycle 1", "portfolio-role")
        .unwrap()
        .is_empty());

    let loaded = store.load_workspace().unwrap();
    let loaded_job = &loaded.jobs[&("Cycle 1".into(), "portfolio-role".into())];
    assert_eq!(loaded_job.additional.heading, "Design Portfolio");
    assert_eq!(loaded_job.additional.body, "= Selected Work\n- Item A\n- Item B\n");
}

#[test]
fn job_timestamps_roundtrip_and_legacy_jobs_fall_back_to_file_mtime() {
    let dir = TempDir::new().unwrap();
    let store = WorkspaceStore::new(dir.path());
    store.init().unwrap();

    store.save_pulse(&Pulse::new("Cycle 1")).unwrap();

    let t1 = Utc.with_ymd_and_hms(2026, 1, 10, 12, 0, 0).unwrap();
    let t2 = Utc.with_ymd_and_hms(2026, 6, 15, 18, 30, 0).unwrap();

    let mut older = Job::new("older-job", Posting::default());
    older.created_at = Some(t1);
    older.updated_at = Some(t1);
    store.save_job("Cycle 1", &older).unwrap();

    let mut newer = Job::new("newer-job", Posting::default());
    newer.created_at = Some(t1);
    newer.updated_at = Some(t2);
    store.save_job("Cycle 1", &newer).unwrap();

    // Legacy job.toml without created_at / updated_at fields.
    let mut legacy = Job::new("legacy-job", Posting::default());
    legacy.created_at = None;
    legacy.updated_at = None;
    store.save_job("Cycle 1", &legacy).unwrap();

    let loaded = store.load_workspace().unwrap();
    let l_older = &loaded.jobs[&("Cycle 1".into(), "older-job".into())];
    let l_newer = &loaded.jobs[&("Cycle 1".into(), "newer-job".into())];
    let l_legacy = &loaded.jobs[&("Cycle 1".into(), "legacy-job".into())];

    assert_eq!(l_older.updated_at, Some(t1));
    assert_eq!(l_newer.updated_at, Some(t2));
    assert!(l_newer.sort_timestamp() > l_older.sort_timestamp());
    assert!(
        l_legacy.updated_at.is_some(),
        "legacy job without TOML timestamp should infer mtime from disk"
    );
}
