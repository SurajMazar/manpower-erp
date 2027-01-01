"use client";
import { DatePicker } from "antd";
import generatePicker from "antd/es/date-picker/generatePicker";
import dayjs, { type Dayjs } from "dayjs";
import customParse from "dayjs/plugin/customParseFormat";
import { useMemo } from "react";
import { otherCalendar, toLocalInput, type View } from "@/lib/format";
import { useField } from "./form";
import { adOf, fromAd, nepali, type Bs } from "./nepali-calendar";

dayjs.extend(customParse);
const NepaliPicker = generatePicker<Bs>(nepali), DAY = "YYYY-MM-DD", MOMENT = "YYYY-MM-DD HH:mm";
const Which = ({ bs }: { bs: boolean }) => <span className="num text-[10px] font-semibold tracking-wide text-muted">{bs ? "BS" : "AD"}</span>;
type Props = { value: string; onChange: (v: string) => void; view: View; disabled?: boolean; min?: string; max?: string; "aria-label"?: string; bare?: boolean };
/** A typed date counts as soon as it is complete. Waiting until the field is left would lose it for someone who goes straight to the button. */
const live = <T,>(send: (v: T) => void) => ({ onCalendarChange: (v: T | T[] | null) => { if (v && !Array.isArray(v)) send(v); } });
/** A day. It is always stored as an AD date; the person picks it in the calendar they work with and sees the other one below. */
export function DateField({ value, onChange, view, disabled, min, max, bare, ...p }: Props) {
  const f = useField(), bs = view.calendar === "bs", note = value ? otherCalendar(value, view) : "", common = { ...f, ...p, disabled: disabled ?? false, className: "w-full", format: DAY, prefix: <Which bs={bs} />, placeholder: "YYYY-MM-DD", preserveInvalidOnBlur: true };
  const typed = (d: string) => { if (d !== value && (!min || d >= min) && (!max || d <= max)) onChange(d); };
  return <div>{bs ? <NepaliPicker {...common} {...live<Bs>((v) => typed(adOf(v)))} value={value ? fromAd(value) : null} onChange={(v) => onChange(v ? adOf(v) : "")} {...(min ? { minDate: fromAd(min) ?? undefined } : {})} {...(max ? { maxDate: fromAd(max) ?? undefined } : {})} /> : <DatePicker {...common} {...live<Dayjs>((v) => typed(v.format(DAY)))} value={value ? dayjs(value, DAY) : null} onChange={(v: Dayjs | null) => onChange(v ? v.format(DAY) : "")} {...(min ? { minDate: dayjs(min, DAY) } : {})} {...(max ? { maxDate: dayjs(max, DAY) } : {})} />}{!bare && note && note !== " BS" && <p className="num mt-1 text-xs text-muted">{note}</p>}</div>;
}
/** A day and a time in Nepal, whatever the clock of this computer says. */
export function DateTimeField({ value, onChange, view, disabled, ...p }: Omit<Props, "min" | "max" | "bare">) {
  const f = useField(), bs = view.calendar === "bs", local = value ? (/[Z+]/.test(value.slice(10)) ? toLocalInput(value) : value).replace("T", " ") : "", send = (day: string, clock: string) => onChange(new Date(`${day}T${clock}:00+05:45`).toISOString());
  const common = { ...f, ...p, disabled: disabled ?? false, className: "w-full", format: MOMENT, showTime: { format: "HH:mm", minuteStep: 5 as const }, prefix: <Which bs={bs} />, needConfirm: false };
  const at = useMemo(() => { const [h = 0, m = 0] = local.slice(11).split(":").map(Number); return fromAd(local.slice(0, 10), h * 3600 + m * 60); }, [local]);
  return bs ? <NepaliPicker {...common} {...live<Bs>((v) => send(adOf(v), nepali.locale.format("en", v, "HH:mm")))} value={at} onChange={(v) => { if (v) send(adOf(v), nepali.locale.format("en", v, "HH:mm")); else onChange(""); }} /> : <DatePicker {...common} {...live<Dayjs>((v) => send(v.format(DAY), v.format("HH:mm")))} value={local ? dayjs(local, MOMENT) : null} onChange={(v: Dayjs | null) => { if (v) send(v.format(DAY), v.format("HH:mm")); else onChange(""); }} />;
}
/** From and to, in one control. */
export function DateRangeField({ from, to, onChange, view, ...p }: { from: string; to: string; onChange: (from: string, to: string) => void; view: View; "aria-label"?: string }) {
  const f = useField(), bs = view.calendar === "bs", common = { ...p, id: { start: f.id ?? "range-from", end: `${f.id ?? "range"}-to` }, className: "w-full", format: DAY, prefix: <Which bs={bs} />, allowEmpty: [true, true] as [boolean, boolean] };
  return bs ? <NepaliPicker.RangePicker {...common} value={[fromAd(from), fromAd(to)]} onChange={(v) => onChange(v?.[0] ? adOf(v[0]) : "", v?.[1] ? adOf(v[1]) : "")} /> : <DatePicker.RangePicker {...common} value={[from ? dayjs(from, DAY) : null, to ? dayjs(to, DAY) : null]} onChange={(v) => onChange(v?.[0]?.format(DAY) ?? "", v?.[1]?.format(DAY) ?? "")} />;
}
