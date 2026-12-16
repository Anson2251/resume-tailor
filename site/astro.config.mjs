import { defineConfig } from "astro/config";
import starlight from "@astrojs/starlight";

const siteOrigin = process.env.SITE_ORIGIN || undefined;
const basePath = process.env.BASE_PATH || "/";
const repository = "https://github.com/Anson2251/resume-tailor";

export default defineConfig({
    ...(siteOrigin ? { site: siteOrigin } : {}),
    base: basePath,
    trailingSlash: "always",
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
