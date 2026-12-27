import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
// A real map needs a real window; its drawing is what the screens care about.
vi.mock("../src/MapPicker", async (original) => ({
  ...(await original<object>()),
  default: ({ onChange }: { onChange: (d: object) => void }) => (
    <button onClick={() => onChange({ area: [44.49, 11.34, 44.5, 11.35], shape: null, spawn: null })}>disegna</button>
  ),
}));

import Activity from "../src/Activity";
import Generator from "../src/Generator";
import Live from "../src/Live";
import LiveWorld from "../src/LiveWorld";
import Properties from "../src/Properties";
import type { Instance } from "../src/types";
import Worlds from "../src/Worlds";

const server: Instance = {
  id: "a1",
  name: "Casa",
  state: "stopped",
  server: { provider: "paper", version: "1.21.4", build: null, memoryMb: 2048, port: 25565, lan: false },
};
const world = {
  id: "w1",
  name: "Isola",
  origin: "arnis",
  createdAt: 1,
  trashedAt: null,
  instanceId: null,
  instanceName: null,
  running: false,
  current: false,
  sizeBytes: 5 * 1024 ** 2,
  icon: null,
  hasMap: false,
  areas: null,
  problem: null,
  info: { version: "1.21.4", seed: "-9223372036854775808", spawn: [0, 64, 0], lastPlayed: null, hardcore: false },
};
let answers: Record<string, unknown>;
let calls: [string, Record<string, unknown>][];
const sent = (method: string) => calls.filter(([m]) => m === method).map(([, params]) => params);
const ended = (over: object) => ({ jobId: 1, state: "done", stage: "", done: 1, total: 1, result: null, error: null, ...over });

beforeEach(() => {
  calls = [];
  answers = { "world.list": [world], "backup.list": { backups: [] } };
  invoke.mockReset();
  invoke.mockImplementation(async (command: string, args?: { method: string; params: Record<string, unknown> }) => {
    if (command !== "rpc") return undefined;
    calls.push([args!.method, args!.params]);
    const answer = answers[args!.method];
    if (answer instanceof Error) throw answer.message;
    return typeof answer === "function" ? answer(args!.params) : answer;
  });
});
afterEach(cleanup);

test("an unknown version is used only after a second yes", async () => {
  answers["world.attach"] = ({ unknownVersion }: { unknownVersion?: boolean }) => {
    if (!unknownVersion) throw "versione da confermare: non so se il mondo (25w14a) va bene per il server 1.21.4";
    return { jobId: 1 };
  };
  answers["job.get"] = ended({ result: { worldId: "w1" } });
  render(<Worlds instances={[server]} />);
  const user = userEvent.setup();
  await user.selectOptions(await screen.findByLabelText("Server per Isola"), "a1");
  await user.click(screen.getByRole("button", { name: "Usa" }));
  await user.click(await screen.findByRole("button", { name: /Usalo lo stesso/ }));
  await screen.findByText("Fatto.", {}, { timeout: 3000 });
  expect(sent("world.attach")).toEqual([
    { worldId: "w1", instanceId: "a1" },
    { worldId: "w1", instanceId: "a1", unknownVersion: true },
  ]);
});

