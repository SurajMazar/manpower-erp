import type { Lang } from "./format";
/** The browser and Node know every country name in both languages. */
export const country = (code: string, lang: Lang) => { try { return new Intl.DisplayNames([lang === "ne" ? "ne" : "en"], { type: "region" }).of(code) ?? code; } catch { return code; } };
