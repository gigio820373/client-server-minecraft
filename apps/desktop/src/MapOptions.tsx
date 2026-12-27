import { useMemo } from "react";

type Kind =
  | { type: "switch"; default: boolean }
  | { type: "flag" }
  | { type: "without" }
  | { type: "int"; min: number; max: number; step: number; default: number }
  | { type: "number"; min: number; max: number; default: number }
  | { type: "choice"; values: [string, string][] }
  | { type: "shares"; names: [string, string][] }
  | { type: "seed" }
  | { type: "file" }
  | { type: "folder" };

export interface MapSetting {
  key: string;
  group: string;
  label: string;
  hint: string;
  kind: Kind;
  advanced: boolean;
  inProject: "free" | "fixed" | "no";
}

export type Values = Record<string, unknown>;

/** What a setting is worth when nobody touched it. */
export function initial({ key, kind }: MapSetting): unknown {
  switch (kind.type) {
    case "switch":
    case "int":
    case "number":
      return kind.default;
    case "without":
      return true;
    case "flag":
      return false;
    case "choice":
      return key === "christmas" ? "off" : kind.values[0][0];
    case "shares":
      return {};
    default:
      return "";
  }
}

/** Controls for everything Arnis can do, drawn from the engine's own list. */
export default function MapOptions({
  settings,
  values,
  onChange,
  advanced,
  project,
  growing,
}: {
  settings: MapSetting[];
  values: Values;
  onChange: (next: Values) => void;
  advanced: boolean;
  project: boolean;
  /** Adding to a project that already has its first area. */
  growing: boolean;
}) {
  const groups = useMemo(() => {
    const shown = settings.filter((s) => (advanced || !s.advanced) && !(project && s.inProject === "no"));
    return [...new Set(shown.map((s) => s.group))].map((name) => ({ name, items: shown.filter((s) => s.group === name) }));
  }, [settings, advanced, project]);

  function set(setting: MapSetting, value: unknown) {
    const next = { ...values };
    // Only what differs is kept, so a profile says what it is about.
    if (value === "" || value === initial(setting)) delete next[setting.key];
    else next[setting.key] = value;
    onChange(next);
  }

  return (
    <div className="space-y-2">
      {groups.map(({ name, items }, i) => {
        const touched = items.filter((s) => s.key in values).length;
        return (
          <details key={name} className="card py-3" open={i === 0}>
            <summary className="font-semibold">
              {name}
              {touched > 0 && <span className="ml-2 text-xs font-normal text-ember">{touched} {touched === 1 ? "cambiata" : "cambiate"}</span>}
            </summary>
            <div className="mt-3 grid gap-x-6 gap-y-3 md:grid-cols-2">
              {items.map((setting) => (
                <Control
                  key={setting.key}
                  setting={setting}
                  value={values[setting.key] ?? initial(setting)}
                  locked={growing && setting.inProject === "fixed"}
                  onChange={(value) => set(setting, value)}
                />
              ))}
            </div>
          </details>
        );
      })}
    </div>
  );
}

function Control({
  setting: { label, hint, kind, key },
  value,
  locked,
  onChange,
}: {
  setting: MapSetting;
  value: unknown;
  locked: boolean;
  onChange: (value: unknown) => void;
}) {
  const about = locked ? "Decisa dalla prima zona del progetto." : hint;
  const note = about && <span className="block text-xs text-dim">{about}</span>;
  if (kind.type === "switch" || kind.type === "flag" || kind.type === "without") {
    return (
      <label className="flex items-start gap-2">
        <input type="checkbox" className="mt-1" disabled={locked} checked={value === true} onChange={(e) => onChange(e.target.checked)} />
        <span>
          {label}
          {note}
        </span>
      </label>
    );
  }
  if (kind.type === "shares") {
    const shares = value as Record<string, number>;
    return (
      <fieldset className="md:col-span-2" disabled={locked}>
        <legend>{label}</legend>
        {note}
        <div className="mt-1 grid grid-cols-2 gap-x-6 md:grid-cols-4">
          {kind.names.map(([id, name]) => (
            <label key={id} className="text-xs text-dim">
              {name}: {shares[id] ?? 100}%
              <input
                type="range"
                className="w-full"
                min={0}
                max={200}
                step={10}
                value={shares[id] ?? 100}
                onChange={(e) => {
                  const { [id]: _, ...rest } = shares;
                  const n = Number(e.target.value);
                  const next = n === 100 ? rest : { ...rest, [id]: n };
                  onChange(Object.keys(next).length ? next : "");
                }}
              />
            </label>
          ))}
        </div>
      </fieldset>
    );
  }
  const id = `map-${key}`;
  return (
    <div>
      <label htmlFor={id}>{label}</label>
      {kind.type === "choice" ? (
        <select id={id} className="field mt-1 w-full" disabled={locked} value={String(value)} onChange={(e) => onChange(e.target.value)}>
          {kind.values.map(([v, name]) => (
            <option key={v} value={v}>
              {name}
            </option>
          ))}
        </select>
      ) : kind.type === "int" || kind.type === "number" ? (
        <input
          id={id}
          type="number"
          className="field mt-1 w-full"
          disabled={locked}
          min={kind.min}
          max={kind.max}
          step={kind.type === "int" ? kind.step : "any"}
          value={String(value)}
          onChange={(e) => onChange(e.target.value === "" ? "" : Number(e.target.value))}
        />
      ) : (
        <input
          id={id}
          className="field mt-1 w-full"
          disabled={locked}
          placeholder={kind.type === "seed" ? "quello di sempre" : kind.type === "file" ? "percorso del file" : "percorso della cartella"}
          value={String(value)}
          onChange={(e) => onChange(e.target.value)}
        />
      )}
      {note}
    </div>
  );
}
