import { useEffect, useState } from "react";
import { rpc } from "./api";
import type { Finding, Instance } from "./types";

export type Fix = NonNullable<Finding["fix"]>;

interface Props {
  instance: Instance;
  modded: boolean;
  onOpen: (fix: Fix) => void;
  onChanged: () => Promise<void>;
}

/** Shown after a crash: what probably went wrong and what to try. */
export default function Diagnosis({ instance, modded, onOpen, onChanged }: Props) {
  const [findings, setFindings] = useState<Finding[] | null>(null);
  const [result, setResult] = useState("");
  const server = instance.server;

  useEffect(() => {
    rpc<Finding[]>("instance.diagnose", { instanceId: instance.id }).then(setFindings, (e) => setResult(String(e)));
  }, [instance.id]);

  async function apply(method: string, params: object, done: string) {
    try {
      await rpc(method, { instanceId: instance.id, ...params });
      setResult(done);
    } catch (e) {
      setResult(String(e));
    }
    await onChanged();
  }

  function action(fix: Finding["fix"]) {
    if (fix === "memory" && server) {
      const next = server.memoryMb + 1024;
      return (
        <button className="button" onClick={() => void apply("instance.setMemory", { memoryMb: next }, `Ora ha ${next} MB. Riavvia il server.`)}>
          Porta la memoria a {next} MB
        </button>
      );
    }
    if (fix === "port" && server) {
      const next = server.port + 1;
      return (
        <button className="button" onClick={() => void apply("instance.setPort", { port: next }, `Porta cambiata in ${next}. Riavvia il server.`)}>
          Usa la porta {next}
        </button>
      );
    }
    if (fix === "backups" || (fix === "mods" && modded)) {
      return (
        <button className="button" onClick={() => onOpen(fix)}>
          {fix === "mods" ? "Apri le mod" : "Apri i backup"}
        </button>
      );
    }
    return null;
  }

  return (
    <div className="max-h-48 overflow-y-auto border-b border-edge px-5 py-3 text-sm">
      {findings?.length === 0 && <p className="text-dim">Il server si è chiuso male, ma non riconosco la causa: guarda la console.</p>}
      {findings?.map((f) => (
        <div key={f.id} className="mb-2">
          <p className="font-semibold text-sand">{f.title}</p>
          <p className="text-dim">{f.advice}</p>
          <p className="truncate font-mono text-xs text-dim select-text" title={f.line}>
            {f.line}
          </p>
          {action(f.fix)}
        </div>
      ))}
      {result && <p className="text-moss">{result}</p>}
    </div>
  );
}
