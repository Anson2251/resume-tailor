use resume_tailor_mcp::*;
use resume_tailor_render::RenderEngine;
use resume_tailor_store::WorkspaceStore;
use rmcp::model::{Prompt, Tool};
use serde_json::json;
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

fn temp_dir() -> TempDir {
    #[cfg(unix)]
    {
        TempDir::new_in("/tmp").unwrap()
    }
    #[cfg(not(unix))]
    {
        TempDir::new().unwrap()
    }
}

#[test]
fn all_tool_and_prompt_schemas_deserialize_into_rmcp_types() {
    let tools = tool_definitions();
    assert!(!tools.is_empty());
    for raw in &tools {
        let parsed: Tool = serde_json::from_value(raw.clone())
            .unwrap_or_else(|e| panic!("tool schema failed to parse as rmcp::Tool: {e}\n{raw}"));
        assert!(!parsed.name.is_empty());
    }

    let prompts = prompt_definitions();
    assert_eq!(prompts.len(), 3);
    for raw in &prompts {
        let parsed: Prompt = serde_json::from_value(raw.clone())
            .unwrap_or_else(|e| panic!("prompt schema failed to parse as rmcp::Prompt: {e}\n{raw}"));
        assert!(!parsed.name.is_empty());
        assert!(get_prompt(&parsed.name).is_ok());
    }
}

#[test]
fn headless_mode_is_rejected_with_clear_error() {
    let dir = temp_dir();
    let sock = dir.path().join("nonexistent.sock");
    let client = IpcClient::new(&sock);
    let err = client.call(1, "list_pulses", json!({})).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("GUI is not running"));
    assert!(msg.contains("headless MCP mode is intentionally unsupported"));
}

