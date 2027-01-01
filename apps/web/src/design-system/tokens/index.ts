/**
 * Every fixed value of the interface. Colours that depend on the brand are derived from these in theme/theme.ts.
 * "Ink and paper": the calm of a well-kept register, with the ink blue, stamp red and marigold of an office desk.
 */
export type Palette = {
  bg: string; surface: string; surface2: string; border: string; borderStrong: string; text: string; muted: string;
  ok: string; okSoft: string; warn: string; warnSoft: string; danger: string; dangerSoft: string; info: string; infoSoft: string;
  stamp: string; shadow: string;
};
export const LIGHT: Palette = {
  bg: "#f5f4ef", surface: "#ffffff", surface2: "#f0efe8", border: "#dfddd3", borderStrong: "#85847b", text: "#191c22", muted: "#5b5e64",
  ok: "#14694a", okSoft: "#dcefe5", warn: "#865300", warnSoft: "#fbeac4", danger: "#b0301c", dangerSoft: "#fbe3dd", info: "#1d568f", infoSoft: "#dfeaf6",
  stamp: "#c03a22", shadow: "0 10px 32px rgb(25 28 34 / 0.16)",
};
export const DARK: Palette = {
  bg: "#111419", surface: "#191d24", surface2: "#232831", border: "#323842", borderStrong: "#7e8591", text: "#e9e8e3", muted: "#a9acb2",
  ok: "#79cfa8", okSoft: "#17362b", warn: "#efbf62", warnSoft: "#3b2e12", danger: "#ff9c88", dangerSoft: "#472118", info: "#90c1f0", infoSoft: "#1b3149",
  stamp: "#ff8a70", shadow: "0 12px 36px rgb(0 0 0 / 0.55)",
};
export const LIGHT_HIGH: Palette = { ...LIGHT, bg: "#ffffff", surface2: "#f1f1f1", border: "#5d6066", borderStrong: "#23262b", text: "#000000", muted: "#2e3136" };
export const DARK_HIGH: Palette = { ...DARK, bg: "#000000", surface: "#0a0c10", border: "#969ba4", borderStrong: "#e9e8e3", text: "#ffffff", muted: "#d8dade" };
export const palette = (dark: boolean, high: boolean): Palette => (dark ? (high ? DARK_HIGH : DARK) : high ? LIGHT_HIGH : LIGHT);

/** The five legs of every placement. The same colour means the same leg on every screen. */
export const LEGS = ["register", "select", "medical", "visa", "travel"] as const;
export type Leg = (typeof LEGS)[number];
export const LEG_COLOR: Record<Leg, { light: string; dark: string }> = {
  register: { light: "#4b5563", dark: "#a5adb8" }, select: { light: "#1d568f", dark: "#7fb4ea" }, medical: { light: "#8a4b9c", dark: "#cf9be0" },
  visa: { light: "#9a5b00", dark: "#e9b04a" }, travel: { light: "#0f6f5c", dark: "#62c9b0" },
};
/** Two series at most. Checked for colour-blind readers on both surfaces. */
export const CHART = { light: ["#2b62b0", "#c2600c"], dark: ["#5590dc", "#d2752a"] };

export const SPACE = [4, 8, 12, 16, 20, 24, 32, 40, 48] as const;
export const FONT_SIZE = { xs: 12, sm: 13, base: 14, lg: 16, xl: 20, "2xl": 26, "3xl": 34 } as const;
export const MOTION = { fast: "0.12s", mid: "0.18s", slow: "0.26s", ease: "cubic-bezier(0.2, 0.7, 0.2, 1)" } as const;
/** Row height and cell padding of tables. */
export const DENSITY = { comfortable: { row: 46, pad: 11, control: 36 }, standard: { row: 40, pad: 8, control: 34 }, compact: { row: 32, pad: 4, control: 30 } } as const;
export type Density = keyof typeof DENSITY;
export const asDensity = (v: unknown): Density => (v === "compact" || v === "standard" ? v : "comfortable");
export const LAYER = { header: 30, drawer: 1000, popup: 1050, skip: 1200 } as const;
export const NAV = { rail: 68, panel: 216, header: 52 } as const;
