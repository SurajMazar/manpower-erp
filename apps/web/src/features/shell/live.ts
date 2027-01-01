"use client";
import { useQueryClient } from "@tanstack/react-query";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import { str, type Rec } from "@/lib/api";
import { useMe } from "@/lib/session";
import { playSound, showDesktop } from "@/lib/sound";

/** Listens for live events. Every notification is shown and sounded once per browser, even with several tabs open. */
export function useLive(): "on" | "off" | "wait" {
  const qc = useQueryClient(), { me } = useMe(), prefs = me.prefs, router = useRouter(), latest = useRef(prefs), [state, setState] = useState<"on" | "off" | "wait">("wait");
  useEffect(() => { latest.current = prefs; }, [prefs]);
  useEffect(() => {
    const es = new EventSource("/api/v1/events"); let timer: ReturnType<typeof setTimeout> | undefined;
    const soon = () => { clearTimeout(timer); timer = setTimeout(() => void qc.invalidateQueries(), 700); };
    const note = (ev: MessageEvent<string>) => {
      soon(); const d = JSON.parse(ev.data) as Rec, id = str(d.id) || ev.lastEventId;
      void navigator.locks?.request(`erp-note-${id}`, { ifAvailable: true }, async (l) => { if (!l) return; const p = latest.current, cat = p.notifications?.[str(d.category)]; if (p.sound !== false && cat?.sound !== false) playSound(Number(p.volume ?? 60)); if (p.desktop) showDesktop(str(d.title), str(d.link), (to) => router.push(to)); await new Promise((r) => setTimeout(r, 4000)); });
    };
    es.onopen = () => setState("on"); es.onerror = () => setState("off");
    es.addEventListener("notification", note as EventListener); es.addEventListener("changed", soon); es.onmessage = soon;
    return () => { es.close(); clearTimeout(timer); };
  }, [qc, router]);
  return state;
}
