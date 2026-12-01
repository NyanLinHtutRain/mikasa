import { commands, type Job_Serialize } from "../bindings";
import { strings } from "../strings";
import styles from "./JobsPanel.module.css";

export default function ConfirmPrompt({ job }: { job: Job_Serialize }) {
  return (
    <div className={styles.detail}>
      <p>{job.confirmPrompt}</p>
      <button
        type="button"
        className={styles.button}
        onClick={() => commands.continueJob(job.id)}
      >
        {strings.continue}
      </button>
      <button
        type="button"
        className={styles.button}
        onClick={() => commands.cancelJob(job.id)}
      >
        {strings.cancel}
      </button>
    </div>
  );
}
