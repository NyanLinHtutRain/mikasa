import { describe, expect, it } from "vitest";
import { manifests } from "./package-manifests.mjs";

const digest = (c) => `sha256:${c.repeat(64)}`;
const release = (names) => ({
  tag_name: "v1.2.0",
  assets: names.map(([name, c]) => ({ name, digest: digest(c) })),
});
const full = release([
  ["Mikasa_1.2.0_aarch64.dmg", "a"],
  ["Mikasa_1.2.0_x64.dmg", "b"],
  ["Mikasa_1.2.0_x64_en-US.msi", "c"],
  ["Mikasa_1.2.0_x64-setup.exe", "d"],
]);
const download =
  "https://github.com/NyanLinHtutRain/mikasa/releases/download/v1.2.0";

describe("package manifests", () => {
  it("writes the cask with both macOS builds", () => {
    const rb = manifests(full)["Casks/mikasa.rb"];
    expect(rb).toContain('version "1.2.0"');
    expect(rb).toContain(
      `sha256 "${"a".repeat(64)}"\n\n    url "${download}/Mikasa_1.2.0_aarch64.dmg"`,
    );
    expect(rb).toContain(
      `sha256 "${"b".repeat(64)}"\n\n    url "${download}/Mikasa_1.2.0_x64.dmg"`,
    );
  });

  it("writes the winget manifests for the MSI", () => {
    const files = manifests(full);
    const dir =
      "manifests/n/NyanLinHtutRain/Mikasa/1.2.0/NyanLinHtutRain.Mikasa";
    expect(Object.keys(files).sort()).toEqual(
      [
        "Casks/mikasa.rb",
        `${dir}.installer.yaml`,
        `${dir}.locale.en-US.yaml`,
        `${dir}.yaml`,
      ].sort(),
    );
    const installer = files[`${dir}.installer.yaml`];
    expect(installer).toContain(
      `InstallerUrl: ${download}/Mikasa_1.2.0_x64_en-US.msi`,
    );
    expect(installer).toContain(`InstallerSha256: ${"C".repeat(64)}`);
  });

  it("fails when a build is missing", () => {
    const partial = release([["Mikasa_1.2.0_aarch64.dmg", "a"]]);
    expect(() => manifests(partial)).toThrow("_x64.dmg");
  });
});
