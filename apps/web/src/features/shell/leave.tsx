"use client";
import { useRouter } from "next/navigation";
import { useEffect } from "react";
import { confirm } from "@/design-system";
import { unsaved } from "@/design-system/components/form";

/** Asks before a link leaves a page with entries that are not saved. Closing the tab is covered by the browser's own question. */
export function LeaveGuard() {
  const router = useRouter();
  useEffect(() => {
    const ask = (e: MouseEvent) => {
      if (!unsaved.size || e.defaultPrevented || e.button || e.metaKey || e.ctrlKey || e.shiftKey) return;
      const a = (e.target as Element).closest?.("a[href]"); if (!(a instanceof HTMLAnchorElement) || a.target === "_blank" || a.hasAttribute("download")) return;
      const to = new URL(a.href); if (to.origin !== location.origin || (to.pathname === location.pathname && to.hash)) return;
      e.preventDefault(); e.stopPropagation();
      confirm({ title: "Leave without saving?", text: "What you entered on this page is not saved yet.", action: "Leave the page", danger: true, run: async () => { unsaved.clear(); router.push(to.pathname + to.search + to.hash); } });
    };
    addEventListener("click", ask, true); return () => removeEventListener("click", ask, true);
  }, [router]);
  return null;
}
