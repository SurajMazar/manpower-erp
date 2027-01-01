import "server-only";
import { cookies } from "next/headers";
import type { Lang } from "./format";
export type T = (en: string, ne: string) => string;
/** Visitors choose the language themselves; it is kept in a cookie that holds nothing else. */
export async function lang(): Promise<{ lang: Lang; t: T; pick: (en: string | null | undefined, ne: string | null | undefined) => string }> {
  const l: Lang = (await cookies()).get("lang")?.value === "ne" ? "ne" : "en";
  return { lang: l, t: (en, ne) => (l === "ne" ? ne : en), pick: (en, ne) => (l === "ne" && ne ? ne : (en ?? "")) };
}
