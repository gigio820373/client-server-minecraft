import { useEffect, useRef } from "react";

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
      if (busy || document.hidden) return;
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
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", shown);
    };
  }, [ms, enabled]);
}
