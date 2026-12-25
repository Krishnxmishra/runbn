// Builds the static landing page into website/dist.
// The repository is taken from GitHub Actions, the git remote, or RUNBN_REPO ("owner/name").
import { execFileSync } from "node:child_process";
import { cpSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const site = join(root, "website");
const out = join(site, "dist");

function fromRemote() {
  try {
    const url = execFileSync("git", ["remote", "get-url", "origin"], { cwd: root, encoding: "utf8", stdio: "pipe" });
    return url.match(/github\.com[:/](.+?)(\.git)?\s*$/)?.[1];
  } catch {
    return undefined;
  }
}
const repo = process.env.RUNBN_REPO || process.env.GITHUB_REPOSITORY || fromRemote();
if (!repo) console.warn("No GitHub repository found, so links use a placeholder. Set RUNBN_REPO=owner/name.");
const [owner, name] = (repo ?? "OWNER/runbn").split("/");

const brand = readFileSync(join(root, "src", "lib", "brand.ts"), "utf8");
const path = (key) => brand.match(new RegExp(`${key} =\\s*"([^"]+)"`))[1];
const values = {
  BUNNY: path("BUNNY"),
  WORD_RUN: path("WORD_RUN"),
  WORD_BN: path("WORD_BN"),
  REPO: `https://github.com/${owner}/${name}`,
  SITE: `https://${owner.toLowerCase()}.github.io/${name}`,
  DOWNLOAD: `https://github.com/${owner}/${name}/releases/latest/download/runbn-setup.exe`,
};

// Emptied rather than removed, so a running preview server does not get in the way.
mkdirSync(out, { recursive: true });
for (const item of readdirSync(out)) rmSync(join(out, item), { recursive: true, force: true });
for (const item of ["style.css", "figtree.woff2", "icon.svg", "bunny-run.svg", "screenshots"]) cpSync(join(site, item), join(out, item), { recursive: true });
const read = (file) => readFileSync(join(site, file), "utf8");
const fill = (text) => text.replace(/\{\{(\w+)\}\}/g, (_, key) => values[key]);
values.HEADER = fill(read("partials/header.html"));
values.FOOTER = fill(read("partials/footer.html"));
for (const page of ["index", "docs"]) writeFileSync(join(out, `${page}.html`), fill(read(`${page}.template.html`)));
console.log(`Built website/dist for ${owner}/${name}`);
