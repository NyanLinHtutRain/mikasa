import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

const manifest = JSON.parse(
  readFileSync(`${import.meta.dirname}/sidecars.json`, "utf8"),
);
it.each(["Fraunces (font)", "Figtree (font)"])(
  "%s is listed with the OFL-1.1 license and a copyright line",
  (name) => {
    const library = manifest.libraries.find((entry) => entry.name === name);
    expect(library?.license).toBe("OFL-1.1");
    expect(library?.copyright).toMatch(
      /^Copyright \d{4} The .+ Project Authors$/,
    );
  },
);
