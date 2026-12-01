import EditorStub from "../components/EditorStub";
import { useStore } from "../state/store";
import ImageEditor from "./ImageEditor";
import MediaEditor from "./MediaEditor";
import PageOrganizer from "./PageOrganizer";

/** Opens the editor the chosen operation names. */
export default function Editor() {
  const editing = useStore((state) => state.editing);
  if (editing?.editor === "image") {
    return <ImageEditor key={editing.id} descriptor={editing} />;
  }
  if (editing?.editor === "crop") {
    return (
      <ImageEditor key={editing.id} descriptor={editing} tabs={["crop"]} />
    );
  }
  if (editing?.editor === "media") {
    return <MediaEditor key={editing.id} descriptor={editing} />;
  }
  if (editing?.editor === "pages") {
    return <PageOrganizer key={editing.id} descriptor={editing} />;
  }
  return <EditorStub />;
}
