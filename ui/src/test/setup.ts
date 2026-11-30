import "@testing-library/jest-dom/vitest";
import { clearMocks } from "@tauri-apps/api/mocks";
import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";

afterEach(async () => {
  cleanup();
  // Unmount cleanups unlisten from Tauri events asynchronously; let them finish first.
  await new Promise((resolve) => setTimeout(resolve));
  clearMocks();
});
