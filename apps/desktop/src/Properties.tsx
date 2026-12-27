import { useCallback, useEffect, useMemo, useState } from "react";
import { rpc } from "./api";

type Kind =
  | { type: "bool" }
  | { type: "int"; min: number; max: number }
  | { type: "choice"; values: [string, string][] }
  | { type: "text"; max: number };

interface Property {
  key: string;
  group: string;
  label: string;
  hint: string;
  kind: Kind;
  default: string | null;
  advanced: boolean;
  /** Why it is changed somewhere else. */
  locked: string | null;
  live: boolean;
  canBeLive: boolean;
  saved: string | null;
  /** Null while the server is off. */
  active: string | null;
  pending: string | null;
}

interface View {
  properties: Property[];
  running: boolean;
  fileMissing: boolean;
  management: { available: boolean; enabled: boolean; connected: boolean };
}

interface Finding {
  level: "danger" | "warning" | "good";
  title: string;
  detail: string;
}

const LEVELS = { danger: ["Pericolo", "text-rust"], warning: ["Attenzione", "text-sand"], good: ["A posto", "text-moss"] } as const;

/** The value the next start will use. */
const planned = (p: Property) => p.pending ?? p.saved ?? p.default ?? "";

function shown(p: Property, value: string | null): string {
  if (value === null) return "";
  if (p.kind.type === "bool") return value === "true" ? "sì" : "no";
  if (p.kind.type === "choice") return p.kind.values.find(([v]) => v === value)?.[1] ?? value;
  return value || "vuoto";
}

