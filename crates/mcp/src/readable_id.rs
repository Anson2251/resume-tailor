use serde_json::{Map, Value};
use uuid::Uuid;

/// Separator joining words of a `uuid-readable-rs` sentence.
/// `.` never appears in any `uuid-readable-rs` dictionary word, and keeping original casing
/// makes `encode_uuid` <-> `decode_uuid` a 100% stateless, lossless bijection across all 2^128 UUIDs.
const WORD_SEP: char = '.';

/// Returns `Some(Uuid)` only when `s` is a canonical 36-character hyphenated UUID
/// (`xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`), avoiding false positives on arbitrary strings.
fn parse_canonical_uuid(s: &str) -> Option<Uuid> {
    if s.len() != 36 {
        return None;
    }
    let bytes = s.as_bytes();
    if bytes[8] != b'-' || bytes[13] != b'-' || bytes[18] != b'-' || bytes[23] != b'-' {
        return None;
    }
    Uuid::parse_str(s).ok()
}

/// Convert a `Uuid` into a dot-separated readable ID via `uuid-readable-rs`
/// (e.g. `Stanleigh.Ahron.Fiedling.the.stick.of.Ruthven.mourns.Trillbee.Barry.Burkley.and.20.fine.rabbits`).
pub fn encode_uuid(id: Uuid) -> String {
    uuid_readable_rs::generate_from(id).replace(' ', &WORD_SEP.to_string())
}

/// Convert a canonical UUID string into a dot-separated readable ID.
/// Non-UUID IDs (e.g. human slugs like `"exp-acme"`) are returned unchanged.
pub fn encode_id(raw: &str) -> String {
    match parse_canonical_uuid(raw) {
        Some(u) => encode_uuid(u),
        None => raw.to_string(),
    }
}

/// Decode an inbound MCP ID: supports dot-separated readable IDs, space-separated readable
/// sentences, raw UUIDs, and regular non-UUID slugs (returned unchanged).
pub fn decode_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Ok(u) = uuid_readable_rs::generate_inverse(trimmed.replace(WORD_SEP, " ")) {
        return u.to_string();
    }
    raw.to_string()
}

/// Decode an inbound UUID from a dot-separated readable ID, space-separated readable sentence,
/// or raw UUID string.
pub fn decode_uuid(raw: &str) -> Result<Uuid, String> {
    let trimmed = raw.trim();
    if let Ok(u) = Uuid::parse_str(trimmed) {
        return Ok(u);
    }
    uuid_readable_rs::generate_inverse(trimmed.replace(WORD_SEP, " "))
        .map_err(|e| format!("invalid readable UUID '{raw}': {e}"))
}

/// Recursively rewrite all canonical UUID strings and object keys in an outbound MCP JSON value
/// into dot-separated readable IDs so LLMs never have to copy raw hex UUIDs.
pub fn encode_json_uuids(val: Value) -> Value {
    match val {
        Value::String(s) => Value::String(encode_id(&s)),
        Value::Array(arr) => Value::Array(arr.into_iter().map(encode_json_uuids).collect()),
        Value::Object(map) => {
            let mut out = Map::with_capacity(map.len());
            for (k, v) in map {
                out.insert(encode_id(&k), encode_json_uuids(v));
            }
            Value::Object(out)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn canonical_uuid_roundtrips_as_dot_separated_id() {
        let u = Uuid::parse_str("9fffd019-55bb-40f9-8601-e3d755f24116").unwrap();
        let encoded = encode_id(&u.to_string());
        assert_ne!(encoded, u.to_string());
        assert!(!encoded.contains(' '), "encoded ID must not contain spaces: {encoded}");
        assert_eq!(encoded.split('.').count(), 15, "expected 15 dot-separated tokens: {encoded}");
        assert_eq!(decode_id(&encoded), u.to_string());
        assert_eq!(decode_uuid(&encoded).unwrap(), u);
        // Raw UUID still accepted.
        assert_eq!(decode_id(&u.to_string()), u.to_string());
    }

    #[test]
    fn edge_case_internal_hyphens_underscores_and_mixed_case_roundtrip_statelessly() {
        // Real UUIDs whose dictionary words contain internal hyphens (`Anna-Maria`, `man-eater`,
        // `old-fashioned`), underscores (`La_Verne`), and mid-word capitals (`McMillan`, `McKittrick`).
        let edge_sentences = [
            "Anna-Maria McMillan McComb the man-eater of McKittrick mourns Trillbee Barry Burkley and 20 old-fashioned rabbits",
            "Barbara-Anne La_Verne McNair the felo-de-se of McCaulley mourns Jean-Claude Marie-Jeanne Burkley and 5 wide-eyed rabbits",
        ];
        for sentence in edge_sentences {
            let u = uuid_readable_rs::generate_inverse(sentence)
                .unwrap_or_else(|e| panic!("test fixture sentence invalid: {e}"));
            let encoded = encode_uuid(u);
            assert!(!encoded.contains(' '), "encoded ID must not contain spaces: {encoded}");
            assert_eq!(encoded.split('.').count(), 15);
            // 100% stateless round-trip with no cache required.
            assert_eq!(decode_id(&encoded), u.to_string());
            assert_eq!(decode_uuid(&encoded).unwrap(), u);
            // Original space-separated sentence still accepted.
            assert_eq!(decode_id(sentence), u.to_string());
        }
    }

    #[test]
    fn malformed_or_unknown_ids_fail_decode_uuid_and_pass_through_decode_id() {
        assert_eq!(decode_id("not.a.valid.uuid.id"), "not.a.valid.uuid.id");
        assert!(decode_uuid("not.a.valid.uuid.id").is_err());
        assert!(decode_uuid("a.b.c.the.d.of.e.f.g.h.i.and.1.j.k").is_err());
    }

    #[test]
    fn non_uuid_slugs_pass_through_unchanged() {
        assert_eq!(encode_id("exp-acme"), "exp-acme");
        assert_eq!(decode_id("exp-acme"), "exp-acme");
        assert_eq!(encode_id("experience"), "experience");
    }

    #[test]
    fn json_walk_encodes_values_and_keys() {
        let u = "d777c9e8-4da1-430f-87dc-56fa9b760021";
        let input = json!({
            "id": u,
            "slug": "exp-acme",
            "items": [{ "id": u }],
            "overrides": {
                "d777c9e8-4da1-430f-87dc-56fa9b760021": { "role": "Lead" }
            }
        });
        let out = encode_json_uuids(input);
        let expected = encode_id(u);
        assert_eq!(out["id"], expected);
        assert_eq!(out["slug"], "exp-acme");
        assert_eq!(out["items"][0]["id"], expected);
        assert_eq!(out["overrides"][&expected]["role"], "Lead");
    }
}
