import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
const heard = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, handler: (event: { payload: unknown }) => void) => {
    heard.set(name, handler);
    return () => {};
  },
}));

import { useJob } from "../src/useJob";
import { usePolling } from "../src/usePolling";

let hidden = false;
beforeEach(() => {
  vi.useFakeTimers();
  hidden = false;
  Object.defineProperty(document, "hidden", { configurable: true, get: () => hidden });
  invoke.mockReset();
});
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});
const pass = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

test("nothing is asked while the window is hidden, and it catches up on return", async () => {
  const read = vi.fn(async () => {});
  const { unmount } = renderHook(() => usePolling(read, 1000));
  await pass(2000);
  expect(read).toHaveBeenCalledTimes(3);
  hidden = true;
  await pass(10_000);
  expect(read).toHaveBeenCalledTimes(3);
  hidden = false;
  document.dispatchEvent(new Event("visibilitychange"));
  await pass(0);
  expect(read).toHaveBeenCalledTimes(4);
  unmount();
  await pass(10_000);
  expect(read).toHaveBeenCalledTimes(4);
});

test("nothing is asked from the notification area", async () => {
  const read = vi.fn(async () => {});
  renderHook(() => usePolling(read, 1000));
  await pass(0);
  heard.get("window-visible")!({ payload: false });
  await pass(10_000);
  expect(read).toHaveBeenCalledTimes(1);
  heard.get("window-visible")!({ payload: true });
  await pass(0);
  expect(read).toHaveBeenCalledTimes(2);
});

test("a slow answer does not pile up questions", async () => {
  const read = vi.fn(() => new Promise(() => {}));
  renderHook(() => usePolling(read, 1000));
  await pass(10_000);
  expect(read).toHaveBeenCalledTimes(1);
});

const running = { jobId: 7, state: "running", stage: "saving files", done: 1, total: 2, result: null, error: null };

test("one lost answer does not end a job", async () => {
  const [done, failed] = [vi.fn(), vi.fn()];
  invoke.mockResolvedValueOnce({ jobId: 7 });
  const { result } = renderHook(() => useJob(done, failed));
  await act(() => result.current.start("backup.create", {}));
  invoke.mockRejectedValueOnce("cairnd closed the connection");
  await pass(400);
  expect(result.current.running).toBe(true);
  invoke.mockResolvedValueOnce(running).mockResolvedValueOnce({ ...running, state: "done", result: { id: "a" } });
  await pass(800);
  expect(done).toHaveBeenCalledExactlyOnceWith({ id: "a" });
  expect(failed).not.toHaveBeenCalled();
});

test("an engine that never answers is reported once", async () => {
  const failed = vi.fn();
  invoke.mockResolvedValueOnce({ jobId: 7 }).mockRejectedValue("cairnd is not running: os error 2");
  const { result } = renderHook(() => useJob(vi.fn(), failed));
  await act(() => result.current.start("backup.create", {}));
  await pass(60_000);
  expect(failed).toHaveBeenCalledExactlyOnceWith("Il motore di Cairn non risponde.");
  expect(result.current.running).toBe(false);
});
