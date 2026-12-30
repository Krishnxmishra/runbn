import type { Hardware, Rating } from "./api";

/** File sizes, in the decimal gigabytes people see on download pages. */
export function size(bytes: number): string {
  if (bytes < 1e9) return `${Math.round(bytes / 1e6)} MB`;
  if (bytes >= 1e12) return `${(bytes / 1e12).toFixed(1)} TB`;
  return `${(bytes / 1e9).toFixed(bytes < 1e11 ? 1 : 0)} GB`;
}

export function speed(bytesPerSecond: number): string {
  if (bytesPerSecond < 1e6) return `${Math.max(1, Math.round(bytesPerSecond / 1e3))} KB/s`;
  return `${(bytesPerSecond / 1e6).toFixed(bytesPerSecond < 1e7 ? 1 : 0)} MB/s`;
}

/** Memory, rounded to the number printed on the box. */
export function memory(bytes: number): string {
  return `${Math.max(1, Math.round(bytes / 2 ** 30))} GB`;
}

export function duration(seconds: number): string {
  if (seconds < 60) return "less than a minute left";
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `about ${minutes} min left`;
  const hours = Math.floor(minutes / 60);
  return `about ${hours} h ${minutes % 60} min left`;
}

export function graphics(hw: Hardware) {
  return [...hw.gpus].sort((a, b) => Number(a.unified) - Number(b.unified) || b.vram - a.vram)[0];
}

export const RATINGS: Record<Rating, { label: string; dot: string; text: string }> = {
  great: { label: "Runs great", dot: "bg-cyan", text: "text-cyan" },
  well: { label: "Runs well", dot: "bg-sky", text: "text-[#7fb1ff]" },
  slow: { label: "May run slowly", dot: "bg-warn", text: "text-warn" },
  no: { label: "Likely too big", dot: "bg-muted", text: "text-muted" },
};

export const CATEGORIES = {
  chat: "General chat",
  coding: "Coding",
  reasoning: "Reasoning",
  writing: "Writing",
  images: "Making pictures",
  video: "Making videos",
} as const;
