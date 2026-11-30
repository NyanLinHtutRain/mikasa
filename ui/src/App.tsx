import { type ComponentType, useEffect } from "react";
import AppShell from "./components/AppShell";
import EditorStub from "./components/EditorStub";
import JobsPanel from "./components/JobsPanel";
import About from "./screens/About";
import CleanPaste from "./screens/CleanPaste";
import Files from "./screens/Files";
import Home from "./screens/Home";
import Settings from "./screens/Settings";
import { useStore } from "./state/store";
import type { Screen } from "./state/ui";

const screens: Record<Screen, ComponentType> = {
  home: Home,
  files: Files,
  cleanPaste: CleanPaste,
  editor: EditorStub,
  settings: Settings,
  about: About,
};
export default function App() {
  const Current = screens[useStore((state) => state.screen)];
  const watchJobs = useStore((state) => state.watchJobs);
  const watchOpenedFiles = useStore((state) => state.watchOpenedFiles);
  useEffect(() => watchJobs(), [watchJobs]);
  useEffect(() => watchOpenedFiles(), [watchOpenedFiles]);
  return (
    <AppShell>
      <Current />
      <JobsPanel />
    </AppShell>
  );
}
