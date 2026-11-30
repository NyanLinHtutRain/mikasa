import { type FormEvent, useId, useState } from "react";
import { commands, type Job_Serialize } from "../bindings";
import { strings } from "../strings";
import styles from "./JobsPanel.module.css";

export default function PasswordPrompt({ job }: { job: Job_Serialize }) {
  const [password, setPassword] = useState("");
  const inputId = useId();
  function submit(event: FormEvent) {
    event.preventDefault();
    setPassword("");
    void commands.answerPassword(job.id, password);
  }
  return (
    <form className={styles.detail} onSubmit={submit}>
      <label htmlFor={inputId}>{job.passwordPrompt ?? strings.password}</label>
      <input
        id={inputId}
        type="password"
        autoComplete="off"
        className={styles.input}
        value={password}
        onChange={(event) => setPassword(event.target.value)}
      />
      <button type="submit" className={styles.button}>
        {strings.submit}
      </button>
      <button
        type="button"
        className={styles.button}
        onClick={() => commands.cancelJob(job.id)}
      >
        {strings.cancel}
      </button>
    </form>
  );
}
