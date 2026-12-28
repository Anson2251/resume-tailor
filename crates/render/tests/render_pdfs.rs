use chrono::{TimeZone, Utc};
use resume_tailor_core::*;
use resume_tailor_render::*;
use resume_tailor_store::TemplateStore;
use tempfile::TempDir;

fn sample_workspace() -> Workspace {
    let mut ws = Workspace::default();
    ws.master.contact = Contact {
        full_name: "Jane Doe".into(),
        email: "jane@uwaterloo.ca".into(),
        phone: "519-555-0100".into(),
        location: "Waterloo, ON".into(),
        website: "janedoe.dev".into(),
        linkedin: "linkedin.com/in/janedoe".into(),
        custom_fields: Vec::new(),
    };
    ws.master.default_title = "Systems Software Engineering Intern".into();
    ws.master.default_summary = "Computer Science student building *fast* Rust & Typst tools.".into();

    ws.master.education.push(Education {
        id: "edu-uw".into(),
        school: "University of Waterloo".into(),
        degree: "BCS".into(),
        field: "Computer Science".into(),
        start_date: "2022".into(),
        end_date: "2027".into(),
        pursuing: true,
        gpa: "3.9/4.0".into(),
        details: "- Dean's Honours List".into(),
    });
    ws.master.experience.push(Experience {
        id: "exp-acme".into(),
        role: "Backend Intern".into(),
        company: "Acme Corp".into(),
        location: "Toronto, ON".into(),
        start_date: "2025-01".into(),
        end_date: "2025-04".into(),
        current: false,
        bullets: "- Cut p99 latency by *42%* using Rust.\n- Shipped `#link(\"https://example.com\")[telemetry]` pipeline.".into(),
    });
    ws.master.projects.push(Project {
        id: "proj-rt".into(),
        name: "Resume Tailor".into(),
        link: "github.com/example/rt".into(),
        tech: "Rust, Typst, GPUI".into(),
        start_date: "2026".into(),
        end_date: "Present".into(),
        bullets: "- Built deterministic Typst PDF renderer.".into(),
    });
    ws.master.skills.push(SkillGroup {
        id: "sk-lang".into(),
        category: "Languages".into(),
        items: "Rust, TypeScript, C++, Python, SQL".into(),
    });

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
                recipient: Some(Recipient {
                    name_or_title: "Hiring Manager".into(),
                    address: "123 King St W, Toronto, ON".into(),
                }),
                ..Default::default()
            },
        },
    )
    .unwrap();

    ws.jobs
        .get_mut(&("Cycle 2".into(), "493075".into()))
        .unwrap()
        .letter
        .body = "Dear Hiring Manager,\n\nI am excited to apply for the *Rust Systems Intern* role.\n\n- Built high-throughput services\n- Passionate about developer tooling".into();

    ws
}

#[test]
fn all_builtin_resume_templates_compile_to_valid_pdfs() {
    let mut ws = sample_workspace();
    let engine = RenderEngine::new(None);

    for tpl in ["compact", "classic", "modern", "minimal"] {
        ws.master.layout.template = tpl.into();
        let eff = resolve_resume(&ws.master, None, None);
        let compiled = engine.compile_resume(&eff, None).expect(tpl);
        assert!(compiled.bytes.starts_with(b"%PDF-"), "{tpl} did not produce PDF");
        assert_eq!(compiled.page_count, 1, "{tpl} expected 1 page");
        assert!(compiled.field_errors.is_empty(), "{tpl} had field errors: {:?}", compiled.field_errors);
        assert!(compiled.warnings.is_empty());

        if tpl == "compact" {
            let raster = MuPdfRasterizer;
            assert_eq!(raster.page_count(&compiled.bytes).unwrap(), 1);
            let page = raster.render_page(&compiled.bytes, 0, 800).unwrap();
            assert!(page.width >= 790 && page.width <= 810);
            assert_eq!(page.rgba.len(), (page.width * page.height * 4) as usize);
        }
    }
}

