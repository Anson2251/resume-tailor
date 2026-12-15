/// License metadata and full text for a font family bundled with Resume Tailor.
#[derive(Debug, Clone, Copy)]
pub struct FontLicense {
    pub family: &'static str,
    pub spdx: &'static str,
    pub text: &'static str,
}

const BUNDLED_FONT_LICENSES: &[FontLicense] = &[
    FontLicense {
        family: "Atkinson Hyperlegible Next",
        spdx: "OFL-1.1",
        text: include_str!("../assets/fonts/sans/atkinson-hyperlegible-next/OFL.txt"),
    },
    FontLicense {
        family: "CMU Serif",
        spdx: "OFL-1.1",
        text: include_str!("../assets/fonts/serif/cmu-serif/OFL.txt"),
    },
    FontLicense {
        family: "EB Garamond",
        spdx: "OFL-1.1",
        text: include_str!("../assets/fonts/serif/eb-garamond/OFL.txt"),
    },
    FontLicense {
        family: "IBM Plex Mono",
        spdx: "OFL-1.1",
        text: include_str!("../assets/fonts/mono/ibm-plex-mono/OFL.txt"),
    },
    FontLicense {
        family: "Lato",
        spdx: "OFL-1.1",
        text: include_str!("../assets/fonts/sans/lato/OFL.txt"),
    },
    FontLicense {
        family: "Libertinus Sans",
        spdx: "OFL-1.1",
        text: include_str!("../assets/fonts/sans/libertinus-sans/OFL.txt"),
    },
    FontLicense {
        family: "Source Sans 3",
        spdx: "OFL-1.1",
        text: include_str!("../assets/fonts/sans/source-sans-3/OFL.txt"),
    },
    FontLicense {
        family: "TeX Gyre Termes",
        spdx: "GUST-Font-License-1.0",
        text: include_str!("../assets/fonts/serif/tex-gyre-termes/GUST-FONT-LICENSE.txt"),
    },
    FontLicense {
        family: "Typst Built-in Fonts",
        spdx: "",
        text: "Bundled via the `typst-assets` crate:\n\
               - Libertinus Serif: SIL Open Font License 1.1 (OFL-1.1)\n\
               - New Computer Modern: GUST Font License 1.0 (GFL-1.0)\n\
               - DejaVu Sans Mono: Bitstream Vera / Arev / Public Domain font license",
    },
];

/// Return all bundled font licenses in deterministic order.
pub fn bundled_font_licenses() -> &'static [FontLicense] {
    BUNDLED_FONT_LICENSES
}
