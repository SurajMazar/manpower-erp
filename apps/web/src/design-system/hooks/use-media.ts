"use client";
import { useCallback, useSyncExternalStore } from "react";
export function useMedia(q: string): boolean {
  const sub = useCallback((f: () => void) => { const m = matchMedia(q); m.addEventListener("change", f); return () => m.removeEventListener("change", f); }, [q]);
  return useSyncExternalStore(sub, () => matchMedia(q).matches, () => false);
}
export const usePhone = () => useMedia("(max-width: 767px)");
