"use client";
import { useEffect } from "react";
import { useMe } from "@/lib/session";
/** Applies the person's own display choices and keeps a copy for the next first paint. Holds no personal data. */
export function LookSync() {
  const { me } = useMe(), { mode = "light", contrast = "normal", density } = me.prefs;
  useEffect(() => {
    const d = document.documentElement, mq = matchMedia("(prefers-color-scheme: dark)");
    const apply = () => { d.dataset.mode = mode === "dark" || (mode === "system" && mq.matches) ? "dark" : "light"; d.dataset.contrast = contrast; if (density) d.dataset.density = density; d.lang = me.locale; };
    apply(); localStorage.setItem("erp-look", JSON.stringify({ mode, contrast, ...(density ? { density } : {}) })); mq.addEventListener("change", apply); return () => mq.removeEventListener("change", apply);
  }, [mode, contrast, density, me.locale]);
  return null;
}
