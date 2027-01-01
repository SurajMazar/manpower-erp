import { cn } from "../utils/cn";
type Props = { used: number; of: number; label: string; unit?: string; /** Reaching the end is the aim, for example lines matched. Otherwise it is a limit and the bar turns red. */ goal?: boolean; figures?: boolean };
/** Used against allowed, or done against planned. */
export function Meter({ used, of, label, unit, goal, figures = true }: Props) {
  const left = Math.max(0, of - used), full = of > 0 && left === 0, over = full && !goal;
  return <div role="meter" aria-label={label} aria-valuenow={used} aria-valuemin={0} aria-valuemax={of} className="min-w-24">{figures && <div className="flex justify-between gap-2 text-sm"><span><span className="num font-medium">{used}</span><span className="text-muted"> of {of}{unit ? ` ${unit}` : ""}</span></span><span className={cn("text-xs leading-5", over ? "font-medium text-danger" : "text-muted")}>{full ? (goal ? "complete" : "full") : `${left} left`}</span></div>}<div aria-hidden className={cn("h-[5px] bg-line", figures && "mt-1")}><div className={cn("anim-draw h-full", over ? "bg-danger" : "bg-accent")} style={{ width: `${Math.min(100, of ? (used / of) * 100 : 0)}%` }} /></div></div>;
}
