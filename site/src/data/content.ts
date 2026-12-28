export const version = __APP_VERSION__;
export const repoUrl = "https://github.com/Anson2251/resume-tailor";
export const releasesUrl = `${repoUrl}/releases`;
export const latestReleaseUrl = `${repoUrl}/releases/latest`;
export const changelogUrl = `${repoUrl}/blob/main/RELEASE_NOTES.md`;
export const licenseUrl = `${repoUrl}/blob/main/LICENSE`;

export const statsBand = [
    { label: "Inheritance", value: "3", unit: "layers" },
    { label: "Built-in templates", value: "7", unit: "typst" },
    { label: "Bundled fonts", value: "10", unit: "families" },
    { label: "Agent bridge", value: "2", unit: "mcp modes" },
];

export const typesettingRows: string[][] = [
    ["Resume templates", "compact, classic, modern, minimal + custom .typ", "4+"],
    ["Letter templates", "classic, modern, minimal + custom .typ", "3+"],
    [
        "Sans-serif fonts",
        "Libertinus Sans, Source Sans 3, Lato, Atkinson Hyperlegible Next",
        "4",
    ],
    [
        "Serif fonts",
        "Libertinus Serif, EB Garamond, CMU Serif, TeX Gyre Termes, New Computer Modern",
        "5",
    ],
    ["Monospace fonts", "IBM Plex Mono, DejaVu Sans Mono", "2"],
];

export const mcpTools = [
    "get_effective_resume",
    "set_item_field",
    "set_contact",
    "set_letter",
    "render_preview",
    "export_pdf",
    "finalise_job",
    "list_manuals",
    "read_manual",
];

export const workspaceTreeSnippet = `<span class="tok-kw">resume-workspace/</span>
├── master.toml           <span class="tok-comment"># canonical contact, entries &amp; defaults</span>
├── notes/                <span class="tok-comment"># reusable project context (never exported)</span>
│   └── distributed-kv.md
└── <span class="tok-kw">Fall 2026/</span>            <span class="tok-comment"># pulse (application cycle)</span>
    ├── pulse.toml        <span class="tok-comment"># shared layout/template overrides</span>
    └── <span class="tok-kw">493075/</span>           <span class="tok-comment"># individual job application</span>
        ├── job.toml      <span class="tok-comment"># sparse field overrides &amp; visibility</span>
        ├── jd.md         <span class="tok-comment"># pasted or PDF-extracted job posting</span>
        ├── letter.md     <span class="tok-comment"># cover letter body in Markdown</span>
        ├── snapshots/    <span class="tok-comment"># immutable submitted snapshots</span>
        └── attachments/  <span class="tok-comment"># JD PDFs &amp; exported PDFs</span>`;

export const mcpConfigSnippet = `<span class="tok-comment">// Option A: stdio bridge (while Resume Tailor is open)</span>
{
  <span class="tok-str">"mcpServers"</span>: {
    <span class="tok-str">"resume-tailor"</span>: {
      <span class="tok-str">"command"</span>: <span class="tok-str">"resume-tailor"</span>,
      <span class="tok-str">"args"</span>: [<span class="tok-str">"mcp"</span>]
    }
  }
}

<span class="tok-comment">// Option B: embedded Streamable HTTP (default on launch)</span>
<span class="tok-fn">http://127.0.0.1:8787/mcp</span>`;

export const fairUseRules = [
    {
        name: "Everything exported is true",
        description:
            "Real employers, dates, degrees, skills, and outcomes you can defend in an interview.",
    },
    {
        name: "No fabrication",
        description:
            "Do not invent experience, inflate metrics, or stuff posting keywords for skills you do not hold, whether manually or through an MCP agent.",
    },
    {
        name: "Check local GenAI policy",
        description:
            "Some universities and employers restrict AI use in applications. If yours bans it, leave MCP off and use the workbench directly.",
    },
];
