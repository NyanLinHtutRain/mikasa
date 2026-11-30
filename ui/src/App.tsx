import type { ComponentType } from "react";
import AppShell from "./components/AppShell";
import EditorStub from "./components/EditorStub";
import CleanPaste from "./screens/CleanPaste";
import Files from "./screens/Files";
import Home from "./screens/Home";
import { useStore } from "./state/store";
import type { Screen } from "./state/ui";

const screens: Record<Screen, ComponentType> = {
  home: Home,
  files: Files,
  cleanPaste: CleanPaste,
  editor: EditorStub,
};
export default function App() {
  const Current = screens[useStore((state) => state.screen)];
  return (
    <AppShell>
      <Current />
    </AppShell>
  );
}
