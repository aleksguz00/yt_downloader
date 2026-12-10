import type { Job } from "@ytd/shared";
import { type ReactNode, useEffect, useState } from "react";

import { api, describeError, events } from "../lib/api";
import { log } from "../lib/logger";
import { isActive, JobsContext } from "./jobs-context";
import { useQueueNotifications } from "./useQueueNotifications";

/** Очередь загрузок: живёт в Rust, здесь — её копия, обновляемая событиями. */
export function JobsProvider({ children }: { children: ReactNode }) {
  const [jobs, setJobs] = useState<Job[]>([]);

  useEffect(() => {
    const subscriptions = [
      events.onJobsList(setJobs),
      events.onJobUpdate((job) =>
        setJobs((prev) => {
          const i = prev.findIndex((j) => j.id === job.id);
          if (i === -1) return [...prev, job];
          const next = [...prev];
          next[i] = job;
          return next;
        }),
      ),
    ];
    api
      .jobsList()
      .then(setJobs)
      .catch((e: unknown) => log("error", `jobs list failed: ${describeError(e)}`));
    return () => {
      for (const s of subscriptions) void s.then((unlisten) => unlisten());
    };
  }, []);

  useQueueNotifications(jobs);

  const value = {
    jobs,
    activeCount: jobs.filter((j) => isActive(j.status)).length,
    add: api.jobsAdd,
    addMany: api.jobsAddMany,
    cancel: api.jobsCancel,
    retry: api.jobsRetry,
    remove: api.jobsRemove,
    clearFinished: api.jobsClearFinished,
    open: api.jobsOpen,
    reveal: api.jobsReveal,
  };
  return <JobsContext.Provider value={value}>{children}</JobsContext.Provider>;
}
