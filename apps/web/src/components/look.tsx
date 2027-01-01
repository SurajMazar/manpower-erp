"use client";
import { useEffect } from "react";
import { useLook } from "@/design-system/theme/provider";
import { useMe } from "@/lib/session";
/** Brings the display choices saved with the account to this device. */
export function LookSync() {
  const { me } = useMe(), { setLook } = useLook(), { mode, contrast, density } = me.prefs;
  useEffect(() => { setLook({ ...(mode ? { mode } : {}), ...(contrast ? { contrast } : {}), ...(density ? { density } : {}) }); document.documentElement.lang = me.locale; document.cookie = `lang=${me.locale}; path=/; max-age=31536000; samesite=lax`; }, [mode, contrast, density, me.locale, setLook]);
  return null;
}
