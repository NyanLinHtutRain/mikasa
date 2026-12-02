import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  chmodSync,
  copyFileSync,
  createWriteStream,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  renameSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { Readable, Transform } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const binDir = join(root, "src-tauri", "binaries");
const noticesPath = join(root, "src-tauri", "resources", "THIRD_PARTY.md");
const manifest = JSON.parse(
  readFileSync(join(root, "scripts", "sidecars.json"), "utf8"),
);

function parseArgs(argv) {
  const stub = argv.includes("--stub");
  const index = argv.indexOf("--target");
  const target = index >= 0 ? argv[index + 1] : hostTriple();
  if (!target) fail("--target needs a Rust target triple.");
  return { stub, target };
}

function hostTriple() {
  const info = execFileSync("rustc", ["-vV"], { encoding: "utf8" });
  return info.match(/^host: (\S+)$/m)?.[1];
}

function fail(message) {
  throw new Error(message);
}

function hasContent(path) {
  return existsSync(path) && statSync(path).size > 0;
}

async function download(url, file) {
  const response = await fetch(url);
  if (!response.ok) fail(`download failed (${response.status}): ${url}`);
  const hash = createHash("sha256");
  const hashing = new Transform({
    transform(chunk, _encoding, done) {
      hash.update(chunk);
      done(null, chunk);
    },
  });
  await pipeline(
    Readable.fromWeb(response.body),
    hashing,
    createWriteStream(file),
  );
  return hash.digest("hex");
}

function extract(archive, kind, member, into) {
  if (kind === "none") return archive;
  if (kind === "zip" && process.platform === "linux") {
    execFileSync("unzip", ["-q", "-o", archive, member, "-d", into]);
  } else {
    // Windows' own bsdtar reads zip; a GNU tar earlier in PATH would not.
    const tar =
      process.platform === "win32"
        ? join(process.env.SystemRoot, "System32", "tar.exe")
        : "tar";
    execFileSync(tar, ["-xf", archive, "-C", into, member]);
  }
  return join(into, member);
}

function signIfNeeded(file, target) {
  if (process.platform !== "darwin" || !target.endsWith("apple-darwin")) return;
  try {
    execFileSync("codesign", ["--verify", file], { stdio: "ignore" });
  } catch {
    execFileSync("codesign", ["--force", "-s", "-", file]);
  }
}

function placeStub(dest, name) {
  if (hasContent(dest)) return;
  writeFileSync(dest, "");
  console.warn(
    `sidecars: ${name} is a stub; features that need it stay hidden.`,
  );
}

async function fetchTool(entry, spec, dest, work, downloads) {
  const stamp = join(binDir, `.${entry.name}-${spec.target}.sha256`);
  if (
    hasContent(dest) &&
    existsSync(stamp) &&
    readFileSync(stamp, "utf8") === spec.sha256
  ) {
    console.log(`sidecars: ${entry.name} ${entry.version} is up to date.`);
    return;
  }
  let archive = downloads.get(spec.url);
  if (!archive) {
    archive = join(work, `${downloads.size}-${spec.url.split("/").pop()}`);
    console.log(`sidecars: downloading ${spec.url}`);
    const actual = await download(spec.url, archive);
    if (actual !== spec.sha256) {
      fail(
        `checksum mismatch for ${entry.name}: expected ${spec.sha256}, got ${actual}.`,
      );
    }
    downloads.set(spec.url, archive);
  }
  const into = mkdtempSync(join(work, `${entry.name}-`));
  const extracted = extract(archive, spec.archive, spec.path, into);
  const staged = `${dest}.part`;
  copyFileSync(extracted, staged);
  chmodSync(staged, 0o755);
  signIfNeeded(staged, spec.target);
  renameSync(staged, dest);
  writeFileSync(stamp, spec.sha256);
  console.log(`sidecars: placed ${entry.name} ${entry.version}.`);
}

function writeNotices() {
  const sections = manifest.tools.map((tool) =>
    [
      `## ${tool.name} ${tool.version}`,
      "",
      `- License: ${tool.license}`,
      `- Homepage: ${tool.homepage}`,
      `- Source code: ${tool.source}`,
    ].join("\n"),
  );
  const libraries = manifest.libraries.map((library) =>
    [
      `## ${library.name}`,
      "",
      `- License: ${library.license}`,
      `- Homepage: ${library.homepage}`,
      ...(library.copyright ? [`- Copyright: ${library.copyright}`] : []),
    ].join("\n"),
  );
  const intro =
    "Mikasa bundles these programs. Each is a separate program under its own license, run as a child process.";
  const librariesIntro =
    "Mikasa also links these libraries into the app. The Mikasa source code pins their versions.";
  mkdirSync(dirname(noticesPath), { recursive: true });
  writeFileSync(
    noticesPath,
    `# Third-party software\n\n${intro}\n\n${sections.join("\n\n")}\n\n${librariesIntro}\n\n${libraries.join("\n\n")}\n`,
  );
}

async function main() {
  const { stub, target } = parseArgs(process.argv.slice(2));
  const suffix = target.includes("windows") ? ".exe" : "";
  mkdirSync(binDir, { recursive: true });
  writeNotices();
  const work = mkdtempSync(join(tmpdir(), "mikasa-sidecars-"));
  const downloads = new Map();
  try {
    for (const entry of manifest.tools) {
      const spec = entry.targets[target];
      if (spec === undefined) fail(`${entry.name} has no entry for ${target}.`);
      const dest = join(binDir, `${entry.name}-${target}${suffix}`);
      if (stub || spec === "build") {
        placeStub(dest, entry.name);
      } else {
        await fetchTool(entry, { ...spec, target }, dest, work, downloads);
      }
    }
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

try {
  await main();
} catch (error) {
  console.error(`sidecars: ${error.message}`);
  process.exitCode = 1;
}
