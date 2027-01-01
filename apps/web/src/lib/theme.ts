/** Turns the few values an administrator chooses into every colour the interface needs, and keeps text readable whatever they choose. */
export type Tokens = { primary: string; accent: string; radius: number; density: string; font: string; sidebar: string };
export const DEFAULT: Tokens = { primary: "#1f5fa8", accent: "#0f766e", radius: 8, density: "comfortable", font: "inter", sidebar: "light" };

type Rgb = [number, number, number];
const parse = (h: string): Rgb => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) as Rgb;
const hex = (c: Rgb) => `#${c.map((x) => Math.round(x).toString(16).padStart(2, "0")).join("")}`;
const mix = (a: Rgb, b: Rgb, t: number): Rgb => a.map((x, i) => x + ((b[i] ?? 0) - x) * t) as Rgb;
const lum = (c: Rgb) => { const [r, g, b] = c.map((x) => { const v = x / 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }) as Rgb; return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
export const contrast = (a: string, b: string) => { const [x, y] = [lum(parse(a)), lum(parse(b))]; return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
const WHITE: Rgb = [255, 255, 255], BLACK: Rgb = [12, 18, 26];
/** The colour itself, or the nearest shade of it that reads at 4.5:1 on every one of the backgrounds. */
export function readable(c: string, on: string[], toward: Rgb): string { for (let t = 0; t <= 1; t += 0.04) { const x = hex(mix(parse(c), toward, t)); if (on.every((o) => contrast(x, o) >= 4.6)) return x; } return hex(toward); }
const over = (c: string) => (contrast(c, "#ffffff") >= 4.5 ? "#ffffff" : hex(BLACK));
const FONTS: Record<string, string> = { inter: '"Inter Variable", "Noto Sans Devanagari Variable", system-ui, sans-serif', noto: '"Noto Sans Devanagari Variable", "Inter Variable", system-ui, sans-serif', system: 'system-ui, -apple-system, "Segoe UI", "Noto Sans Devanagari Variable", sans-serif' };

export function themeVars(t: Tokens, dark: boolean): Record<string, string> {
  const ok = (v: string, d: string) => (/^#[0-9a-f]{6}$/i.test(v) ? v : d);
  let primary = ok(t.primary, DEFAULT.primary); const accent = ok(t.accent, DEFAULT.accent);
  const surfaces = dark ? ["#10161d", "#18202a", "#222c38"] : ["#ffffff", "#f4f6f8", "#eef1f5"];
  const soft = hex(mix(parse(primary), dark ? parse("#18202a") : WHITE, dark ? 0.72 : 0.88));
  const text = readable(primary, [...surfaces, soft], dark ? WHITE : BLACK);
  // A dark brand colour would disappear on a dark page, so buttons use a lifted shade there.
  if (dark && contrast(primary, "#18202a") < 3) primary = readable(primary, ["#18202a"], WHITE);
  const deep = hex(mix(parse(ok(t.primary, DEFAULT.primary)), BLACK, 0.45));
  const side = t.sidebar === "brand" ? { side: deep, "side-ink": "#ffffff", "side-muted": readable(hex(mix(parse(deep), WHITE, 0.6)), [deep], WHITE), "side-active": hex(mix(parse(deep), WHITE, 0.16)), "side-line": hex(mix(parse(deep), WHITE, 0.18)) }
    : t.sidebar === "dark" || dark ? { side: dark ? "#131a22" : "#1a232e", "side-ink": "#f2f5f8", "side-muted": "#aab6c3", "side-active": "#2c3947", "side-line": "#2c3744" }
    : { side: "#ffffff", "side-ink": "#17202b", "side-muted": "#546273", "side-active": soft, "side-line": "#d9dfe6" };
  const vars: Record<string, string> = { primary, "on-primary": over(primary), "primary-soft": soft, "primary-text": text, accent, "on-accent": over(accent), "accent-text": readable(accent, surfaces, dark ? WHITE : BLACK), ...side };
  return Object.fromEntries(Object.entries(vars).map(([k, v]) => [`--${k}`, v]));
}
export function themeCss(raw: Partial<Tokens> | null | undefined): string {
  const t = { ...DEFAULT, ...raw };
  const block = (sel: string, v: Record<string, string>) => `${sel}{${Object.entries(v).map(([k, x]) => `${k}:${x}`).join(";")}}`;
  const radius = Math.min(16, Math.max(0, Number(t.radius) || 0));
  return block(":root", { ...themeVars(t, false), "--radius": `${radius}px`, "--font-body": FONTS[t.font] ?? FONTS.inter ?? "" }) + block('[data-mode="dark"]', themeVars(t, true));
}
