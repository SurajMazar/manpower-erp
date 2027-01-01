import { asDensity, type Density } from "../tokens";

/** How one person wants to see the app. Kept in a cookie that holds nothing else, so the server already draws it right. */
export type Look = { mode: "light" | "dark" | "system"; contrast: "normal" | "high"; density: Density | null; was: "light" | "dark" };
export const LOOK_COOKIE = "look";
export function readLook(raw: string | undefined, fallback: string): Look {
  const [mode, contrast, density, was] = (raw ?? "").split(".");
  const m = mode === "dark" || mode === "system" || mode === "light" ? mode : fallback === "dark" || fallback === "system" ? fallback : "light";
  return { mode: m, contrast: contrast === "high" ? "high" : "normal", density: density ? asDensity(density) : null, was: was === "dark" ? "dark" : "light" };
}
export const writeLook = (l: Look) => { document.cookie = `${LOOK_COOKIE}=${l.mode}.${l.contrast}.${l.density ?? ""}.${l.was}; path=/; max-age=31536000; samesite=lax${location.protocol === "https:" ? "; secure" : ""}`; };
export const isDark = (l: Look) => (l.mode === "system" ? l.was === "dark" : l.mode === "dark");
