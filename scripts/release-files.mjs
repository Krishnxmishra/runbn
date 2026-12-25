// Collects what a GitHub release needs into src-tauri/target/publish: the installer under a
// fixed name, its checksum, and latest.json, which installed copies read to find updates.
// Run it after `npm run release`.
import { createHash } from "node:crypto";
import { copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const app = join(dirname(fileURLToPath(import.meta.url)), "..", "src-tauri");
const config = JSON.parse(readFileSync(join(app, "tauri.conf.json"), "utf8"));
const { version } = config;
const built = join(app, "target", "release", "bundle", "nsis", `runbn_${version}_x64-setup.exe`);
const out = join(app, "target", "publish");
const downloads = config.plugins.updater.endpoints[0].replace(/latest\/download\/latest\.json$/, `download/v${version}`);

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
copyFileSync(built, join(out, "runbn-setup.exe"));
const hash = createHash("sha256").update(readFileSync(built)).digest("hex");
writeFileSync(join(out, "runbn-setup.exe.sha256"), `${hash} *runbn-setup.exe\n`);
const update = {
  version,
  pub_date: new Date().toISOString(),
  platforms: { "windows-x86_64": { signature: readFileSync(`${built}.sig`, "utf8").trim(), url: `${downloads}/runbn-setup.exe` } },
};
writeFileSync(join(out, "latest.json"), JSON.stringify(update, null, 2) + "\n");
console.log(`Release files for ${version} are in ${out}`);
