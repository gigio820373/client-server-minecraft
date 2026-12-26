import { useEffect, useState, type ReactNode } from "react";
import { rpc } from "./api";
import type { Job, Level, Validation } from "./types";

const BADGE: Record<Level, { sign: string; tone: string; line: string }> = {
  ok: { sign: "✔", tone: "text-moss", line: "bg-moss" },
  warning: { sign: "▲", tone: "text-sand", line: "bg-sand" },
  error: { sign: "✖", tone: "text-rust", line: "bg-rust" },
  pending: { sign: "○", tone: "text-dim", line: "bg-edge" },
};

function Block({ title, slot, check, children }: { title: string; slot: string; check: Validation | null; children: ReactNode }) {
  const state = check?.slots.find((s) => s.slot === slot);
  const badge = BADGE[state?.level ?? "pending"];
  return (
    <section data-slot={slot}>
      <div className="rounded-lg border border-edge bg-slab p-4">
        <h3 className="mb-3 text-xs font-semibold tracking-widest text-ember uppercase">{title}</h3>
        {children}
      </div>
      {/* The connector below a block carries its verdict. */}
      <div className="flex items-center gap-3 pl-8">
        <span className={`h-9 w-0.5 ${badge.line}`} />
        <span className={`text-xs ${badge.tone}`}>
          {badge.sign} {state?.message ?? "…"}
        </span>
      </div>
    </section>
  );
}

