/** 75.4 → "1:15", 3725 → "1:02:05". */
export function clock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const mm = h > 0 ? String(m).padStart(2, "0") : String(m);
  return `${h > 0 ? h + ":" : ""}${mm}:${String(sec).padStart(2, "0")}`;
}

/** Human duration: "45 min", "1 h 05", "30 s". */
export function humanDuration(seconds: number): string {
  if (seconds < 60) return `${Math.round(seconds)} s`;
  const m = Math.round(seconds / 60);
  if (m < 60) return `${m} min`;
  return `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, "0")}`;
}

export function shortDate(ms: number, locale: string): string {
  const d = new Date(ms);
  const now = new Date();
  const sameYear = d.getFullYear() === now.getFullYear();
  return d.toLocaleDateString(locale, {
    day: "numeric",
    month: "short",
    ...(sameYear ? {} : { year: "numeric" }),
  });
}

export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

export function stripExtension(name: string): string {
  return name.replace(/\.[^.]+$/, "");
}

export function gigabytes(bytes: number, locale: string): string {
  return (bytes / 1e9).toLocaleString(locale, { maximumFractionDigits: 1 }) + " Go";
}

/**
 * Both amounts of a download, in the unit that suits `total`: MB under 1 GB,
 * so the speaker models alone (47 MB) never read "0.0 GB of 0.0 GB".
 */
export function downloadAmounts(
  done: number,
  total: number,
  locale: string,
  units: { gb: string; mb: string },
): { done: string; total: string } {
  const format =
    total < 1e9
      ? (bytes: number) => `${Math.round(bytes / 1e6).toLocaleString(locale)} ${units.mb}`
      : (bytes: number) =>
          `${(bytes / 1e9).toLocaleString(locale, { maximumFractionDigits: 1, minimumFractionDigits: bytes < 1e10 ? 1 : 0 })} ${units.gb}`;
  return { done: format(done), total: format(total) };
}
