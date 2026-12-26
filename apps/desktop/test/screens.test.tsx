import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

import App from "../src/App";
import Server from "../src/Server";
import type { Instance } from "../src/types";

const server: Instance = {
  id: "a1",
  name: "Casa",
  state: "running",
  server: { provider: "paper", version: "1.21.4", build: null, memoryMb: 2048, port: 25565, lan: false },
};
let answers: Record<string, unknown>;
let calls: string[];

beforeEach(() => {
  calls = [];
  answers = {
    "instance.list": [server],
    "instance.logs": { lines: [], nextOffset: 0 },
    "instance.drift": { offline: false, changes: [] },
    "instance.metrics": { samples: [], players: [], memoryLimitMb: null, tick: null, governor: null },
    "catalog.providers": ["paper"],
    "system.info": { notice: null },
    "compose.validate": { slots: [], plan: {}, ready: false },
    "backup.list": { backups: [], policy: { everyHours: 0, keep: 10 } },
    "instance.audit": [],
    "storage.get": {},
  };
  invoke.mockReset();
  invoke.mockImplementation(async (command: string, args?: { method: string; params: { fromOffset?: number } }) => {
    if (command !== "rpc") return undefined;
    calls.push(args!.method);
    const answer = answers[args!.method];
    return typeof answer === "function" ? answer(args!.params) : answer;
  });
});
afterEach(cleanup);

test("closing a server by force asks first", async () => {
  render(<Server instance={server} onChanged={async () => {}} />);
  const user = userEvent.setup();
  await user.click(screen.getByRole("button", { name: "Termina" }));
  expect(calls).not.toContain("instance.kill");
  await user.click(screen.getByRole("button", { name: /Non salva il mondo/ }));
  expect(calls).toContain("instance.kill");
});

test("a long console is read to the end and keeps the last lines", async () => {
  const all = Array.from({ length: 5000 }, (_, n) => `riga ${n}`);
  answers["instance.logs"] = ({ fromOffset = 0 }) => ({
    lines: all.slice(fromOffset, fromOffset + 1000),
    nextOffset: Math.min(all.length, fromOffset + 1000),
  });
  render(<Server instance={server} onChanged={async () => {}} />);
  await screen.findByText("riga 4999");
  expect(screen.getByTestId("console").children).toHaveLength(2000);
  expect(screen.queryByText("riga 2999")).toBeNull();
});

test("the screens opened on demand appear", async () => {
  render(<Server instance={server} onChanged={async () => {}} />);
  const user = userEvent.setup();
  await user.click(screen.getByRole("tab", { name: "Backup" }));
  await screen.findByRole("button", { name: "Fai un backup" });
});

test("a repaired list of servers is told once", async () => {
  answers["system.info"] = { notice: "L'elenco dei server era danneggiato." };
  render(<App />);
  await screen.findByRole("alert");
  await userEvent.setup().click(screen.getByRole("button", { name: "Ho capito" }));
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
});

test("a mistake in one screen leaves the rest of the window usable", async () => {
  vi.spyOn(console, "error").mockImplementation(() => {});
  answers["instance.drift"] = {};
  const swallow = (event: ErrorEvent) => event.preventDefault();
  window.addEventListener("error", swallow);
  render(<App />);
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: /Casa/ }));
  await screen.findByText("Questa schermata si è bloccata.");
  await user.click(screen.getByRole("button", { name: "Nuovo server" }));
  await screen.findByText("Crea il tuo server");
  window.removeEventListener("error", swallow);
});
