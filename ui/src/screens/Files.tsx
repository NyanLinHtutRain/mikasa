import { useStore } from "../state/store";
import { strings } from "../strings";

export default function Files() {
  const files = useStore((state) => state.files);

  return (
    <section aria-label={strings.files}>
      <ul>
        {files.map((file) => (
          <li key={file.path}>{file.name}</li>
        ))}
      </ul>
    </section>
  );
}