export default function Composer({ connected, onBuilt }: { connected: boolean; onBuilt: (id: string) => void }) {
  const [providers, setProviders] = useState<string[]>([]);
  const [versions, setVersions] = useState<string[]>([]);
  const [stack, setStack] = useState({
    provider: null as string | null,
    version: "",
    memoryMb: null as number | null,
    port: 25565,
    lan: false,
    name: "",
    acceptEula: false,
    experimental: false,
  });
  const [check, setCheck] = useState<Validation | null>(null);
  const [checking, setChecking] = useState(false);
  const [job, setJob] = useState<Job | null>(null);
  const [error, setError] = useState("");
  const patch = (change: Partial<typeof stack>) => setStack((old) => ({ ...old, ...change }));

  useEffect(() => {
    if (connected) rpc<string[]>("catalog.providers").then(setProviders, (e) => setError(String(e)));
  }, [connected]);

  useEffect(() => {
    setVersions([]);
    if (!stack.provider) return;
    let stale = false;
    rpc<string[]>("catalog.versions", { provider: stack.provider }).then(
      (list) => !stale && setVersions(list),
      (e) => !stale && setError(String(e)),
    );
    return () => void (stale = true);
  }, [stack.provider]);

  // Debounced; a newer change discards the older answer.
  useEffect(() => {
    if (!connected) return;
    let stale = false;
    setChecking(true);
    const timer = setTimeout(() => {
      rpc<Validation>("compose.validate", stack).then(
        (result) => {
          if (stale) return;
          setCheck(result);
          setChecking(false);
        },
        (e) => !stale && setError(String(e)),
      );
    }, 300);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [stack, connected]);

  const running = job?.state === "running";

  useEffect(() => {
    if (!running) return;
    const id = job.jobId;
    const timer = setInterval(async () => {
      try {
        const next = await rpc<Job>("job.get", { jobId: id });
        setJob(next);
        if (next.state === "done" && next.result) onBuilt((next.result as { id: string }).id);
        if (next.state === "failed") setError(next.error ?? "creazione non riuscita");
      } catch (e) {
        setError(String(e));
        setJob(null);
      }
    }, 400);
    return () => clearInterval(timer);
  }, [running, job?.jobId, onBuilt]);

  async function build() {
    setError("");
    try {
      const { jobId } = await rpc<{ jobId: number }>("server.create", stack);
      setJob({ jobId, state: "running", stage: "in coda", done: 0, total: null, result: null, error: null });
    } catch (e) {
      setError(String(e));
    }
  }

  const plan = check?.plan;
  const percent = job?.total ? Math.round((job.done / job.total) * 100) : null;

  return (
    <div className="flex h-full flex-col">
      <div className="min-h-0 flex-1 overflow-y-auto p-6">
        <fieldset disabled={running} className="mx-auto max-w-xl">
          <Block title="Core" slot="core" check={check}>
            <div className="grid grid-cols-3 gap-2">
              {providers.map((p) => (
                <button
                  key={p}
                  className={`button capitalize ${stack.provider === p ? "border-ember! text-ember" : ""}`}
                  onClick={() => patch({ provider: p, version: "" })}
                >
                  {p}
                </button>
              ))}
            </div>
          </Block>
          <Block title="Versione" slot="version" check={check}>
            <select
              className="field w-full"
              aria-label="Versione di Minecraft"
              value={stack.version}
              disabled={!versions.length}
              onChange={(e) => patch({ version: e.target.value })}
            >
              <option value="">
                {stack.provider ? (versions.length ? "Versione…" : "Carico le versioni…") : "Prima scegli il core"}
              </option>
              {versions.map((v) => (
                <option key={v}>{v}</option>
              ))}
            </select>
            {(stack.provider === "paper" || stack.provider === "folia") && (
              <label className="mt-2 flex gap-2 text-xs text-dim">
                <input type="checkbox" checked={stack.experimental} onChange={(e) => patch({ experimental: e.target.checked })} />
                Accetta build sperimentali
              </label>
            )}
          </Block>
          <Block title="Memoria" slot="memory" check={check}>
            <div className="flex items-center gap-3">
              <input
                type="number"
                aria-label="Memoria in MB"
                className="field w-32"
                min={512}
                step={512}
                placeholder={String(plan?.memoryMb ?? "auto")}
                value={stack.memoryMb ?? ""}
                onChange={(e) => patch({ memoryMb: e.target.value ? Number(e.target.value) : null })}
              />
              <span className="text-xs text-dim">MB · vuoto = scelta automatica</span>
            </div>
          </Block>
          <Block title="Rete" slot="network" check={check}>
            <div className="flex flex-wrap items-center gap-4">
              <label className="text-sm">
                Porta{" "}
                <input
                  type="number"
                  className="field w-28"
                  min={1024}
                  max={65535}
                  value={stack.port}
                  onChange={(e) => patch({ port: Math.min(65535, Math.max(0, Math.trunc(Number(e.target.value)))) })}
                />
              </label>
              <label className="flex gap-2 text-sm">
                <input type="checkbox" checked={stack.lan} onChange={(e) => patch({ lan: e.target.checked })} />
                Apri alla rete locale
              </label>
            </div>
          </Block>
          <Block title="Identità" slot="identity" check={check}>
            <input
              className="field mb-3 w-full"
              aria-label="Nome del server"
              placeholder="Nome del server"
              maxLength={60}
              value={stack.name}
              onChange={(e) => patch({ name: e.target.value })}
            />
            <label className="flex gap-2 text-sm">
              <input type="checkbox" checked={stack.acceptEula} onChange={(e) => patch({ acceptEula: e.target.checked })} />
              <span>
                Accetto l'EULA di Minecraft <span className="text-dim select-all">https://aka.ms/MinecraftEULA</span>
              </span>
            </label>
          </Block>
        </fieldset>
      </div>
      {error && <p className="border-t border-edge px-5 py-2 text-sm break-words text-rust">{error}</p>}
      <footer className="flex items-center gap-4 border-t border-edge bg-slab px-5 py-3">
        {running ? (
          <>
            <div className="min-w-0 flex-1">
              <p className="mb-1 text-xs">
                {job.stage}
                {percent !== null && ` · ${percent}%`}
              </p>
              <div className="h-1.5 rounded bg-edge">
                <div className="h-full rounded bg-ember" style={{ width: `${percent ?? 5}%` }} />
              </div>
            </div>
            <button
              className="button"
              onClick={() => rpc("job.cancel", { jobId: job.jobId }).catch((e) => setError(String(e)))}
            >
              Annulla
            </button>
          </>
        ) : (
          <>
            <p className="min-w-0 flex-1 text-xs text-dim">
              {plan?.javaMajor
                ? `Piano: Java ${plan.javaMajor} ${plan.javaInstalled ? "già installato" : "da scaricare"}` +
                  (plan.serverBytes ? ` · server ${Math.round(plan.serverBytes / 1e6)} MB` : "") +
                  ` · TCP ${stack.port}`
                : "Componi lo stack: niente viene scaricato prima di Costruisci."}
            </p>
            <button className="primary" disabled={!connected || checking || !check?.ready} onClick={() => void build()}>
              Costruisci
            </button>
          </>
        )}
      </footer>
    </div>
  );
}
