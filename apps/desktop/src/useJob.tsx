import { useEffect, useState } from "react";
import { rpc } from "./api";
import { explain, stage } from "./messages";
import type { Job } from "./types";

/** Questions that may go unanswered in a row before giving up on a job. */
const PATIENCE = 10;

/** Starts a daemon job and follows it until it ends. */
export function useJob<T>(onDone: (result: T) => void, onError: (message: string) => void) {
  const [job, setJob] = useState<Job | null>(null);
  const running = job?.state === "running";

  useEffect(() => {
    if (!running) return;
    const id = job.jobId;
    let stale = false;
    let asking = false;
    let missed = 0;
    const timer = setInterval(async () => {
      if (asking) return;
      asking = true;
      try {
        const next = await rpc<Job>("job.get", { jobId: id });
        if (stale) return;
        missed = 0;
        if (next.state !== "running") stale = true;
        setJob(next);
        if (next.state === "done") onDone(next.result as T);
        if (next.state === "failed") onError(next.error ? explain(next.error) : "operazione non riuscita");
      } catch (e) {
        // The job goes on in the engine: one lost answer is not its end.
        if (stale || ++missed < PATIENCE) return;
        stale = true;
        onError(String(e));
        setJob(null);
      } finally {
        asking = false;
      }
    }, 400);
    return () => {
      stale = true;
      clearInterval(timer);
    };
  }, [running, job?.jobId, onDone, onError]);

  async function start(method: string, params: object) {
    try {
      const { jobId } = await rpc<{ jobId: number }>(method, params);
      setJob({ jobId, state: "running", stage: "in coda", done: 0, total: null, result: null, error: null });
    } catch (e) {
      onError(String(e));
    }
  }

  const cancel = () => {
    if (job) rpc("job.cancel", { jobId: job.jobId }).catch((e) => onError(String(e)));
  };

  return { job, running, start, cancel };
}

export function JobBar({ job, onCancel }: { job: Job; onCancel?: () => void }) {
  const percent = job.total ? Math.round((job.done / job.total) * 100) : null;
  return (
    <>
      <div className="min-w-0 flex-1">
        <p className="mb-1 text-xs">
          {stage(job.stage)}
          {percent !== null && ` · ${percent}%`}
        </p>
        <div className="h-1.5 rounded bg-edge">
          <div className="h-full rounded bg-ember" style={{ width: `${percent ?? 5}%` }} />
        </div>
      </div>
      {onCancel && (
        <button className="button" onClick={onCancel}>
          Annulla
        </button>
      )}
    </>
  );
}
