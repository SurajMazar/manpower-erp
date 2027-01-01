"use client";
import IconContext from "@ant-design/icons/es/components/Context";
import { AntdRegistry } from "@ant-design/nextjs-registry";
import { Provider as MotionProvider } from "@rc-component/motion";
import { App, ConfigProvider } from "antd";
import enUS from "antd/locale/en_US";
import neNP from "antd/locale/ne_NP";
import { createContext, startTransition, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { asDensity } from "../tokens";
import { antdTheme } from "./antd";
import { isDark, writeLook, type Look } from "./appearance";
import { complete, type Tokens } from "./theme";
import { Messenger } from "../components/messages";

type Value = { look: Look; setLook: (l: Partial<Omit<Look, "was">>) => void; tokens: Tokens; dark: boolean };
/** The icons bring their own style sheet. In this layer it cannot outrank a colour that a page gives an icon. */
const ICONS = { layer: "antd" };
const Ctx = createContext<Value | null>(null);
export function useLook() { const c = useContext(Ctx); if (!c) throw new Error("used outside the design system"); return c; }

/** The single Ant Design configuration of the whole app. Order of precedence: the person, then the published theme, then the defaults. */
export function DesignSystem({ children, theme, initial, lang }: { children: ReactNode; theme: Partial<Tokens> | null | undefined; initial: Look; lang: "en" | "ne" }) {
  const tokens = useMemo(() => complete(theme), [theme]), [look, set] = useState(initial), dark = isDark(look), high = look.contrast === "high", density = look.density ?? asDensity(tokens.density);
  const setLook = useCallback((n: Partial<Omit<Look, "was">>) => set((o) => { const x = { ...o, ...n }; return x.mode === o.mode && x.contrast === o.contrast && x.density === o.density ? o : x; }), []);
  useEffect(() => { const mq = matchMedia("(prefers-color-scheme: dark)"), sync = () => startTransition(() => set((o) => { const was = mq.matches ? "dark" : "light"; return o.was === was ? o : { ...o, was }; })); sync(); mq.addEventListener("change", sync); return () => mq.removeEventListener("change", sync); }, []);
  useEffect(() => { const d = document.documentElement.dataset; d.mode = dark ? "dark" : "light"; d.contrast = look.contrast; d.density = density; writeLook(look); }, [dark, density, look]);
  // Not through the `motion` token: Ant Design then wraps the app in one more layer, and React builds every page again, without what was typed.
  // As a transition, because an urgent change does the same to forms that React has not taken over yet.
  const [still, setStill] = useState(false);
  useEffect(() => { const mq = matchMedia("(prefers-reduced-motion: reduce)"), sync = () => startTransition(() => setStill(mq.matches)); sync(); mq.addEventListener("change", sync); return () => mq.removeEventListener("change", sync); }, []);
  const config = useMemo(() => antdTheme(tokens, { dark, high, density, still }), [tokens, dark, high, density, still]), value = useMemo(() => ({ look, setLook, tokens, dark }), [look, setLook, tokens, dark]);
  return <AntdRegistry layer><IconContext.Provider value={ICONS}><ConfigProvider theme={config} locale={lang === "ne" ? neNP : enUS} button={{ autoInsertSpace: false }} form={{ colon: false }} wave={{ disabled: true }}><MotionProvider motion={!still}><App message={{ maxCount: 4 }} component={false}><Ctx.Provider value={value}>{children}<Messenger /></Ctx.Provider></App></MotionProvider></ConfigProvider></IconContext.Provider></AntdRegistry>;
}