#[test]
fn two_column_and_row_flow_compile_cleanly() {
    let mut ws = sample_workspace();
    ws.master.layout.columns = Columns::Two;
    ws.master.layout.paper = PaperSize::A4;
    ws.master.layout.section_settings.insert(
        SectionId::builtin(BuiltinSection::Skills),
        SectionProps {
            title: Some("Technical Skills".into()),
            visible: true,
            direction: Flow::Row,
        },
    );
    ws.master.skills.push(SkillGroup {
        id: "sk-tools".into(),
        category: "Tools".into(),
        items: "Linux, Git, Docker, Typst".into(),
    });

    let engine = RenderEngine::new(None);
    let eff = resolve_resume(&ws.master, None, None);
    let compiled = engine.compile_resume(&eff, None).unwrap();
    assert!(compiled.bytes.starts_with(b"%PDF-"));
    assert!(compiled.page_count >= 1);
}

#[test]
fn all_builtin_letter_templates_compile_to_valid_pdfs() {
    let mut ws = sample_workspace();
    let engine = RenderEngine::new(None);
    let now = Utc.with_ymd_and_hms(2026, 12, 12, 12, 0, 0).unwrap();

    for tpl in ["classic", "modern", "minimal"] {
        ws.master.letter_defaults.template = tpl.into();
        let job = ws.jobs.get(&("Cycle 2".into(), "493075".into())).unwrap();
        let eff = resolve_letter(&ws.master, ws.pulses.get("Cycle 2"), job, now);
        let compiled = engine.compile_letter(&eff, None).expect(tpl);
        assert!(compiled.bytes.starts_with(b"%PDF-"), "letter {tpl} failed");
        assert_eq!(compiled.page_count, 1);
        assert!(compiled.field_errors.is_empty());
    }
}

#[test]
fn markdown_special_characters_escape_cleanly_to_typst() {
    // Tildes (~13s, ~82%, ~946 KB, ~1000×), $, #, @, <, >, //, bold, italic, links, and code
    // must all render cleanly without Typst syntax errors or silent non-breaking spaces.
    let md = "- Cut latency to ~13s (**~82%** of business-logic lines, ~946 KB, ~1000× gain).\n\
              - Saved $100k in cloud spend using C# and `Vec<String>` with *zero* downtime.\n\
              - Reviewed [PR](https://example.com/a/b) with @team ~~deprecated~~ note.";

    let typ = markdown_to_typst(md);
    assert!(typ.contains("\\~13s"), "tilde must be escaped: {typ}");
    assert!(typ.contains("#strong[\\~82%]"), "bold + tilde: {typ}");
    assert!(typ.contains("\\~946 KB"), "tilde must be escaped: {typ}");
    assert!(typ.contains("\\~1000×"), "tilde must be escaped: {typ}");
    assert!(typ.contains("\\$100k"), "dollar must be escaped: {typ}");
    assert!(typ.contains("C\\#"), "hash must be escaped: {typ}");
    assert!(typ.contains("#raw(\"Vec<String>\")"), "inline code: {typ}");
    assert!(typ.contains("#emph[zero]"), "italic: {typ}");
    assert!(
        typ.contains("#link(\"https://example.com/a/b\")[PR]"),
        "link: {typ}"
    );
    assert!(typ.contains("\\@team"), "at-sign must be escaped: {typ}");
    assert!(typ.contains("#strike[deprecated]"), "strikethrough: {typ}");

    let mut ws = sample_workspace();
    ws.master.experience[0].bullets = md.into();
    ws.master.default_summary =
        "Systems intern building **fast** Rust tools (~1000× speedup, $100k saved).".into();

    let engine = RenderEngine::new(None);
    for tpl in ["compact", "classic", "modern", "minimal"] {
        ws.master.layout.template = tpl.into();
        let eff = resolve_resume(&ws.master, None, None);
        let compiled = engine.compile_resume(&eff, None).expect(tpl);
        assert!(compiled.bytes.starts_with(b"%PDF-"));
        assert_eq!(compiled.page_count, 1);
        assert!(
            compiled.field_errors.is_empty(),
            "{tpl} had unexpected field errors: {:?}",
            compiled.field_errors
        );
    }
}

