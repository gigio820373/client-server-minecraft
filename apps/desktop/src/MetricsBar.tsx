import { useEffect, useState } from "react";
import { rpc } from "./api";
import type { Metrics } from "./types";

export default function MetricsBar({ id }: { id: string }) {
  const [metrics, setMetrics] = useState<Metrics | null>(null);

  useEffect(() => {
    let stale = false;
    const read = () =>
      rpc<Metrics>("instance.metrics", { instanceId: id }).then(
        (m) => !stale && setMetrics(m),
        // The connection banner already reports an unreachable daemon.
        () => {},
      );
    void read();
    const timer = setInterval(read, 2000);
    return () => {
      stale = true;
      clearInterval(timer);
    };
  }, [id]);

  const last = metrics?.samples.at(-1);
  if (!metrics || !last) return null;
  const gb = (last.memoryBytes / 1024 ** 3).toFixed(1);

  return (
    <p className="border-b border-edge px-5 py-2 text-xs text-dim">
      CPU {Math.round(last.cpuPercent)}% · RAM usata {gb} GB
      {metrics.memoryLimitMb && ` (heap massimo ${(metrics.memoryLimitMb / 1024).toFixed(1)} GB)`}
      {metrics.tick && ` · tick ${metrics.tick.p50.toFixed(1)} ms (95%: ${metrics.tick.p95.toFixed(1)} ms su 50)`}
      {metrics.governor && ` · distanze ora ${metrics.governor.view}/${metrics.governor.simulation}`}
      {" · "}
      {metrics.players.length === 0 ? "nessun giocatore" : `${metrics.players.length} online: ${metrics.players.join(", ")}`}
    </p>
  );
}
