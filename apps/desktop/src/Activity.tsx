import { useEffect, useState } from "react";
import { rpc } from "./api";
import { lasting, when } from "./format";
import { explain } from "./messages";
import type { Job } from "./types";
import { JobBar } from "./useJob";
import { usePolling } from "./usePolling";

export interface Listed extends Job {
  title: string;
  startedAt: number;
  endedAt: number | null;
  canCancel: boolean;
}

const STATES: Record<Job["state"], [string, string]> = {
  running: ["In corso", "text-ember"],
  done: ["Riuscito", "text-moss"],
  failed: ["Non riuscito", "text-rust"],
  cancelled: ["Annullato", "text-dim"],
};

/** A guess only when the work goes at a steady pace and has gone some way. */
function left(job: Listed, now: number): string {
  const elapsed = now - job.startedAt;
  if (!job.total || elapsed < 10 || job.done / job.total < 0.1) return "";
  return `, ancora circa ${lasting((elapsed / job.done) * (job.total - job.done))}`;
}

/** What a job left behind, when it is worth telling. */
function outcome(result: unknown): string {
  const r = (result ?? {}) as { path?: string; exported?: string; changed?: number; damaged?: string[]; problem?: string };
  return [
    r.path ?? r.exported,
    r.changed !== undefined && `${r.changed.toLocaleString("it-IT")} blocchi`,
    r.damaged?.length && `${r.damaged.length} file rovinati`,
    r.problem,
  ]
    .filter(Boolean)
    .join(" · ");
}

export default function Activity() {
  const [jobs, setJobs] = useState<Listed[] | null>(null);
  const [error, setError] = useState("");
  const now = Date.now() / 1000;

  const read = () => rpc<Listed[]>("job.list").then(setJobs, (e) => setError(String(e)));
  useEffect(() => void read(), []);
  usePolling(read, 1000);

  return (
    <div className="page">
      <h2 className="mb-1 text-xl font-semibold">Attività</h2>
      <p className="mb-3 text-dim">Tutti i lavori da quando il motore è acceso.</p>
      {error && <p className="mb-3 text-rust">{error}</p>}
      {jobs?.length === 0 && <p className="card text-center text-dim">Ancora nessun lavoro.</p>}
      <ul className="space-y-2" aria-live="polite">
        {jobs?.map((job) => {
          const [label, colour] = STATES[job.state];
          const result = outcome(job.result);
          return (
            <li key={job.jobId} className="card py-3">
              <p className="flex flex-wrap items-baseline gap-x-3">
                <span className="font-semibold">{job.title}</span>
                <span className={`text-xs ${colour}`}>{label}</span>
                <span className="ml-auto text-xs text-dim">
                  {when(job.startedAt)} · {lasting((job.endedAt ?? now) - job.startedAt)}
                  {job.state === "running" && left(job, now)}
                </span>
              </p>
              {job.state === "running" && (
                <div className="mt-2 flex items-center gap-3">
                  <JobBar job={job} onCancel={job.canCancel ? () => void rpc("job.cancel", { jobId: job.jobId }).then(read, (e) => setError(String(e))) : undefined} />
                </div>
              )}
              {job.error && <p className="mt-1 text-xs break-words text-rust select-text">{explain(job.error)}</p>}
              {result && <p className="mt-1 text-xs break-words text-dim select-text">{result}</p>}
            </li>
          );
        })}
      </ul>
    </div>
  );
}
