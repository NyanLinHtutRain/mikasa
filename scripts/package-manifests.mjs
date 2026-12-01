import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const repo = "NyanLinHtutRain/mikasa";
const homepage = `https://github.com/${repo}`;
const appId = "io.github.nyanlinhtutrain.mikasa";
const wingetId = "NyanLinHtutRain.Mikasa";
const wingetSchema = "1.10.0";
const summary = "Offline file converter and toolbox";

function asset(release, suffix) {
  const found = release.assets.find((a) => a.name.endsWith(suffix));
  if (!found?.digest?.startsWith("sha256:")) {
    throw new Error(
      `Release ${release.tag_name} has no ${suffix} asset with a SHA-256 digest.`,
    );
  }
  return {
    url: `${homepage}/releases/download/${release.tag_name}/${found.name}`,
    sha256: found.digest.slice("sha256:".length),
  };
}

function cask(version, arm, intel) {
  return `cask "mikasa" do
  version "${version}"

  on_arm do
    sha256 "${arm.sha256}"

    url "${arm.url}"
  end
  on_intel do
    sha256 "${intel.sha256}"

    url "${intel.url}"
  end

  name "Mikasa"
  desc "${summary}"
  homepage "${homepage}"

  depends_on macos: :ventura

  app "Mikasa.app"

  zap trash: [
    "~/Library/Application Support/${appId}",
    "~/Library/Caches/${appId}",
    "~/Library/Logs/${appId}",
    "~/Library/WebKit/${appId}",
  ]

  caveats <<~EOS
    Mikasa is not code-signed. After the first launch, go to
    System Settings > Privacy & Security and click Open Anyway.
  EOS
end
`;
}

function yaml(type, version, fields) {
  return `# yaml-language-server: $schema=https://aka.ms/winget-manifest.${type}.${wingetSchema}.schema.json
PackageIdentifier: ${wingetId}
PackageVersion: ${version}
${fields}ManifestType: ${type}
ManifestVersion: ${wingetSchema}
`;
}

export function manifests(release) {
  const version = release.tag_name.replace(/^v/, "");
  const arm = asset(release, "_aarch64.dmg");
  const intel = asset(release, "_x64.dmg");
  const msi = asset(release, "_x64_en-US.msi");
  const winget = `manifests/n/NyanLinHtutRain/Mikasa/${version}/${wingetId}`;
  return {
    "Casks/mikasa.rb": cask(version, arm, intel),
    [`${winget}.yaml`]: yaml("version", version, "DefaultLocale: en-US\n"),
    [`${winget}.installer.yaml`]: yaml(
      "installer",
      version,
      `InstallerType: wix
Scope: machine
UpgradeBehavior: install
Installers:
  - Architecture: x64
    InstallerUrl: ${msi.url}
    InstallerSha256: ${msi.sha256.toUpperCase()}
`,
    ),
    [`${winget}.locale.en-US.yaml`]: yaml(
      "defaultLocale",
      version,
      `PackageLocale: en-US
Publisher: NyanLinHtutRain
PublisherUrl: https://github.com/NyanLinHtutRain
PackageName: Mikasa
PackageUrl: ${homepage}
License: GPL-3.0-only
LicenseUrl: ${homepage}/blob/main/LICENSE
ShortDescription: A free, open-source, offline file converter and toolbox.
`,
    ),
  };
}

const [releasePath, outDir] = process.argv.slice(2);
if (releasePath && outDir) {
  const files = manifests(JSON.parse(readFileSync(releasePath, "utf8")));
  for (const [path, content] of Object.entries(files)) {
    mkdirSync(dirname(join(outDir, path)), { recursive: true });
    writeFileSync(join(outDir, path), content);
  }
}