export default function Properties({ id, state }: { id: string; state: string }) {
  const [view, setView] = useState<View | null>(null);
  const [access, setAccess] = useState<Finding[]>([]);
  const [changes, setChanges] = useState<Record<string, string>>({});
  const [advanced, setAdvanced] = useState(false);
  const [search, setSearch] = useState("");
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [error, setError] = useState("");
  const [identities, setIdentities] = useState(false);

  const refresh = useCallback(async () => {
    try {
      const [next, findings] = await Promise.all([
        rpc<View>("properties.get", { instanceId: id }),
        rpc<Finding[]>("access.check", { instanceId: id }),
      ]);
      setView(next);
      setAccess(findings);
    } catch (e) {
      setError(String(e));
    }
  }, [id]);
  useEffect(() => void refresh(), [refresh, state]);

  const wanted = search.trim().toLowerCase();
  const groups = useMemo(() => {
    const all = (view?.properties ?? []).filter((p) =>
      wanted ? `${p.key} ${p.label} ${p.hint}`.toLowerCase().includes(wanted) : advanced || !p.advanced || p.pending !== null,
    );
    return [...new Set(all.map((p) => p.group))].map((name) => ({ name, items: all.filter((p) => p.group === name) }));
  }, [view, advanced, wanted]);

  async function act(work: () => Promise<string | void>) {
    setBusy(true);
    setError("");
    setMessage("");
    try {
      setMessage((await work()) ?? "");
    } catch (e) {
      setError(String(e));
    }
    await refresh();
    setBusy(false);
  }

  const online = view?.properties.find((p) => p.key === "online-mode");
  const newIdentities = !!online && changes["online-mode"] !== undefined && changes["online-mode"] !== planned(online);
  const count = Object.keys(changes).length;
  // Consent is for the change on the screen, not for the next one.
  useEffect(() => {
    if (!newIdentities) setIdentities(false);
  }, [newIdentities]);

  const save = () =>
    act(async () => {
      const outcome = await rpc<Record<string, { state: "saved" | "live" | "restart"; problem?: string }>>("properties.set", {
        instanceId: id,
        changes,
        identities,
      });
      setChanges({});
      setIdentities(false);
      const by = (state: string) => Object.values(outcome).filter((o) => o.state === state).length;
      const problems = Object.entries(outcome).filter(([, o]) => o.problem);
      return [
        by("live") && `${by("live")} già attive.`,
        by("restart") && `${by("restart")} dal prossimo avvio.`,
        by("saved") && `${by("saved")} salvate.`,
        ...problems.map(([key, o]) => `${key}: ${o.problem}.`),
      ]
        .filter(Boolean)
        .join(" ");
    });

  if (!view) return <p className="p-5 text-sm text-dim">{error || "Carico…"}</p>;
  if (view.fileMissing) return <p className="p-5 text-sm text-dim">Avvia il server almeno una volta: crea lui le impostazioni.</p>;

  return (
    <div className="page">
      <section className="card mb-3" aria-label="Chi può entrare">
        <h3 className="mb-2 font-semibold">Chi può entrare</h3>
        <ul className="space-y-1">
          {access.map((f) => (
            <li key={f.title} className="text-sm">
              <span className={`font-semibold ${LEVELS[f.level][1]}`}>{LEVELS[f.level][0]}</span>: {f.title}.{" "}
              <span className="text-dim">{f.detail}</span>
            </li>
          ))}
        </ul>
      </section>

      {view.management.available && (
        <label className="mb-3 flex items-start gap-2 text-sm">
          <input
            type="checkbox"
            className="mt-1"
            disabled={busy}
            checked={view.management.enabled}
            onChange={(e) => {
              const enabled = e.target.checked;
              void act(async () => {
                await rpc("properties.setLive", { instanceId: id, enabled });
                return view.running ? "Vale dal prossimo avvio." : undefined;
              });
            }}
          />
          <span>
            Modifiche in diretta
            <span className="block text-xs text-dim">
              Usa il canale di gestione di Minecraft, solo su questo computer e con una chiave nuova a ogni avvio.
              {view.running && view.management.enabled && (view.management.connected ? " Collegato." : " Non ancora collegato.")}
            </span>
          </span>
        </label>
      )}

      <div className="mb-3 flex flex-wrap items-center gap-3">
        <input className="field flex-1" type="search" placeholder="Cerca un'impostazione" aria-label="Cerca un'impostazione" value={search} onChange={(e) => setSearch(e.target.value)} />
        <label className="flex items-center gap-2 text-xs text-dim">
          <input type="checkbox" checked={advanced} onChange={(e) => setAdvanced(e.target.checked)} />
          Tutte
        </label>
      </div>

      {groups.map(({ name, items }) => (
        <section key={name} className="card mb-3">
          <h3 className="mb-2 font-semibold">{name}</h3>
          <ul className="divide-y divide-edge">
            {items.map((p) => (
              <Row
                key={p.key}
                property={p}
                value={changes[p.key] ?? planned(p)}
                changed={p.key in changes}
                running={view.running}
                onChange={(value) => {
                  const { [p.key]: _, ...rest } = changes;
                  setChanges(value === planned(p) ? rest : { ...rest, [p.key]: value });
                }}
                onForget={() => void act(() => rpc("properties.forget", { instanceId: id, key: p.key }))}
              />
            ))}
          </ul>
        </section>
      ))}

      <div className="sticky -bottom-5 space-y-2 border-t border-edge bg-ground py-3">
        {newIdentities && (
          <label className="flex items-start gap-2 text-sm text-sand">
            <input type="checkbox" className="mt-1" checked={identities} onChange={(e) => setIdentities(e.target.checked)} />
            Ho capito: i giocatori cambiano identità, quindi inventari e progressi di prima non si vedranno più. Restano nei file e nel
            backup che Cairn fa adesso.
          </label>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <button className="primary" disabled={!count || busy || (newIdentities && !identities)} onClick={() => void save()}>
            {count ? `Salva ${count} ${count === 1 ? "modifica" : "modifiche"}` : "Salva"}
          </button>
          <button className="button" disabled={!count || busy} onClick={() => setChanges({})}>
            Annulla
          </button>
          {message && <p className="text-sm text-moss">{message}</p>}
          {error && <p className="text-sm text-rust">{error}</p>}
        </div>
      </div>
    </div>
  );
}

function Row({
  property: p,
  value,
  changed,
  running,
  onChange,
  onForget,
}: {
  property: Property;
  value: string;
  changed: boolean;
  running: boolean;
  onChange: (value: string) => void;
  onForget: () => void;
}) {
  const id = `property-${p.key}`;
  const disabled = p.locked !== null;
  const waiting = running && p.active !== null && planned(p) !== p.active;
  return (
    <li className="flex flex-wrap items-center gap-x-4 gap-y-1 py-2">
      <label htmlFor={id} className="min-w-56 flex-1">
        {p.label}
        {changed && <span className="text-ember"> ●</span>}
        <span className="block text-xs text-dim">
          {p.locked ?? p.hint} <code className="opacity-70">{p.key}</code>
          {running && !disabled && (p.live ? " · subito" : p.canBeLive ? " · subito, con le modifiche in diretta" : " · dal riavvio")}
        </span>
        {(waiting || p.pending !== null) && (
          <span className="block text-xs text-sand">
            Adesso: {shown(p, p.active ?? p.saved)}. Dal prossimo avvio: {shown(p, planned(p))}.
            {p.pending !== null && (
              <button type="button" className="ml-1 underline" onClick={onForget}>
                Lascia com'è
              </button>
            )}
          </span>
        )}
      </label>
      {p.kind.type === "bool" ? (
        <input id={id} type="checkbox" disabled={disabled} checked={value === "true"} onChange={(e) => onChange(String(e.target.checked))} />
      ) : p.kind.type === "choice" ? (
        <select id={id} className="field w-56" disabled={disabled} value={value} onChange={(e) => onChange(e.target.value)}>
          {!p.kind.values.some(([v]) => v === value) && <option value={value}>{value}</option>}
          {p.kind.values.map(([v, name]) => (
            <option key={v} value={v}>
              {name}
            </option>
          ))}
        </select>
      ) : (
        <input
          id={id}
          className="field w-56"
          disabled={disabled}
          type={p.kind.type === "int" ? "number" : "text"}
          min={p.kind.type === "int" ? p.kind.min : undefined}
          max={p.kind.type === "int" ? p.kind.max : undefined}
          value={value}
          placeholder={p.default ?? ""}
          onChange={(e) => onChange(e.target.value)}
        />
      )}
    </li>
  );
}
