import EditorStub from "../components/EditorStub";
import { useStore } from "../state/store";
import ImageEditor from "./ImageEditor";

/** Opens the editor the chosen operation names. */
export default function Editor() {
  const editing = useStore((state) => state.editing);
  if (editing?.editor === "image") {
    return <ImageEditor key={editing.id} descriptor={editing} />;
  }
  return <EditorStub />;
}
