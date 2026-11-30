import { open } from "@tauri-apps/plugin-dialog";
import type { StateCreator } from "zustand";
import {
  commands,
  events,
  type Job_Serialize,
  type JobId,
  type JobStatus,
} from "../bindings";
import type { Store } from "./store";

const finished: JobStatus[] = ["done", "failed", "cancelled"];

export const isFinished = (job: Job_Serialize) => finished.includes(job.status);

export type JobsSlice = {
  jobsById: Record<JobId, Job_Serialize>;
  jobOrder: JobId[];
  watchJobs: () => () => void;
  updateJob: (job: Job_Serialize) => void;
  clearFinished: () => void;
  retryInFolder: (job: Job_Serialize) => Promise<void>;
};

function keepJobs(jobsById: Record<JobId, Job_Serialize>, jobOrder: JobId[]) {
  return {
    jobOrder,
    jobsById: Object.fromEntries(jobOrder.map((id) => [id, jobsById[id]])),
  };
}

export const createJobsSlice: StateCreator<Store, [], [], JobsSlice> = (
  set,
  get,
) => ({
  jobsById: {},
  jobOrder: [],
  watchJobs: () => {
    const unlisten = events.jobUpdate.listen((event) =>
      get().updateJob(event.payload),
    );
    void commands.listJobs().then((jobs) => {
      for (const job of jobs) {
        if (!(job.id in get().jobsById)) get().updateJob(job);
      }
    });
    return () => {
      void unlisten.then((stop) => stop());
    };
  },
  updateJob: (job) =>
    set(({ jobsById, jobOrder }) => ({
      jobsById: { ...jobsById, [job.id]: job },
      jobOrder: job.id in jobsById ? jobOrder : [...jobOrder, job.id],
    })),
  clearFinished: () =>
    set(({ jobsById, jobOrder }) =>
      keepJobs(
        jobsById,
        jobOrder.filter((id) => !isFinished(jobsById[id])),
      ),
    ),
  retryInFolder: async (job) => {
    const folder = await open({ directory: true });
    if (!folder) return;
    const result = await commands.startJob(
      job.operationId,
      job.inputs,
      job.options,
      folder,
    );
    if (result.status === "error") {
      get().showError(result.error.message);
      return;
    }
    set(({ jobsById, jobOrder }) =>
      keepJobs(
        jobsById,
        jobOrder.filter((id) => id !== job.id),
      ),
    );
  },
});
