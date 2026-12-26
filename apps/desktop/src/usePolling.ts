import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef } from "react";

/** WebView2 does not tell the page that its window was hidden: the app does. */
let away = false;
const wakers = new Set<() => void>();
void listen<boolean>("window-visible", ({ payload }) => {
  away = !payload;
  wakers.forEach((wake) => wake());
}).catch(() => {});

/**
 * Calls `read` now and then every `ms`, one call at a time. Nothing is asked
 * while the window is hidden in the notification area; it catches up on return.
 */
export function usePolling(read: () => Promise<unknown>, ms: number, enabled = true) {
  const latest = useRef(read);
  latest.current = read;
  useEffect(() => {
    if (!enabled) return;
    let busy = false;
    const tick = async () => {
      if (busy || away || document.hidden) return;
      busy = true;
      try {
        await latest.current();
      } finally {
        busy = false;
      }
    };
    void tick();
    const timer = setInterval(() => void tick(), ms);
    const shown = () => void tick();
    document.addEventListener("visibilitychange", shown);
    wakers.add(shown);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", shown);
      wakers.delete(shown);
    };
  }, [ms, enabled]);
}
