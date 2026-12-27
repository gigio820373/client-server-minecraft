export function size(bytes: number): string {
  const [unit, name] = bytes >= 1024 ** 3 ? [1024 ** 3, "GB"] : bytes >= 1024 ** 2 ? [1024 ** 2, "MB"] : [1024, "KB"];
  return `${(bytes / (unit as number)).toLocaleString("it-IT", { maximumFractionDigits: 1 })} ${name}`;
}

/** Seconds since 1970, as people read them. */
export const when = (seconds: number) => new Date(seconds * 1000).toLocaleString("it-IT");

export function lasting(seconds: number): string {
  const [h, m, s] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, Math.floor(seconds) % 60];
  return h ? `${h} h ${m} min` : m ? `${m} min ${s} s` : `${s} s`;
}

/** Small preferences of this window; without storage they are just forgotten. */
export function recall(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function remember(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Only a convenience.
  }
}
