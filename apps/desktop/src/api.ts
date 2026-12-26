import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef } from "react";
import { explain } from "./messages";
import type { DaemonEvent } from "./types";

export function rpc<T>(method: string, params: object = {}): Promise<T> {
  return invoke<T>("rpc", { method, params }).catch((error) => Promise.reject(explain(error)));
}

export function startDaemon(): Promise<void> {
  return invoke<void>("start_daemon").catch((error) => Promise.reject(explain(error)));
}

/** Subscribes to a Tauri event for the lifetime of the component. */
export function useTauriEvent<T>(name: string, handler: (payload: T) => void) {
  const latest = useRef(handler);
  latest.current = handler;
  useEffect(() => {
    const unlisten = listen<T>(name, (event) => latest.current(event.payload));
    return () => void unlisten.then((stop) => stop());
  }, [name]);
}

export const useDaemonEvent = (handler: (event: DaemonEvent) => void) =>
  useTauriEvent<DaemonEvent>("daemon-event", handler);
