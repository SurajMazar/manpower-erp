import type { ReactNode } from "react";
import { LookSync } from "@/components/look";
import { PortalShell } from "@/features/portal/shell";
import { Session } from "@/lib/session";
export const metadata = { title: "Your account", robots: { index: false } };
export default function PortalLayout({ children }: { children: ReactNode }) { return <Session kind="candidate"><LookSync /><PortalShell>{children}</PortalShell></Session>; }
