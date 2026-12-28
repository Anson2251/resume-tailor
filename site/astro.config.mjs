import { readFileSync } from "node:fs";
import { defineConfig } from "astro/config";
import starlight from "@astrojs/starlight";

function readCargoVersion() {
    const cargoToml = readFileSync(new URL("../Cargo.toml", import.meta.url), "utf8");
    const section = cargoToml.match(/\[workspace\.package\]([\s\S]*?)(?:\n\[|$)/);
    const match = section?.[1].match(/^\s*version\s*=\s*"([^"]+)"/m);
    if (!match) {
        throw new Error("Could not find [workspace.package] version in Cargo.toml");
    }
    return match[1];
}

const appVersion = readCargoVersion();
const siteOrigin = process.env.SITE_ORIGIN || undefined;
const basePath = process.env.BASE_PATH || "/";
const repository = "https://github.com/Anson2251/resume-tailor";

export default defineConfig({
    ...(siteOrigin ? { site: siteOrigin } : {}),
    base: basePath,
    trailingSlash: "always",
    vite: {
        define: {
            __APP_VERSION__: JSON.stringify(appVersion),
        },
    },
    integrations: [
        starlight({
            title: "Resume Tailor",
            description:
                "Local-first resume and cover letter workbench built with Rust, GPUI, and Typst.",
            disable404Route: true,
            customCss: [
                "./src/styles/tokens.css",
                "./src/styles/fonts.css",
                "./src/styles/docs.css",
            ],
            sidebar: [
                { label: "Home", link: "/" },
                { label: "Release Notes", link: "/changelog/" },
            ],
            social: [{ icon: "github", label: "GitHub", href: repository }],
        }),
    ],
});
