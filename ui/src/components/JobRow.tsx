import { memo } from "react";
import { commands, type Job_Serialize, type JobId } from "../bindings";
import { fileName } from "../paths";
import { useStore } from "../state/store";
import { strings } from "../strings";
import ConfirmPrompt from "./ConfirmPrompt";
import JobResult from "./JobResult";
import styles from "./JobsPanel.module.css";
import PasswordPrompt from "./PasswordPrompt";

function jobName(inputs: string[]) {
  const first = inputs[0] ? fileName(inputs[0]) : "";
  return inputs.length > 1
    ? `${first} ${strings.moreFiles(inputs.length - 1)}`
    : first;
}

function JobError({ job }: { job: Job_Serialize }) {
  const retryInFolder = useStore((state) => state.retryInFolder);
  if (!job.error) return null;
  return (
    <div className={styles.detail}>
      <p className={styles.error}>{job.error.message}</p>
      {job.error.code === "folderNotWritable" && (
        <button
          type="button"
          className={styles.button}
          onClick={() => retryInFolder(job)}
        >
          {strings.chooseFolder}
        </button>
      )}
      {job.error.details && (
        <details>
          <summary>{strings.details}</summary>
          <pre className={styles.pre}>{job.error.details}</pre>
        </details>
      )}
    </div>
  );
}

function JobRow({ id }: { id: JobId }) {
  const job = useStore((state) => state.jobsById[id]);
  const name = jobName(job.inputs);
  const active = job.status === "queued" || job.status === "running";
  const status =
    job.status === "running" && job.stage
      ? job.stage
      : strings.jobStatus[job.status];
  return (
    <li aria-label={name} className={styles.row}>
      <div className={styles.summary}>
        <span className={styles.name}>{name}</span>
        <span className={styles.operation}>{job.operationLabel}</span>
        <span className={styles.status}>{status}</span>
        {active && (
          <button
            type="button"
            className={styles.button}
            onClick={() => commands.cancelJob(id)}
          >
            {strings.cancel}
          </button>
        )}
      </div>
      {active && (
        <progress
          className={styles.progress}
          aria-label={strings.progress(name)}
          max={1}
          value={job.progress ?? undefined}
        />
      )}
      {job.status === "waitingForPassword" && <PasswordPrompt job={job} />}
      {job.status === "waitingForConfirmation" && <ConfirmPrompt job={job} />}
      {job.status === "done" && job.output && <JobResult output={job.output} />}
      {job.status === "failed" && <JobError job={job} />}
    </li>
  );
}

export default memo(JobRow);
