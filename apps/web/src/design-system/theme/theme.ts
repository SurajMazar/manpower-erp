/** Turns the few values an administrator chooses into every colour the interface needs, and keeps text readable whatever they choose. */
import { CHART, DENSITY, LEGS, LEG_COLOR, asDensity, palette } from "../tokens";

export type Tokens = { primary: string; accent: string; radius: number; density: string; font: string; sidebar: string; fontSize: number; nav: string; mode: string };
export const DEFAULT: Tokens = { primary: "#1f4a8c", accent: "#0f766e", radius: 4, density: "comfortable", font: "plex", sidebar: "brand", fontSize: 14, nav: "comfortable", mode: "light" };

type Rgb = [number, number, number];
const parse = (h: string): Rgb => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) as Rgb;
const hex = (c: Rgb) => `#${c.map((x) => Math.round(x).toString(16).padStart(2, "0")).join("")}`;
const mix = (a: Rgb, b: Rgb, t: number): Rgb => a.map((x, i) => x + ((b[i] ?? 0) - x) * t) as Rgb;
const lum = (c: Rgb) => { const [r, g, b] = c.map((x) => { const v = x / 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }) as Rgb; return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
export const contrast = (a: string, b: string) => { const [x, y] = [lum(parse(a)), lum(parse(b))]; return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
const WHITE: Rgb = [255, 255, 255], BLACK: Rgb = [13, 17, 25];
/** The colour itself, or the nearest shade of it that reads at 4.5:1 on every one of the backgrounds. */
export function readable(c: string, on: string[], toward: Rgb): string { for (let t = 0; t <= 1; t += 0.04) { const x = hex(mix(parse(c), toward, t)); if (on.every((o) => contrast(x, o) >= 4.6)) return x; } return hex(toward); }
const over = (c: string) => (contrast(c, "#ffffff") >= 4.5 ? "#ffffff" : hex(BLACK));
const LATIN: Record<string, string> = { plex: '"IBM Plex Sans", "IBM Plex Sans Devanagari"', inter: '"Inter Variable", "Noto Sans Devanagari Variable"', noto: '"Noto Sans Devanagari Variable", "Inter Variable"', system: 'system-ui, -apple-system, "Segoe UI", "IBM Plex Sans Devanagari"' };
export const fontStack = (k: string) => `${LATIN[k] ?? LATIN.plex ?? ""}, system-ui, sans-serif`;
export const MONO = '"IBM Plex Mono", "IBM Plex Sans Devanagari", ui-monospace, "SF Mono", Menlo, monospace';

export const complete = (raw: Partial<Tokens> | null | undefined): Tokens => {
  const t = { ...DEFAULT, ...raw }, ok = (v: string, d: string) => (/^#[0-9a-f]{6}$/i.test(v) ? v : d);
  return { ...t, primary: ok(t.primary, DEFAULT.primary), accent: ok(t.accent, DEFAULT.accent), radius: Math.min(16, Math.max(0, Number(t.radius) || 0)), fontSize: Math.min(16, Math.max(13, Number(t.fontSize) || 14)) };
};
export type Brand = { primary: string; onPrimary: string; primarySoft: string; primaryText: string; accent: string; onAccent: string; accentText: string; side: string; sideInk: string; sideMuted: string; sideActive: string; sideLine: string };
export function brand(t: Tokens, dark: boolean, high = false): Brand {
  const p = palette(dark, high), surfaces = [p.bg, p.surface, p.surface2]; let primary = t.primary;
  const soft = hex(mix(parse(primary), dark ? parse(p.surface) : WHITE, dark ? 0.72 : 0.9)), text = readable(primary, [...surfaces, soft], dark ? WHITE : BLACK);
  // A dark brand colour would disappear on a dark page, so buttons use a lifted shade there.
  if (dark && contrast(primary, p.surface) < 3) primary = readable(primary, [p.surface], WHITE);
  const deep = hex(mix(parse(t.primary), BLACK, dark ? 0.72 : 0.5));
  const side = t.sidebar === "brand" ? { side: deep, sideInk: "#ffffff", sideMuted: readable(hex(mix(parse(deep), WHITE, 0.6)), [deep, hex(mix(parse(deep), WHITE, 0.16))], WHITE), sideActive: hex(mix(parse(deep), WHITE, 0.16)), sideLine: hex(mix(parse(deep), WHITE, 0.18)) }
    : t.sidebar === "dark" || dark ? { side: dark ? "#0c0f13" : "#1c2128", sideInk: "#f4f3ee", sideMuted: "#b3b7bd", sideActive: "#2e353f", sideLine: "#2f3640" }
    : { side: p.surface2, sideInk: p.text, sideMuted: p.muted, sideActive: p.surface, sideLine: p.border };
  return { primary, onPrimary: over(primary), primarySoft: soft, primaryText: text, accent: t.accent, onAccent: over(t.accent), accentText: readable(t.accent, surfaces, dark ? WHITE : BLACK), ...side };
}

const kebab = (s: string) => s.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`).replace(/(\D)(\d)$/, "$1-$2");
/** The same colours as CSS variables, for everything that is not an Ant Design component. */
export function colorVars(t: Tokens, dark: boolean, high: boolean): Record<string, string> {
  const out: Record<string, string> = {}, mode = dark ? "dark" : "light";
  for (const [k, v] of [...Object.entries(palette(dark, high)), ...Object.entries(brand(t, dark, high))]) out[`--${kebab(k)}`] = v;
  CHART[mode].forEach((c, i) => { out[`--chart-${i + 1}`] = c; });
  for (const l of LEGS) out[`--leg-${l}`] = LEG_COLOR[l][mode];
  return out;
}
/** Head styles for every mode, so that the first paint is right before any script runs. */
export function themeCss(raw: Partial<Tokens> | null | undefined): string {
  const t = complete(raw), block = (sel: string, v: Record<string, string>) => `${sel}{${Object.entries(v).map(([k, x]) => `${k}:${x}`).join(";")}}`;
  const dens = (k: keyof typeof DENSITY) => ({ "--row": `${DENSITY[k].row}px`, "--cell-pad": `${DENSITY[k].pad}px`, "--control": `${DENSITY[k].control}px` });
  return block(":root", { "color-scheme": "light", ...colorVars(t, false, false), "--radius": `${t.radius}px`, "--font-body": fontStack(t.font), "--font-mono": MONO, "--font-base": `${t.fontSize}px`, ...dens(asDensity(t.density)) })
    + block('[data-contrast="high"]', colorVars(t, false, true)) + block('[data-mode="dark"]', { "color-scheme": "dark", ...colorVars(t, true, false) }) + block('[data-mode="dark"][data-contrast="high"]', colorVars(t, true, true))
    + (["comfortable", "standard", "compact"] as const).map((d) => block(`[data-density="${d}"]`, dens(d))).join("");
}
