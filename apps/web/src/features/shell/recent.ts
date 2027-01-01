"use client";
import { useEffect } from "react";
import { usePathname } from "next/navigation";
import { create } from "zustand";

/** The records opened in this tab, newest first. They stay in this tab only and go away with it, or on sign-out. */
export type Recent = { href: string; label: string; kind: string };
const KEY = "recent", read = (): Recent[] => { try { return JSON.parse(sessionStorage.getItem(KEY) ?? "[]") as Recent[]; } catch { return []; } };
export const useRecent = create<{ items: Recent[]; here: Recent | null; load: () => void; visit: (r: Recent) => void; leave: () => void }>((set, get) => ({
  items: [], here: null, load: () => set({ items: read() }), leave: () => set({ here: null }),
  visit: (r) => { const items = [r, ...get().items.filter((x) => x.href !== r.href)].slice(0, 8); try { sessionStorage.setItem(KEY, JSON.stringify(items)); } catch { /* private windows may refuse */ } set({ items, here: r }); },
}));
export const forget = () => { try { sessionStorage.removeItem(KEY); } catch { /* nothing to remove */ } };
/** A record page calls this once it knows the name of its record. It fills the trail in the header and the list of recent records. */
export function useVisit(label: string | undefined, kind: string) {
  const path = usePathname(), { visit, leave } = useRecent();
  useEffect(() => { if (label) visit({ href: path, label, kind }); return leave; }, [label, kind, path, visit, leave]);
}