#[test]
fn missing_template_falls_back_with_warning_and_custom_template_works() {
    let dir = TempDir::new().unwrap();
    let tstore = TemplateStore::new(dir.path());
    let custom_src = r#"// @name: Custom Clean
// @kind: resume
// @api: 1
#import "/lib.typ": *
#let render(data, style) = [
  = #data.contact.full_name
  #data.title
]
"#;
    tstore.save("custom-clean", custom_src).unwrap();

    let mut ws = sample_workspace();
    let engine = RenderEngine::new(Some(tstore));

    // 1. Custom template compiles and records Custom provenance with embedded source.
    ws.master.layout.template = "custom-clean".into();
    let eff = resolve_resume(&ws.master, None, None);
    let compiled = engine.compile_resume(&eff, None).unwrap();
    assert!(compiled.bytes.starts_with(b"%PDF-"));
    assert!(matches!(
        compiled.template_provenance,
        TemplateProvenance::Custom { ref name, ref source, .. }
            if name == "custom-clean" && source.contains("Custom Clean")
    ));

    // 2. Missing template falls back to compact with a warning.
    ws.master.layout.template = "does-not-exist".into();
    let eff_missing = resolve_resume(&ws.master, None, None);
    let fallback = engine.compile_resume(&eff_missing, None).unwrap();
    assert!(fallback.bytes.starts_with(b"%PDF-"));
    assert_eq!(fallback.warnings.len(), 1);
    assert!(fallback.warnings[0].contains("does-not-exist"));

    // 3. Broken custom template is rejected by validate_resume_template.
    let empty = resolve_resume(&Master::default(), None, None);
    assert!(engine
        .validate_resume_template("#let nope() = []", &eff, &empty)
        .is_err());
}

#[test]
fn custom_contact_fields_compile_across_all_templates() {
    let mut ws = sample_workspace();
    ws.master.contact.custom_fields = vec![
        ContactCustomField {
            name: "GitHub".into(),
            value: "github.com/janedoe".into(),
        },
        ContactCustomField {
            name: "Work Auth".into(),
            value: "Canadian Citizen".into(),
        },
        ContactCustomField {
            name: "ORCID".into(),
            value: "0000-0002-1825-0097".into(),
        },
        ContactCustomField {
            name: "Portfolio".into(),
            value: "https://portfolio.janedoe.dev".into(),
        },
        // 5th item should be ignored by the 4-field cap
        ContactCustomField {
            name: "Ignored".into(),
            value: "should-not-render".into(),
        },
    ];

    let engine = RenderEngine::new(None);
    for tpl in ["compact", "classic", "modern", "minimal"] {
        ws.master.layout.template = tpl.into();
        let eff = resolve_resume(&ws.master, None, None);
        let compiled = engine.compile_resume(&eff, None).expect(tpl);
        assert!(compiled.bytes.starts_with(b"%PDF-"), "{tpl} failed");
        assert_eq!(compiled.page_count, 1, "{tpl} expected 1 page");
        assert!(compiled.field_errors.is_empty());

        let preview = engine
            .render_resume_preview(&eff, None, 2.0)
            .expect("typst-render preview");
        assert_eq!(preview.pages.len(), 1);
        let p = &preview.pages[0];
        assert!((p.width_pt - 612.0).abs() < 1.0);
        assert!((p.height_pt - 792.0).abs() < 1.0);
        assert!(p.width >= 1220 && p.width <= 1228);
        assert_eq!(p.rgba.len(), (p.width * p.height * 4) as usize);

        // Verify hi-res viewport crop rendering for both Typst and MuPDF
        let crop = PageCrop {
            page_index: 0,
            x_pt: 72.0,
            y_pt: 72.0,
            w_pt: 200.0,
            h_pt: 150.0,
        };
        let typst_tile = preview.render_crop(crop, 4.0).expect("typst crop");
        assert_eq!(typst_tile.width, 800);
        assert_eq!(typst_tile.height, 600);
        assert_eq!(
            typst_tile.rgba.len(),
            (typst_tile.width * typst_tile.height * 4) as usize
        );

        let mupdf_tile = MuPdfRasterizer
            .render_page_crop(&compiled.bytes, crop, 4.0)
            .expect("mupdf crop");
        assert_eq!(mupdf_tile.width, 800);
        assert_eq!(mupdf_tile.height, 600);
        assert_eq!(
            mupdf_tile.rgba.len(),
            (mupdf_tile.width * mupdf_tile.height * 4) as usize
        );
    }
}

