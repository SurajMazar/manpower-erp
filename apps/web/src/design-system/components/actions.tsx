"use client";
import { Button as AntButton, Dropdown, Tooltip, type ButtonProps as AntProps, type MenuProps } from "antd";
import Link from "next/link";
import { useRouter } from "next/navigation";
import type { AnchorHTMLAttributes, MouseEvent, ReactNode, Ref } from "react";
import { MoreHorizontal } from "../icons";

/** One primary action per view. Plain for the rest, quiet inside dense areas, danger only where something is lost. */
export type ButtonLook = "primary" | "plain" | "quiet" | "danger";
const LOOK: Record<ButtonLook, AntProps> = { primary: { type: "primary" }, plain: {}, quiet: { type: "text" }, danger: { type: "primary", danger: true } };
export type ButtonProps = Omit<AntProps, "type" | "htmlType" | "danger" | "variant" | "color"> & { look?: ButtonLook; small?: boolean; busy?: boolean; type?: "button" | "submit" | "reset"; ref?: Ref<HTMLButtonElement | HTMLAnchorElement> };
export const Button = ({ look = "plain", small, busy, type = "button", ...p }: ButtonProps) => <AntButton {...LOOK[look]} {...p} htmlType={type} size={small ? "small" : "medium"} loading={busy ?? false} />;

const plainClick = (e: MouseEvent) => e.button === 0 && !e.metaKey && !e.ctrlKey && !e.shiftKey && !e.altKey;
/** Looks like a button, is a real link: it can be opened in a new tab. */
export function LinkButton({ look = "plain", small, href, children, ...p }: Omit<AnchorHTMLAttributes<HTMLAnchorElement>, "type" | "color"> & { look?: ButtonLook; small?: boolean; href: string; icon?: ReactNode }) {
  const router = useRouter();
  return <AntButton {...LOOK[look]} {...(p as AntProps)} href={href} size={small ? "small" : "medium"} onClick={(e) => { if (href.startsWith("/") && plainClick(e)) { e.preventDefault(); router.push(href); } }}>{children}</AntButton>;
}
export const Hint = ({ text, children }: { text: ReactNode; children: ReactNode }) => <Tooltip title={text} mouseEnterDelay={0.35}>{children}</Tooltip>;
export const IconButton = ({ label, children, look = "quiet", ...p }: ButtonProps & { label: string }) => <Hint text={label}><Button look={look} aria-label={label} icon={children} {...p} /></Hint>;

export type MenuItem = { label: ReactNode; onSelect?: () => void; href?: string; danger?: boolean; icon?: ReactNode; hint?: ReactNode } | "line";
export function Menu({ items, trigger, label = "More actions" }: { items: MenuItem[]; trigger?: ReactNode; label?: string }) {
  const list: NonNullable<MenuProps["items"]> = items.map((i, n) => (i === "line" ? { type: "divider", key: n } : { key: n, danger: i.danger ?? false, icon: i.icon, extra: i.hint, label: i.href ? <Link href={i.href}>{i.label}</Link> : i.label, ...(i.onSelect ? { onClick: () => i.onSelect?.() } : {}) }));
  return <Dropdown trigger={["click"]} placement="bottomRight" autoFocus menu={{ items: list }} styles={{ root: { minWidth: 210 } }} classNames={{ root: "max-h-[75vh]" }}>{trigger ?? <Button aria-label={label} icon={<MoreHorizontal />} />}</Dropdown>;
}
