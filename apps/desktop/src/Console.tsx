import { invoke } from "@tauri-apps/api/core";
import { memo, useEffect, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import Icon from "./Icon";

/** `key` is the line's place since the console was opened. */
export interface Row {
  key: number;
  text: string;
}

/** What Cairn's own measurements print: hidden unless asked for. */
const TECHNICAL = /System chat: (The game is running normally|Target tick rate|Percentiles)|Average time per tick/;

const LEVELS = {
  all: ["Tutto", /^/],
  warnings: ["Avvisi ed errori", /(WARN|ERROR|FATAL)\]|Exception|^\s+at /],
  errors: ["Solo errori", /(ERROR|FATAL)\]|Exception|^\s+at /],
  chat: ["Chat e ingressi", /INFO\]: (<|\[Not Secure\] <|\S+ (joined|left) the game)/],
} as const;

/** Beginnings of commands every version knows, offered while typing. */
const COMMANDS =
  "advancement ban ban-ip banlist clear clone damage datapack deop difficulty effect enchant execute experience fill forceload function gamemode gamerule give help kick kill list locate loot me msg op pardon particle place playsound reload save-all save-off save-on say schedule scoreboard seed setblock setidletimeout setworldspawn spawnpoint spreadplayers stop summon tag team teleport tellraw time title tp weather whitelist worldborder".split(" ");

/** Things people ask a server often, without having to remember the words. */
const QUICK = [
  ["Chi c'è", "list"],
  ["Salva il mondo", "save-all"],
  ["Fai giorno", "time set day"],
  ["Togli la pioggia", "weather clear"],
] as const;

/** playit's links open with a click; the app refuses every other address. */
function linked(line: string) {
  return line.split(/(https:\/\/playit\.gg\/[A-Za-z0-9/_-]+)/).map((part, i) =>
    i % 2 ? (
      <button key={i} className="text-ember underline" onClick={() => void invoke("open_link", { url: part })}>
        {part}
      </button>
    ) : (
      part
    ),
  );
}

function save(text: string) {
  const anchor = document.createElement("a");
  anchor.href = URL.createObjectURL(new Blob([text], { type: "text/plain" }));
  anchor.download = `console ${new Date().toISOString().slice(0, 16).replace(":", ".")}.txt`;
  anchor.click();
  URL.revokeObjectURL(anchor.href);
}

function colour(line: string) {
  if (/(ERROR|FATAL)\]|Exception|^\s+at /.test(line)) return "text-rust";
  if (/WARN\]/.test(line)) return "text-sand";
  if (/Done \(/.test(line)) return "text-moss";
  return "";
}

// A busy server writes many lines: the ones already drawn stay as they are.
const Line = memo(function Line({ text }: { text: string }) {
  return <div className={colour(text)}>{linked(text)}</div>;
});

export default function Console({
  lines,
  running,
  onCommand,
}: {
  lines: Row[];
  running: boolean;
  onCommand: (line: string) => void;
}) {
  const [command, setCommand] = useState("");
  const [search, setSearch] = useState("");
  const [technical, setTechnical] = useState(false);
  const [level, setLevel] = useState<"all" | "warnings" | "errors" | "chat">("all");
  const [following, setFollowing] = useState(true);
  const box = useRef<HTMLDivElement>(null);
  const history = useRef<string[]>([]);
  const back = useRef(0);

  const wanted = search.trim().toLowerCase();
  const shown = lines.filter(
    ({ text }) => (technical || !TECHNICAL.test(text)) && LEVELS[level][1].test(text) && (!wanted || text.toLowerCase().includes(wanted)),
  );

  useEffect(() => {
    if (following && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [lines, technical, level, search, following]);

  function send(event: FormEvent) {
    event.preventDefault();
    const line = command.trim();
    if (!line) return;
    history.current = [...history.current.filter((old) => old !== line), line].slice(-50);
    back.current = 0;
    setFollowing(true);
    onCommand(line);
    setCommand("");
  }

  /** Arrow up and down bring back what was already sent. */
  function recall(event: KeyboardEvent) {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    event.preventDefault();
    const list = history.current;
    back.current = Math.max(0, Math.min(list.length, back.current + (event.key === "ArrowUp" ? 1 : -1)));
    setCommand(back.current ? list[list.length - back.current] : "");
  }

  return (
    <>
      <div className="flex flex-wrap items-center gap-3 px-5 py-2">
        <input
          className="field w-56 py-1!"
          type="search"
          placeholder="Cerca nella console"
          aria-label="Cerca nella console"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
        <label className="flex items-center gap-2 text-xs text-dim">
          <input type="checkbox" checked={technical} onChange={(e) => setTechnical(e.target.checked)} />
          Messaggi tecnici
        </label>
        <select className="field py-1! text-xs" aria-label="Quali righe" value={level} onChange={(e) => setLevel(e.target.value as typeof level)}>
          {Object.entries(LEVELS).map(([key, [label]]) => (
            <option key={key} value={key}>
              {label}
            </option>
          ))}
        </select>
        <span className="flex-1" />
        <button className="ghost text-xs" disabled={!shown.length} onClick={() => save(shown.map((row) => row.text).join("\n"))}>
          <Icon name="down" size={14} />
          Esporta
        </button>
        <button className="ghost text-xs" disabled={!shown.length} onClick={() => void navigator.clipboard.writeText(shown.map((row) => row.text).join("\n"))}>
          <Icon name="copy" size={14} />
          Copia
        </button>
      </div>
      <div className="relative mx-5 min-h-0 flex-1">
        <div
          ref={box}
          onScroll={(e) => {
            const el = e.currentTarget;
            setFollowing(el.scrollHeight - el.scrollTop - el.clientHeight < 40);
          }}
          className="h-full overflow-y-auto rounded-xl border border-edge bg-[#0e0c0a] px-4 py-3 font-mono text-xs leading-5 break-all whitespace-pre-wrap select-text"
          data-testid="console"
        >
          {lines.length === 0 && (
            <p className="text-dim">La console è vuota. Premi Avvia: qui vedrai cosa fa il server.</p>
          )}
          {lines.length > 0 && shown.length === 0 && <p className="text-dim">Nessuna riga corrisponde.</p>}
          {shown.map((row) => (
            <Line key={row.key} text={row.text} />
          ))}
        </div>
        {!following && (
          <button className="primary absolute right-4 bottom-3 shadow-lg" onClick={() => setFollowing(true)}>
            <Icon name="down" size={14} />
            Ultime righe
          </button>
        )}
      </div>
      <div className="flex flex-wrap gap-2 px-5 pt-2">
        {QUICK.map(([label, line]) => (
          <button key={line} className="button text-xs" disabled={!running} title={line} onClick={() => onCommand(line)}>
            {label}
          </button>
        ))}
      </div>
      <form onSubmit={send} className="flex gap-2 px-5 py-3">
        <input
          className="field flex-1 font-mono"
          aria-label="Comando del server"
          placeholder={running ? "Scrivi un comando e premi Invio (frecce ↑↓ per i precedenti)" : "Il server è fermo"}
          value={command}
          disabled={!running}
          onChange={(e) => setCommand(e.target.value)}
          onKeyDown={recall}
          list="commands"
          autoComplete="off"
        />
        <datalist id="commands">
          {command.length > 0 && !command.includes(" ") && COMMANDS.map((c) => <option key={c} value={c} />)}
        </datalist>
        <button className="button" disabled={!running || !command.trim()}>
          Invia
        </button>
      </form>
    </>
  );
}
