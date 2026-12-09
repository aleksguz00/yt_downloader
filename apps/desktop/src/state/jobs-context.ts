import type { DownloadRequest, Job, JobStatus } from "@ytd/shared";
import { createContext, useContext } from "react";

export interface JobsContextValue {
  /** Все задачи в порядке добавления. */
  jobs: Job[];
  /** В очереди или в работе — бейдж у пункта «Очередь». */
  activeCount: number;
  add: (request: DownloadRequest) => Promise<Job>;
  /** Несколько задач по порядку (плейлист) — одним вызовом. */
  addMany: (requests: DownloadRequest[]) => Promise<Job[]>;
  cancel: (id: number) => Promise<void>;
  retry: (id: number) => Promise<void>;
  remove: (id: number) => Promise<void>;
  clearFinished: () => Promise<void>;
  open: (id: number) => Promise<void>;
  reveal: (id: number) => Promise<void>;
}

export const JobsContext = createContext<JobsContextValue | null>(null);

export function useJobs(): JobsContextValue {
  const ctx = useContext(JobsContext);
  if (!ctx) throw new Error("useJobs must be used inside <JobsProvider>");
  return ctx;
}

export function isActive(status: JobStatus): boolean {
  return status === "queued" || status === "downloading" || status === "processing";
}
