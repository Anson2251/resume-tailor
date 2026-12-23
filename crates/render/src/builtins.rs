use resume_tailor_store::{parse_template_header, StoredTemplate, TemplateKind, TemplateMeta};

pub const SHARED_LIB_TYP: &str = include_str!("templates/lib.typ");

const BUILTIN_RESUME: &[(&str, &str)] = &[
    ("compact", include_str!("templates/compact.typ")),
    ("classic", include_str!("templates/classic.typ")),
    ("modern", include_str!("templates/modern.typ")),
    ("minimal", include_str!("templates/minimal.typ")),
];

const BUILTIN_LETTER: &[(&str, &str)] = &[
    ("classic", include_str!("templates/letter_classic.typ")),
    ("modern", include_str!("templates/letter_modern.typ")),
    ("minimal", include_str!("templates/letter_minimal.typ")),
];

const BUILTIN_ADDITIONAL: &[(&str, &str)] = &[
    ("plain", include_str!("templates/additional_plain.typ")),
];

pub fn list_builtin_templates(kind: TemplateKind) -> Vec<TemplateMeta> {
    let slice = match kind {
        TemplateKind::Resume => BUILTIN_RESUME,
        TemplateKind::Letter => BUILTIN_LETTER,
        TemplateKind::Additional => BUILTIN_ADDITIONAL,
    };
    slice
        .iter()
        .map(|(id, src)| parse_template_header(id, src, true))
        .collect()
}

pub fn get_builtin_template(kind: TemplateKind, id: &str) -> Option<StoredTemplate> {
    let slice = match kind {
        TemplateKind::Resume => BUILTIN_RESUME,
        TemplateKind::Letter => BUILTIN_LETTER,
        TemplateKind::Additional => BUILTIN_ADDITIONAL,
    };
    slice.iter().find(|(k, _)| *k == id).map(|(k, src)| StoredTemplate {
        meta: parse_template_header(k, src, true),
        source: (*src).to_string(),
    })
}