test("a world in use offers no way to lose it, and the trash wants its name", async () => {
  answers["world.list"] = [
    { ...world, id: "w2", name: "Accesa", instanceId: "a1", instanceName: "Casa", current: true, running: true },
    { ...world, trashedAt: 5 },
  ];
  render(<Worlds instances={[{ ...server, state: "running" }]} />);
  const user = userEvent.setup();
  expect(await screen.findByRole("button", { name: "Togli dal server" })).toHaveProperty("disabled", true);
  expect(screen.queryByRole("button", { name: "Sposta nel cestino" })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Cestino (1)" }));
  const purge = screen.getByRole("button", { name: "Elimina per sempre", hidden: true });
  expect(purge).toHaveProperty("disabled", true);
  await user.type(screen.getByLabelText("Nome per confermare"), "Isola");
  await user.click(purge);
  expect(sent("world.purge")).toEqual([{ worldId: "w1", name: "Isola" }]);
});

test("the map asks before touching land that exists", async () => {
  const setting = (key: string, kind: object, inProject = "free") => ({ key, group: "Modalità", label: key, hint: "", kind, advanced: false, inProject });
  answers["map.options"] = {
    version: "3.6.0",
    settings: [
      setting("winter", { type: "switch", default: false }),
      setting("no-buildings", { type: "without" }),
      setting("scale", { type: "number", min: 0.05, max: 4, default: 1 }, "fixed"),
      setting("traffic-lights", { type: "flag" }, "no"),
    ],
    profiles: [{ name: "Inverno", about: "", settings: { winter: true }, builtIn: true }],
    credits: "Arnis",
    services: { credit: "© OpenStreetMap contributors" },
    hasMapillaryToken: false,
  };
  answers["map.drawings"] = [];
  answers["map.check"] = { km2: 0.9, blocks: [800, 1100], warnings: [], sources: ["OpenStreetMap"] };
  answers["world.list"] = [{ ...world, areas: [{ id: 1, area: [44.4, 11.3, 44.5, 11.4], createdAt: 1 }] }];
  answers["map.generate"] = { jobId: 1 };
  answers["catalog.versions"] = [];
  answers["job.get"] = ended({ state: "failed", error: "la nuova zona cambierebbe 7 chunk già esistenti" });
  render(<Generator instances={[server]} onBuilt={async () => {}} />);
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "disegna" }));
  await user.click(screen.getByRole("button", { name: "Inverno" }));
  expect(screen.getByRole("checkbox", { name: "winter" })).toHaveProperty("checked", true);
  await user.click(screen.getByRole("checkbox", { name: "no-buildings" }));
  await user.selectOptions(screen.getByLabelText("Che mondo è"), "w1");
  expect(screen.queryByRole("checkbox", { name: "traffic-lights" })).toBeNull();
  expect(screen.getByLabelText("scale")).toHaveProperty("disabled", true);
  const add = await screen.findByRole("button", { name: "Aggiungi la zona" });
  await waitFor(() => expect(add).toHaveProperty("disabled", false));
  await user.click(add);
  await screen.findByRole("button", { name: /Sostituisci quel terreno in Isola/ }, { timeout: 3000 });
  // Another request is another question.
  await user.type(screen.getByLabelText("Nome"), "x");
  expect(screen.queryByRole("button", { name: /Sostituisci quel terreno/ })).toBeNull();
  await user.clear(screen.getByLabelText("Nome"));
  await user.click(screen.getByRole("button", { name: /Sostituisci quel terreno/ }));
  const [first, second] = sent("map.generate");
  expect(first).toMatchObject({ worldId: "w1", overwrite: false, project: false, settings: { winter: true, "no-buildings": false } });
  expect(second).toMatchObject({ overwrite: true });
});

test("settings show what is in use and what waits", async () => {
  const property = (key: string, over: object) => ({
    key, group: "Gioco", label: key, hint: "", kind: { type: "bool" }, default: "false", advanced: false,
    locked: null, live: false, canBeLive: false, saved: "false", active: "false", pending: null, ...over,
  });
  answers["properties.get"] = {
    properties: [
      property("hardcore", { pending: "true" }),
      property("online-mode", { saved: "true", active: "true", default: "true" }),
      property("server-port", { kind: { type: "int", min: 1, max: 65534 }, saved: "25565", active: "25565", locked: "La decide Cairn" }),
    ],
    running: true,
    fileMissing: false,
    management: { available: true, enabled: false, connected: false },
  };
  answers["access.check"] = [{ level: "good", title: "Account verificati", detail: "" }];
  answers["properties.set"] = { "online-mode": { state: "restart" } };
  render(<Properties id="a1" state="running" />);
  const user = userEvent.setup();
  await screen.findByText(/Adesso: no\. Dal prossimo avvio: sì\./);
  expect(screen.getByLabelText(/server-port/)).toHaveProperty("disabled", true);
  await user.click(screen.getByLabelText(/online-mode/));
  const save = screen.getByRole("button", { name: "Salva 1 modifica" });
  expect(save).toHaveProperty("disabled", true);
  const consent = () => screen.getByRole("checkbox", { name: /Ho capito: i giocatori cambiano identità/ });
  await user.click(consent());
  await user.click(screen.getByRole("button", { name: "Annulla" }));
  await user.click(screen.getByLabelText(/online-mode/));
  expect(consent()).toHaveProperty("checked", false);
  await user.click(consent());
  await user.click(save);
  await screen.findByText("1 dal prossimo avvio.");
  expect(sent("properties.set")).toEqual([{ instanceId: "a1", changes: { "online-mode": "false" }, identities: true }]);
});