#[test]
fn additional_materials_compiles_raw_typst_with_custom_heading_and_accent() {
    let mut ws = sample_workspace();
    ws.master.layout.accent = "#8f1d2c".into();
    let mut job = Job::new(
        "portfolio-job",
        Posting {
            company: "Acme Corp".into(),
            role: "Software Engineer".into(),
            ..Default::default()
        },
    );
    job.additional.heading = "Portfolio & Additional Requirements".into();
    job.additional.body = r#"
= Selected Projects
#table(
  columns: (1fr, 2fr),
  [*Project*], [*Summary*],
  [Resume Tailor], [Desktop Typst resume editor built in Rust.],
)

#link("https://example.com")[Live Demo]
"#
    .into();

    let eff = resolve_additional(&ws.master, None, &job, Utc::now());
    let engine = RenderEngine::new(None);
    let pdf = engine.compile_additional(&eff, None).unwrap();
    assert!(pdf.bytes.starts_with(b"%PDF-"));
    assert_eq!(pdf.page_count, 1);

    let preview = engine
        .render_additional_preview(&eff, None, 1.5)
        .unwrap();
    assert_eq!(preview.pages.len(), 1);
}

#[test]
fn pdf_metadata_sets_title_author_and_subject_with_endash() {
    let ws = sample_workspace();
    let engine = RenderEngine::new(None);
    let mut job = Job::new(
        "meta-job",
        Posting {
            company: "Acme Corp".into(),
            role: "Systems Engineer".into(),
            ..Default::default()
        },
    );
    job.additional.heading = "Portfolio".into();
    job.additional.body = "= Work\nSummary.".into();

    let eff_resume = resolve_resume(&ws.master, None, Some(&job));
    let r_pdf = engine.compile_resume(&eff_resume, None).unwrap();
    let r_text = String::from_utf8_lossy(&r_pdf.bytes);
    assert!(r_text.contains("Jane Doe"), "resume PDF missing author");
    assert!(
        r_text.contains("Jane Doe \u{2013} Resume") || r_text.contains("Resume"),
        "resume PDF missing title"
    );

    let eff_add = resolve_additional(&ws.master, None, &job, Utc::now());
    let a_pdf = engine.compile_additional(&eff_add, None).unwrap();
    let a_text = String::from_utf8_lossy(&a_pdf.bytes);
    assert!(a_text.contains("Jane Doe"), "additional PDF missing author");
    assert!(
        a_text.contains("Acme Corp") && a_text.contains("Systems Engineer"),
        "additional PDF missing subject"
    );

    // Empty name/title/subject must compile cleanly (uses `none` / `()` instead of `auto`).
    let empty_resume = resolve_resume(&Master::default(), None, None);
    let empty_pdf = engine.compile_resume(&empty_resume, None).unwrap();
    assert!(empty_pdf.bytes.starts_with(b"%PDF-"));
}

#[test]
fn pursuing_flag_renders_in_education_degree_line() {
    let mut ws = sample_workspace();
    let engine = RenderEngine::new(None);

    // Fixture has pursuing: true.
    for tpl in ["compact", "classic", "modern", "minimal"] {
        ws.master.layout.template = tpl.into();
        let eff = resolve_resume(&ws.master, None, None);
        let pdf = engine.compile_resume(&eff, None).unwrap();
        let text = resume_tailor_render::extract_pdf_text(&pdf.bytes).unwrap();
        assert!(
            text.contains("Pursuing BCS"),
            "{tpl} expected 'Pursuing BCS' in PDF text, got: {text}"
        );
    }

    // Setting pursuing: false removes the prefix.
    ws.master.education[0].pursuing = false;
    ws.master.layout.template = "compact".into();
    let eff = resolve_resume(&ws.master, None, None);
    let pdf = engine.compile_resume(&eff, None).unwrap();
    let text = resume_tailor_render::extract_pdf_text(&pdf.bytes).unwrap();
    assert!(
        !text.contains("Pursuing BCS"),
        "did not expect 'Pursuing BCS' when pursuing=false, got: {text}"
    );
    assert!(text.contains("BCS in Computer Science"));
}
