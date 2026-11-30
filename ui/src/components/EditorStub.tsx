import { useEffect } from "react";
import { useStore } from "../state/store";
import { strings } from "../strings";
/** Placeholder the editor issues replace with the real image, media and page editors. */
export default function EditorStub() {
  const editing = useStore((state) => state.editing);
  const navigate = useStore((state) => state.navigate);
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") navigate("files");
    }
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [navigate]);
  return (
    <section>
      <h2>{editing?.label}</h2>
      <p>{strings.editorPending}</p>
    </section>
  );
}