test("blocks change only after a preview of the same request", async () => {
  const capabilities = ["server.status", "worlds.list", "players.list", "blocks.preview", "blocks.apply", "edits.list"];
  answers["admin.status"] = {
    supported: true, reason: null, running: true, installed: true, upToDate: true, version: "1.0.0", linked: true,
    connected: { minecraft: "26.3", server: "Paper", plugin: "1.0.0", capabilities }, problem: null, permissions: [],
  };
  answers["admin.call"] = ({ op }: { op: string }) =>
    op === "server.status"
      ? { uptimeSeconds: 60, tps: [20], mspt: 3, memoryUsedMb: 1, memoryMaxMb: 2, players: 0, maxPlayers: 20 }
      : op === "worlds.list"
        ? [{ name: "world", time: 0, weather: "clear", difficulty: "easy", spawn: [0, 64, 0], border: { size: 100, x: 0, z: 0 }, minY: -64, maxY: 319, loadedChunks: 1, players: 0, main: true }]
        : [];
  answers["admin.run"] = { jobId: 1 };
  answers["job.get"] = ended({ result: { editId: "", changed: 12, same: 0, keptContainers: 0, missing: 0 } });
  render(<Live instance={{ ...server, state: "running" }} />);
  const user = userEvent.setup();
  await user.click(await screen.findByRole("tab", { name: "Blocchi" }));
  await user.click(await screen.findByRole("button", { name: "Anteprima" }));
  await screen.findByText(/Cambierebbero 12 blocchi/, {}, { timeout: 3000 });
  const apply = screen.getByRole("button", { name: "Applica" });
  expect(apply).toHaveProperty("disabled", false);
  await user.clear(screen.getByLabelText("Blocco da mettere"));
  await user.type(screen.getByLabelText("Blocco da mettere"), "minecraft:glass");
  expect(apply).toHaveProperty("disabled", true);
  expect(sent("admin.run")).toHaveLength(1);
});

test("a server without plugins is told so", async () => {
  answers["admin.status"] = { supported: false, reason: "questo tipo di server non accetta plugin", permissions: [] };
  render(<Live instance={server} />);
  await screen.findByText(/non accetta plugin/);
});

test("a live world waits for the EULA and a place to start", async () => {
  answers["catalog.versions"] = ["26w01a", "26.3", "1.21.11"];
  answers["live.create"] = { jobId: 1 };
  answers["job.get"] = ended({ result: { id: "nuovo" } });
  const built = vi.fn(async () => {});
  const show = (spawn: [number, number] | null) => (
    <LiveWorld start={{ area: null, spawn }} settings={{ winter: true }} projects={[]} onBuilt={built} />
  );
  const { rerender } = render(show(null));
  const user = userEvent.setup();
  await user.type(screen.getByLabelText("Nome del server"), "Vivo");
  await waitFor(() => expect(screen.getByLabelText("Versione di Minecraft")).toHaveProperty("value", "26.3"));
  const create = screen.getByRole("button", { name: "Crea il server dal vivo", hidden: true });
  await user.click(screen.getByRole("checkbox", { name: /Accetto le condizioni/, hidden: true }));
  expect(create).toHaveProperty("disabled", true);
  rerender(show([44.49, 11.34]));
  expect(create).toHaveProperty("disabled", false);
  await user.click(screen.getByRole("checkbox", { name: /Accetto le condizioni/, hidden: true }));
  expect(create).toHaveProperty("disabled", true);
  await user.click(screen.getByRole("checkbox", { name: /Accetto le condizioni/, hidden: true }));
  await user.click(create);
  await waitFor(() => expect(built).toHaveBeenCalledWith("nuovo"), { timeout: 3000 });
  expect(sent("live.create")[0]).toMatchObject({ acceptEula: true, version: "26.3", lan: false, map: { spawn: [44.49, 11.34], settings: { winter: true } } });
});

test("only jobs that can stop offer it", async () => {
  const now = Date.now() / 1000;
  const job = { stage: "Copio", done: 50, total: 100, result: null, error: null, endedAt: null, state: "running", startedAt: now - 60 };
  answers["job.list"] = [
    { ...job, jobId: 2, title: "Importazione", canCancel: true },
    { ...job, jobId: 1, title: "Ripristino", canCancel: false, state: "failed", endedAt: now, error: "spazio su disco insufficiente: servono 9 MB liberi, ce ne sono 1" },
  ];
  answers["job.cancel"] = null;
  render(<Activity />);
  const user = userEvent.setup();
  const items = await screen.findAllByRole("listitem");
  expect(items[0].textContent).toMatch(/ancora circa (59 s|1 min)/);
  expect(within(items[1]).queryByRole("button")).toBeNull();
  await user.click(within(items[0]).getByRole("button", { name: "Annulla" }));
  expect(sent("job.cancel")).toEqual([{ jobId: 2 }]);
});
