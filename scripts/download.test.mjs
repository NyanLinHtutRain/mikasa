import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, expect, it } from "vitest";

const helper = `${import.meta.dirname}/download.sh`;
const servers = [];

afterEach(() => {
  for (const server of servers.splice(0)) server.close();
});

async function serveAfterFailures(failures) {
  let requests = 0;
  const server = createServer((_request, response) => {
    requests += 1;
    if (requests <= failures) {
      response.writeHead(618);
      response.end();
    } else {
      response.writeHead(200);
      response.end("library source");
    }
  });
  servers.push(server);
  await new Promise((resolve) => server.listen(0, resolve));
  return `http://localhost:${server.address().port}/lib.tar.gz`;
}

function download(url, retries) {
  const out = join(mkdtempSync(join(tmpdir(), "download-")), "file");
  const child = spawn(
    "bash",
    ["-c", `source "${helper}" && download "$1" "$2"`, "bash", url, out],
    {
      env: {
        ...process.env,
        DOWNLOAD_RETRIES: String(retries),
        DOWNLOAD_RETRY_DELAY: "1",
      },
    },
  );
  return new Promise((resolve) =>
    child.on("close", (code) => resolve({ code, out })),
  );
}

it("retries a transient server error and saves the file", async () => {
  const { code, out } = await download(await serveAfterFailures(2), 3);
  expect(code).toBe(0);
  expect(readFileSync(out, "utf8")).toBe("library source");
});

it("still fails when the download never works", async () => {
  const { code } = await download(await serveAfterFailures(100), 1);
  expect(code).not.toBe(0);
});

it("the helper can be sourced by bash without side effects", () => {
  expect(() =>
    execFileSync("bash", ["-c", `source "${helper}" && type download`]),
  ).not.toThrow();
});
