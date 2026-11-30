import EditorStub from "../components/EditorStub";
import { useStore } from "../state/store";
import PageOrganizer from "./PageOrganizer";

/** Opens the editor the chosen operation names. */
export default function Editor() {
  const editing = useStore((state) => state.editing);
  if (editing?.editor === "pages") {
    return <PageOrganizer key={editing.id} descriptor={editing} />;
  }
  return <EditorStub />;
}
