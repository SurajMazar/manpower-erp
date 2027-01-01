import type { ReactNode } from "react";
import { Shell } from "@/features/shell/shell";
import { LookSync } from "@/components/look";
import { Session } from "@/lib/session";
import { site } from "@/lib/site";
export const metadata = { robots: { index: false } };
export default async function StaffLayout({ children }: { children: ReactNode }) { const s = await site(); return <Session kind="staff"><LookSync /><Shell logo={!!s?.branding.logo}>{children}</Shell></Session>; }
