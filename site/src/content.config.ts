import { defineCollection } from "astro:content";
import { docsSchema } from "@astrojs/starlight/schema";
import { readFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(here, "..", "..");
const releaseNotesPath = path.join(repoRoot, "RELEASE_NOTES.md");
const repoUrl = "https://github.com/Anson2251/resume-tailor";

function stripLeadingH1(markdown: string): string {
    return markdown.replace(/^#\s+.+?\r?\n+/, "");
}

const ALERT_MAP: Record<string, { kind: string; title: string }> = {
    note: { kind: "note", title: "Note" },
    tip: { kind: "tip", title: "Tip" },
    important: { kind: "note", title: "Important" },
    warning: { kind: "caution", title: "Warning" },
    caution: { kind: "danger", title: "Caution" },
};

function convertGitHubAlerts(markdown: string): string {
    const lines = markdown.split(/\r?\n/);
    const out: string[] = [];
    let i = 0;

    while (i < lines.length) {
        const match = /^>\s*\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\s*$/i.exec(lines[i]);
        if (!match) {
            out.push(lines[i]);
            i += 1;
            continue;
        }

        const cfg = ALERT_MAP[match[1].toLowerCase()] ?? { kind: "note", title: "Note" };
        const bodyLines: string[] = [];
        i += 1;
        while (i < lines.length && /^>/.test(lines[i])) {
            bodyLines.push(lines[i].replace(/^>\s?/, ""));
            i += 1;
        }

        out.push(
            `<aside aria-label="${cfg.title}" class="starlight-aside starlight-aside--${cfg.kind}">`,
        );
        out.push(`<p class="starlight-aside__title">${cfg.title}</p>`);
        out.push(`<div class="starlight-aside__content">`);
        out.push("");
        out.push(...bodyLines);
        out.push("");
        out.push(`</div>`);
        out.push(`</aside>`);
    }

    return out.join("\n");
}

export const collections = {
    docs: defineCollection({
        loader: {
            name: "resume-tailor-changelog",
            load: async ({ store, parseData, renderMarkdown, generateDigest, watcher }) => {
                const raw = await readFile(releaseNotesPath, "utf8");
                const body = convertGitHubAlerts(stripLeadingH1(raw));
                const id = "changelog";
                const filePath = "src/content/docs/changelog.md";

                const parsed = await parseData({
                    id,
                    data: {
                        title: "Release Notes",
                        description:
                            "Version history and release notes for Resume Tailor, from v0.1.0 to the Rust + GPUI + Typst rewrite.",
                        editUrl: `${repoUrl}/edit/main/RELEASE_NOTES.md`,
                        tableOfContents: { minHeadingLevel: 2, maxHeadingLevel: 3 },
                    },
                    filePath,
                });

                const rendered = await renderMarkdown(body, {
                    fileURL: pathToFileURL(releaseNotesPath),
                });

                store.set({
                    id,
                    data: parsed,
                    body,
                    filePath,
                    digest: generateDigest(raw),
                    rendered,
                });

                watcher?.add(releaseNotesPath);
            },
        },
        schema: docsSchema(),
    }),
};
