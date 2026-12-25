// Downloads the pinned engines into src-tauri/runtime, so they ship inside the installer:
// llama.cpp for chat, and stable-diffusion.cpp (in runtime/image) for pictures.
// To upgrade: change the build and checksum, then run `npm run runtime -- --architectures`.
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const BUILD = "b13368"; // llama.cpp v1.2.0
const SHA256 = "77549767d85ad0fa04d8c5823394baad7b24ee032e2f444b065c65d51e125a07";
const ZIP = `llama-${BUILD}-bin-win-vulkan-x64.zip`;
const RAW = `https://raw.githubusercontent.com/ggml-org/llama.cpp/${BUILD}`;
const IMAGE_BUILD = "master-1307-0a45f1e"; // stable-diffusion.cpp
const IMAGE_SHA256 = "c5243240d92027d2b59e835e8e863d83bfad5494b2ba551707189767ef56b8f8";
const IMAGE_ZIP = "sd-master-0a45f1e-bin-win-vulkan-x64.zip";
const STAMP = `${BUILD} ${IMAGE_BUILD}`;

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const out = join(root, "src-tauri", "runtime");
const stamp = join(out, "BUILD");

async function get(url) {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${url} returned ${res.status}`);
  return Buffer.from(await res.arrayBuffer());
}

if (process.argv.includes("--architectures")) {
  const source = (await get(`${RAW}/src/llama-arch.cpp`)).toString();
  const table = source.match(/LLM_ARCH_NAMES[\s\S]*?\};/)[0];
  const names = [...table.matchAll(/"([^"]+)"/g)].map((m) => m[1]).filter((n) => !n.includes("unknown"));
  writeFileSync(join(root, "src-tauri", "data", "architectures.txt"), names.join("\n") + "\n");
  console.log(`Wrote ${names.length} supported architectures`);
}

if (existsSync(stamp) && readFileSync(stamp, "utf8") === STAMP) {
  console.log(`The engines (${STAMP}) are already in place`);
  process.exit(0);
}

/** Downloads a release, checks it, and copies the files we need out of it. */
async function unpack(url, sha256, wanted, target) {
  const name = url.split("/").pop();
  console.log(`Downloading ${name}…`);
  const zip = await get(url);
  const digest = createHash("sha256").update(zip).digest("hex");
  if (digest !== sha256) throw new Error(`Checksum mismatch for ${name}: ${digest}`);
  const work = join(tmpdir(), `runbn-runtime-${process.pid}`);
  mkdirSync(work, { recursive: true });
  mkdirSync(target, { recursive: true });
  writeFileSync(join(work, name), zip);
  execFileSync(join(process.env.SystemRoot, "System32", "tar.exe"), ["-xf", name], { cwd: work });
  for (const file of readdirSync(work).filter((n) => wanted.test(n))) copyFileSync(join(work, file), join(target, file));
  rmSync(work, { recursive: true, force: true });
}

rmSync(out, { recursive: true, force: true });
await unpack(
  `https://github.com/ggml-org/llama.cpp/releases/download/${BUILD}/${ZIP}`,
  SHA256,
  /^(llama-server\.exe|llama-server-impl\.dll|llama-common\.dll|llama\.dll|mtmd\.dll|libomp\.dll|ggml(-base|-vulkan|-cpu-.+)?\.dll|LICENSE.*)$/,
  out,
);
writeFileSync(join(out, "LICENSE-llama.cpp"), await get(`${RAW}/LICENSE`));
const image = join(out, "image");
await unpack(`https://github.com/leejet/stable-diffusion.cpp/releases/download/${IMAGE_BUILD}/${IMAGE_ZIP}`, IMAGE_SHA256, /^(sd-cli\.exe|.+\.(dll|txt))$/i, image);

// Both engines need the VC++ runtime, which a fresh Windows install may not have. Ship it alongside.
// Builds made with current toolsets crash on msvcp140 older than 14.40, so insist on a recent copy.
const ps = `
$dirs = @(Get-ChildItem "$env:ProgramFiles\\Microsoft Visual Studio\\*\\*\\VC\\Redist\\MSVC\\*\\x64\\Microsoft.VC*.CRT", "\${env:ProgramFiles(x86)}\\Microsoft Visual Studio\\*\\*\\VC\\Redist\\MSVC\\*\\x64\\Microsoft.VC*.CRT" -Directory -ErrorAction SilentlyContinue | ForEach-Object FullName) + "$env:SystemRoot\\System32"
foreach ($d in $dirs) { $f = Join-Path $d "msvcp140.dll"; if (Test-Path $f) { $v = (Get-Item $f).VersionInfo; "{0}.{1}|{2}" -f $v.FileMajorPart, $v.FileMinorPart, $d } }`;
const found = execFileSync("powershell.exe", ["-NoProfile", "-Command", ps], { encoding: "utf8" })
  .trim().split(/\r?\n/).filter(Boolean)
  .map((line) => { const [v, dir] = line.split("|"); return { minor: Number(v.split(".")[1]), dir }; })
  .filter((c) => c.minor >= 40)
  .sort((a, b) => b.minor - a.minor);
if (!found.length) throw new Error("Install the current Visual C++ redistributable (14.40 or later) and run this again");
for (const dll of ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"]) for (const folder of [out, image]) copyFileSync(join(found[0].dir, dll), join(folder, dll));
copyFileSync(join(found[0].dir, "msvcp140_codecvt_ids.dll"), join(image, "msvcp140_codecvt_ids.dll"));
// Visual Studio keeps the OpenMP library in a folder next to the others.
const openmp = [found[0].dir, found[0].dir.replace(/CRT$/, "OpenMP")].map((d) => join(d, "vcomp140.dll")).find(existsSync);
if (!openmp) throw new Error("vcomp140.dll is missing. Install the Visual C++ redistributable and run this again");
copyFileSync(openmp, join(image, "vcomp140.dll"));

writeFileSync(stamp, STAMP);
console.log(`Ready. VC++ runtime 14.${found[0].minor} from ${found[0].dir}`);
