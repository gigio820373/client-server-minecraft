import { useEffect, useState, type ReactNode } from "react";
import { rpc } from "./api";
import type { Metrics } from "./types";

function Tile({ label, value, note, tone }: { label: string; value: ReactNode; note?: string; tone?: string }) {
  return (
    <div className="min-w-0 rounded-xl border border-edge bg-slab px-3 py-2">
      <p className="text-xs text-dim">{label}</p>
      <p className={`truncate font-semibold ${tone ?? ""}`}>{value}</p>
      {note && (
        <p className="truncate text-xs text-dim" title={note}>
          {note}
        </p>
      )}
    </div>
  );
}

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
  // A tick has 50 ms: close to it, players start to notice.
  const tick = metrics.tick;
  const health = !tick
    ? null
    : tick.p95 < 35
      ? { word: "Ottima", tone: "text-moss" }
      : tick.p95 < 50
        ? { word: "Al limite", tone: "text-sand" }
        : { word: "In affanno", tone: "text-rust" };

  return (
    <div className="grid grid-cols-4 gap-2 px-5 pt-3">
      <Tile
        label="Fluidità"
        value={health?.word ?? "In misura…"}
        tone={health?.tone}
        note={tick ? `tick ${tick.p95.toFixed(1)} ms su 50` : undefined}
      />
      <Tile label="Processore" value={`${Math.round(last.cpuPercent)}%`} />
      <Tile
        label="Memoria"
        value={`${gb} GB`}
        note={metrics.memoryLimitMb ? `heap massimo ${(metrics.memoryLimitMb / 1024).toFixed(1)} GB` : undefined}
      />
      <Tile
        label="Giocatori"
        value={metrics.players.length}
        note={
          metrics.players.join(", ") ||
          (metrics.governor ? `distanze ora ${metrics.governor.view}/${metrics.governor.simulation}` : "nessuno collegato")
        }
      />
    </div>
  );
}
