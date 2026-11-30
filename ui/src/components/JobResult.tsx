import type { ReactNode } from "react";
import { commands, type JobOutput_Serialize } from "../bindings";
import { fileName } from "../paths";
import { useStore } from "../state/store";
import { strings } from "../strings";
import styles from "./JobsPanel.module.css";

function Copyable({ text, children }: { text: string; children: ReactNode }) {
  return (
    <div className={styles.detail}>
      {children}
      <button
        type="button"
        className={styles.button}
        onClick={() => navigator.clipboard.writeText(text)}
      >
        {strings.copy}
      </button>
    </div>
  );
}

export default function JobResult({ output }: { output: JobOutput_Serialize }) {
  const showError = useStore((state) => state.showError);
  async function run(action: typeof commands.openPath, path: string) {
    const result = await action(path);
    if (result.status === "error") showError(result.error.message);
  }
  return (
    <>
      {output.files.length > 0 && (
        <ul className={styles.outputs}>
          {output.files.map((path) => {
            const name = fileName(path);
            return (
              <li key={path} className={styles.output}>
                <span className={styles.name}>{name}</span>
                <button
                  type="button"
                  className={styles.button}
                  aria-label={strings.openFile(name)}
                  onClick={() => run(commands.openPath, path)}
                >
                  {strings.open}
                </button>
                <button
                  type="button"
                  className={styles.button}
                  aria-label={strings.showFileInFolder(name)}
                  onClick={() => run(commands.revealPath, path)}
                >
                  {strings.showInFolder}
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {output.text !== null && (
        <Copyable text={output.text}>
          <pre className={styles.pre}>{output.text}</pre>
        </Copyable>
      )}
      {output.table && (
        <Copyable text={output.table.map((row) => row.join("\t")).join("\n")}>
          <table className={styles.table}>
            <tbody>
              {output.table.map(([key, value]) => (
                <tr key={`${key}\t${value}`}>
                  <th scope="row">{key}</th>
                  <td>{value}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </Copyable>
      )}
    </>
  );
}