#[test]
fn end_to_end_ipc_bridge_dispatch_ordering_dry_run_and_pdf_export() {
    let dir = temp_dir();
    let ws_dir = dir.path().join("COOP");
    let sock = dir.path().join("gui.sock");

    let store = WorkspaceStore::new(&ws_dir);
    let (_, mut ws) = store.init().unwrap();
    ws.master.contact.full_name = "Jane Doe".into();
    ws.master.default_title = "Software Intern".into();
    store.save_master(&ws.master).unwrap();

    let state = Arc::new(Mutex::new(ws));
    let state_srv = state.clone();
    let store_srv = store.clone();

    let _server = IpcServer::start(&sock, move |req| {
        let mut guard = state_srv.lock().unwrap();
        let engine = RenderEngine::new(None);
        match dispatch_tool(&mut guard, &store_srv, &engine, None, &req.tool, &req.arguments) {
            Ok(val) => IpcResponse {
                id: req.id,
                ok: true,
                result: Some(val),
                error: None,
            },
            Err(err) => IpcResponse {
                id: req.id,
                ok: false,
                result: None,
                error: Some(err),
            },
        }
    })
    .unwrap();

    let client = IpcClient::new(&sock);

    // 1. Create pulse & job over IPC.
    let r = client
        .call(1, "create_pulse", json!({ "name": "Cycle 2" }))
        .unwrap();
    assert!(r.ok, "{r:?}");

    let r = client
        .call(
            2,
            "create_job",
            json!({
                "pulse": "Cycle 2",
                "handle": "493075",
                "company": "Acme",
                "role": "Rust Intern",
                "posting_id": "493075"
            }),
        )
        .unwrap();
    assert!(r.ok, "{r:?}");

    // 2. Add two experience items (one normal, one hidden_by_default).
    let r1 = client
        .call(
            3,
            "add_item",
            json!({
                "section": "experience",
                "id": "exp-acme",
                "fields": { "role": "Backend Intern", "company": "Acme", "bullets": "- Built APIs" }
            }),
        )
        .unwrap();
    assert!(r1.ok, "{r1:?}");

    let r2 = client
        .call(
            4,
            "add_item",
            json!({
                "section": "experience",
                "id": "exp-niche",
                "hidden_by_default": true,
                "fields": { "role": "TA", "company": "UW", "bullets": "- Graded labs" }
            }),
        )
        .unwrap();
    assert!(r2.ok, "{r2:?}");

    // 3. Turn on exp-niche for this job and move it to top — returns resolved order with labels!
    let r3 = client
        .call(
            5,
            "show_items",
            json!({
                "scope": { "kind": "job", "pulse": "Cycle 2", "handle": "493075" },
                "item_ids": ["exp-niche"]
            }),
        )
        .unwrap();
    assert!(r3.ok, "{r3:?}");

    let r4 = client
        .call(
            6,
            "move_item",
            json!({
                "scope": { "kind": "job", "pulse": "Cycle 2", "handle": "493075" },
                "item_id": "exp-niche",
                "position": "top"
            }),
        )
        .unwrap();
    assert!(r4.ok, "{r4:?}");
    let items = r4.result.unwrap()["items"].as_array().unwrap().clone();
    assert_eq!(items[0]["id"], "exp-niche");
    assert_eq!(items[0]["label"], "TA");
    assert_eq!(items[0]["visible"], true);
    assert_eq!(items[1]["id"], "exp-acme");

    // 4. Dry-run master edit returns impact report without mutating master.
    let dry = client
        .call(
            7,
            "set_item_field",
            json!({
                "scope": { "kind": "master" },
                "item_id": "exp-acme",
                "field": "bullets",
                "value": "- Rewritten",
                "dry_run": true
            }),
        )
        .unwrap();
    assert!(dry.ok, "{dry:?}");
    let dry_res = dry.result.unwrap();
    assert_eq!(dry_res["dry_run"], true);
    assert_eq!(dry_res["impact"]["inheriting_jobs"].as_array().unwrap().len(), 1);
    assert_eq!(state.lock().unwrap().master.experience[0].bullets, "- Built APIs");

    // 5. Finalise job & export PDF over IPC.
    let fin = client
        .call(
            8,
            "finalise_job",
            json!({ "pulse": "Cycle 2", "handle": "493075", "label": "Submitted" }),
        )
        .unwrap();
    assert!(fin.ok, "{fin:?}");

    let pdf = client
        .call(
            9,
            "export_pdf",
            json!({ "pulse": "Cycle 2", "handle": "493075", "kind": "resume" }),
        )
        .unwrap();
    assert!(pdf.ok, "{pdf:?}");
    let pdf_res = pdf.result.unwrap();
    assert_eq!(pdf_res["page_count"], 1);
    let pdf_path = std::path::PathBuf::from(pdf_res["path"].as_str().unwrap());
    assert!(std::fs::read(&pdf_path).unwrap().starts_with(b"%PDF-"));

    // 6. Set resume title & summary via set_resume_header (master + job override + reset).
    let hdr_master = client
        .call(
            10,
            "set_resume_header",
            json!({
                "scope": { "kind": "master" },
                "title": "Systems Software Intern",
                "summary": "CS student building **fast** Rust tools (~82% speedup)."
            }),
        )
        .unwrap();
    assert!(hdr_master.ok, "{hdr_master:?}");
    let hdr_val = hdr_master.result.unwrap();
    assert_eq!(hdr_val["title"]["value"], "Systems Software Intern");
    assert_eq!(
        hdr_val["summary"]["value"],
        "CS student building **fast** Rust tools (~82% speedup)."
    );

    let hdr_job = client
        .call(
            11,
            "set_resume_header",
            json!({
                "scope": { "kind": "job", "pulse": "Cycle 2", "handle": "493075" },
                "summary": "Tailored summary for Acme Rust Intern (~13s builds)."
            }),
        )
        .unwrap();
    assert!(hdr_job.ok, "{hdr_job:?}");
    let hdr_job_val = hdr_job.result.unwrap();
    assert_eq!(hdr_job_val["summary"]["source"], "job");
    assert_eq!(hdr_job_val["title"]["source"], "master");

    let hdr_reset = client
        .call(
            12,
            "set_resume_header",
            json!({
                "scope": { "kind": "job", "pulse": "Cycle 2", "handle": "493075" },
                "reset_summary": true
            }),
        )
        .unwrap();
    assert!(hdr_reset.ok, "{hdr_reset:?}");
    assert_eq!(hdr_reset.result.unwrap()["summary"]["source"], "master");

    // 7. move_section supports relative positions in string ("before:experience", "after:skills"),
    //    stringified JSON ("{\"before\":\"experience\"}"), and object forms.
    let mv1 = client
        .call(
            13,
            "move_section",
            json!({
                "scope": { "kind": "job", "pulse": "Cycle 2", "handle": "493075" },
                "section_id": "projects",
                "position": "before:experience"
            }),
        )
        .unwrap();
    assert!(mv1.ok, "{mv1:?}");
    let secs1: Vec<String> = mv1.result.unwrap()["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap().to_string())
        .collect();
    let idx_proj = secs1.iter().position(|s| s == "projects").unwrap();
    let idx_exp = secs1.iter().position(|s| s == "experience").unwrap();
    assert!(idx_proj < idx_exp, "projects should be before experience: {secs1:?}");

    let mv2 = client
        .call(
            14,
            "move_section",
            json!({
                "scope": { "kind": "job", "pulse": "Cycle 2", "handle": "493075" },
                "section_id": "skills",
                "position": "{\"before\":\"experience\"}"
            }),
        )
        .unwrap();
    assert!(mv2.ok, "{mv2:?}");
    let secs2: Vec<String> = mv2.result.unwrap()["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap().to_string())
        .collect();
    let idx_skills = secs2.iter().position(|s| s == "skills").unwrap();
    let idx_exp2 = secs2.iter().position(|s| s == "experience").unwrap();
    assert!(idx_skills < idx_exp2, "skills should be before experience: {secs2:?}");

    let mv3 = client
        .call(
            15,
            "move_section",
            json!({
                "scope": { "kind": "job", "pulse": "Cycle 2", "handle": "493075" },
                "section_id": "projects",
                "position": { "after": "experience" }
            }),
        )
        .unwrap();
    assert!(mv3.ok, "{mv3:?}");
    let secs3: Vec<String> = mv3.result.unwrap()["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap().to_string())
        .collect();
    let idx_proj3 = secs3.iter().position(|s| s == "projects").unwrap();
    let idx_exp3 = secs3.iter().position(|s| s == "experience").unwrap();
    assert!(idx_proj3 > idx_exp3, "projects should be after experience: {secs3:?}");

    // 8. UUID item IDs are exposed as bijective readable sentences and decoded back on input.
    let raw_uuid = "9fffd019-55bb-40f9-8601-e3d755f24116";
    let add_uuid = client
        .call(
            16,
            "add_item",
            json!({
                "section": "experience",
                "id": raw_uuid,
                "fields": { "role": "Club Founder", "company": "DL Club", "bullets": "- Led 8 members" }
            }),
        )
        .unwrap();
    assert!(add_uuid.ok, "{add_uuid:?}");
    let readable_id = add_uuid.result.unwrap()["id"].as_str().unwrap().to_string();
    assert_ne!(readable_id, raw_uuid, "UUID should be encoded as readable sentence");
    assert_eq!(decode_id(&readable_id), raw_uuid);

    // Mutate and move the UUID item using ONLY its readable sentence ID.
    let edit_uuid = client
        .call(
            17,
            "set_item_field",
            json!({
                "scope": { "kind": "job", "pulse": "Cycle 2", "handle": "493075" },
                "item_id": readable_id,
                "field": "bullets",
                "value": "- Led **8-member** deep learning club (~20 workshops)."
            }),
        )
        .unwrap();
    assert!(edit_uuid.ok, "{edit_uuid:?}");

    let move_uuid = client
        .call(
            18,
            "move_item",
            json!({
                "scope": { "kind": "job", "pulse": "Cycle 2", "handle": "493075" },
                "item_id": "exp-acme",
                "position": format!("before:{readable_id}")
            }),
        )
        .unwrap();
    assert!(move_uuid.ok, "{move_uuid:?}");
    let moved_items = move_uuid.result.unwrap()["items"].as_array().unwrap().clone();
    let idx_acme = moved_items.iter().position(|i| i["id"] == "exp-acme").unwrap();
    let idx_uuid = moved_items.iter().position(|i| i["id"] == readable_id).unwrap();
    assert!(idx_acme < idx_uuid, "exp-acme should be before readable UUID item");

    // 9. set_section_settings (2-col row <-> 1-col) & set_layout_style (page columns / density).
    let sec_row = client
        .call(
            19,
            "set_section_settings",
            json!({
                "scope": { "kind": "job", "pulse": "Cycle 2", "handle": "493075" },
                "section_id": "skills",
                "direction": "row"
            }),
        )
        .unwrap();
    assert!(sec_row.ok, "{sec_row:?}");
    let skills_sec = sec_row.result.unwrap()["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "skills")
        .unwrap()
        .clone();
    assert_eq!(skills_sec["direction"], "row");

    let sec_col = client
        .call(
            20,
            "set_section_settings",
            json!({
                "scope": { "kind": "job", "pulse": "Cycle 2", "handle": "493075" },
                "section_id": "skills",
                "direction": "col"
            }),
        )
        .unwrap();
    assert!(sec_col.ok, "{sec_col:?}");
    let skills_sec2 = sec_col.result.unwrap()["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "skills")
        .unwrap()
        .clone();
    assert_eq!(skills_sec2["direction"], "col");

    let layout = client
        .call(
            21,
            "set_layout_style",
            json!({
                "scope": { "kind": "job", "pulse": "Cycle 2", "handle": "493075" },
                "columns": "2",
                "density": 0.9
            }),
        )
        .unwrap();
    assert!(layout.ok, "{layout:?}");
    let style = layout.result.unwrap()["style"].clone();
    assert_eq!(style["columns"]["value"], "2");
}

#[test]
fn manual_tools_list_and_read_over_ipc() {
    let dir = temp_dir();
    let ws_dir = dir.path().join("MANUALS");
    let sock = dir.path().join("gui.sock");

    let store = WorkspaceStore::new(&ws_dir);
    let (_, ws) = store.init().unwrap();
    let state = Arc::new(Mutex::new(ws));
    let state_srv = state.clone();
    let store_srv = store.clone();

    let _server = IpcServer::start(&sock, move |req| {
        let mut guard = state_srv.lock().unwrap();
        let engine = RenderEngine::new(None);
        match dispatch_tool(&mut guard, &store_srv, &engine, None, &req.tool, &req.arguments) {
            Ok(val) => IpcResponse {
                id: req.id,
                ok: true,
                result: Some(val),
                error: None,
            },
            Err(err) => IpcResponse {
                id: req.id,
                ok: false,
                result: None,
                error: Some(err),
            },
        }
    })
    .unwrap();

    let client = IpcClient::new(&sock);

    // 1. list_manuals returns all 5 bundled manuals.
    let listed = client.call(1, "list_manuals", json!({})).unwrap();
    assert!(listed.ok, "{listed:?}");
    let items = listed.result.unwrap()["manuals"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(items.len(), 5);
    assert!(items.iter().any(|m| m["name"] == "resume-tailor-system"));
    assert!(items.iter().any(|m| m["name"] == "cover-letter-writer"));
    assert!(items.iter().any(|m| m["name"] == "skill-brainstorm"));
    assert!(items.iter().any(|m| m["name"] == "resume-answer-sheet"));
    assert!(items.iter().any(|m| m["name"] == "humanizer"));

    // 2. read_manual returns full body and metadata for a valid manual.
    let sys = client
        .call(2, "read_manual", json!({ "name": "resume-tailor-system" }))
        .unwrap();
    assert!(sys.ok, "{sys:?}");
    let sys_val = sys.result.unwrap();
    assert_eq!(sys_val["name"], "resume-tailor-system");
    let body = sys_val["body"].as_str().unwrap();
    assert!(body.contains("Master -> Pulse -> Job"));
    assert!(body.contains("set_item_field"));
    assert_eq!(sys_val["chars"].as_u64().unwrap() as usize, body.chars().count());

    // 3. read_manual returns a helpful error for unknown or empty names.
    let unknown = client
        .call(3, "read_manual", json!({ "name": "does-not-exist" }))
        .unwrap();
    assert!(!unknown.ok);
    let err = unknown.error.unwrap();
    assert!(err.contains("Unknown manual"));
    assert!(err.contains("humanizer"));

    let missing = client.call(4, "read_manual", json!({})).unwrap();
    assert!(!missing.ok);
    assert!(missing.error.unwrap().contains("Manual name is required"));

    // 4. Contextual _hint on get_effective_resume and get_jd.
    assert!(client.call(5, "create_pulse", json!({ "name": "P1" })).unwrap().ok);
    assert!(
        client
            .call(6, "create_job", json!({ "pulse": "P1", "handle": "j1" }))
            .unwrap()
            .ok
    );

    let thin_res = client
        .call(7, "get_effective_resume", json!({ "pulse": "P1", "handle": "j1" }))
        .unwrap();
    assert!(thin_res.ok);
    assert!(thin_res.result.unwrap()["_hint"]
        .as_str()
        .unwrap()
        .contains("skill-brainstorm"));

    let empty_jd = client
        .call(8, "get_jd", json!({ "pulse": "P1", "handle": "j1" }))
        .unwrap();
    assert!(empty_jd.ok);
    assert!(empty_jd.result.unwrap()["_hint"]
        .as_str()
        .unwrap()
        .contains("No JD is saved"));

    assert!(
        client
            .call(
                9,
                "set_jd",
                json!({ "pulse": "P1", "handle": "j1", "text": "Looking for a Rust engineer" })
            )
            .unwrap()
            .ok
    );
    let filled_jd = client
        .call(10, "get_jd", json!({ "pulse": "P1", "handle": "j1" }))
        .unwrap();
    assert!(filled_jd.ok);
    let jd_hint = filled_jd.result.unwrap()["_hint"].as_str().unwrap().to_string();
    assert!(jd_hint.contains("cover-letter-writer"));
    assert!(jd_hint.contains("humanizer"));
}

#[test]
fn set_contact_updates_master_contact_over_ipc() {
    let dir = temp_dir();
    let ws_dir = dir.path().join("ws");
    let sock = dir.path().join("gui.sock");

    let store = WorkspaceStore::new(&ws_dir);
    let (_, ws) = store.init().unwrap();
    let state = Arc::new(Mutex::new(ws));
    let state_srv = state.clone();
    let store_srv = store.clone();

    let _server = IpcServer::start(&sock, move |req| {
        let mut guard = state_srv.lock().unwrap();
        let engine = RenderEngine::new(None);
        match dispatch_tool(&mut guard, &store_srv, &engine, None, &req.tool, &req.arguments) {
            Ok(val) => IpcResponse {
                id: req.id,
                ok: true,
                result: Some(val),
                error: None,
            },
            Err(err) => IpcResponse {
                id: req.id,
                ok: false,
                result: None,
                error: Some(err),
            },
        }
    })
    .unwrap();

    let client = IpcClient::new(&sock);

    // Partial update: only supplied fields change; custom_fields replaces the list.
    let updated = client
        .call(
            1,
            "set_contact",
            json!({
                "full_name": "Jane Doe",
                "email": "jane@example.com",
                "location": "Waterloo, ON",
                "custom_fields": [
                    { "name": "GitHub", "value": "github.com/jane" },
                    { "name": "Portfolio", "value": "jane.dev" }
                ]
            }),
        )
        .unwrap();
    assert!(updated.ok, "{updated:?}");
    let contact = updated.result.unwrap()["contact"].clone();
    assert_eq!(contact["full_name"], "Jane Doe");
    assert_eq!(contact["email"], "jane@example.com");
    assert_eq!(contact["phone"], "");
    assert_eq!(contact["custom_fields"].as_array().unwrap().len(), 2);

    // Persisted to master.toml.
    let saved = store.load_workspace().unwrap();
    assert_eq!(saved.master.contact.full_name, "Jane Doe");
    assert_eq!(saved.master.contact.custom_fields.len(), 2);

    // Empty string clears a field; [] clears the custom fields; omitted fields stay.
    let cleared = client
        .call(
            2,
            "set_contact",
            json!({ "location": "", "custom_fields": [] }),
        )
        .unwrap();
    assert!(cleared.ok, "{cleared:?}");
    let contact = cleared.result.unwrap()["contact"].clone();
    assert_eq!(contact["location"], "");
    assert_eq!(contact["full_name"], "Jane Doe");
    assert!(contact.get("custom_fields").is_none());

    // No fields, out-of-range custom fields, and bad item shapes are rejected.
    let empty = client.call(3, "set_contact", json!({})).unwrap();
    assert!(!empty.ok);
    assert!(empty.error.unwrap().contains("provide at least one"));

    let five: Vec<_> = (0..5)
        .map(|i| json!({ "name": format!("F{i}"), "value": format!("v{i}") }))
        .collect();
    let too_many = client
        .call(4, "set_contact", json!({ "custom_fields": five }))
        .unwrap();
    assert!(!too_many.ok);
    assert!(too_many.error.unwrap().contains("at most 4"));

    let bad_shape = client
        .call(
            5,
            "set_contact",
            json!({ "custom_fields": [{ "name": "GitHub" }] }),
        )
        .unwrap();
    assert!(!bad_shape.ok);
    assert!(bad_shape.error.unwrap().contains("missing 'value'"));
}
