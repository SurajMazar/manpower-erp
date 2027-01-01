"use client";
import { Checkbox, Form as AntForm, Input as AntInput, Select as AntSelect, Switch as AntSwitch, type CheckboxProps, type InputProps as AntInputProps, type InputRef } from "antd";
import type { TextAreaProps } from "antd/es/input";
import { createContext, useContext, useEffect, useId, useLayoutEffect, useRef, type ChangeEvent, type ReactNode, type Ref } from "react";
import { Search } from "../icons";
import { cn } from "../utils/cn";

/** Values live in `useForm` (lib/session), because the server owns the rules and its errors have to land at their fields. */
export const Form = ({ onSubmit, children, className, id, label }: { onSubmit: () => void; children: ReactNode; className?: string; id?: string; label?: string }) => <AntForm layout="vertical" {...(id ? { id } : {})} {...(label ? { "aria-label": label } : {})} className={cn("grid gap-4", className)} onFinish={onSubmit} component="form">{children}</AntForm>;

const FieldCtx = createContext<{ id: string; describedBy?: string; invalid: boolean; required: boolean } | null>(null);
export const useField = () => { const c = useContext(FieldCtx); return c ? { id: c.id, "aria-describedby": c.describedBy, "aria-invalid": c.invalid || undefined, "aria-required": c.required || undefined } : {}; };
export function Field({ label, error, help, required, children, className }: { label: ReactNode; error?: string | undefined; help?: ReactNode; required?: boolean; children: ReactNode; className?: string }) {
  const id = useId(), note = error || help ? `${id}-note` : undefined;
  return <AntForm.Item layout="vertical" label={label} htmlFor={id} required={required ?? false} className={cn("min-w-0", className)} validateStatus={error ? "error" : ""} help={note ? <span id={note} role={error ? "alert" : undefined} className="text-xs">{error || help}</span> : undefined}><FieldCtx.Provider value={{ id, invalid: !!error, required: !!required, ...(note ? { describedBy: note } : {}) }}>{children}</FieldCtx.Provider></AntForm.Item>;
}
/** A titled group of fields inside a longer form. */
export const FormSection = ({ title, hint, children, wide }: { title: ReactNode; hint?: ReactNode; children: ReactNode; wide?: boolean }) => <fieldset className={cn("grid min-w-0 gap-x-5 gap-y-4 border-t pt-4", wide ? "" : "sm:grid-cols-2")}><legend className="contents"><span className="col-span-full block"><span className="block font-semibold">{title}</span>{hint && <span className="block text-sm text-muted">{hint}</span>}</span></legend>{children}</fieldset>;

/**
 * Text that was typed, or filled in by a password manager, before the scripts arrived is only in the page and not yet known to the form.
 * Without this, the first redraw would wipe it.
 */
function useEarly(id: string, value: unknown, tell: (el: HTMLInputElement & HTMLTextAreaElement) => void) {
  const first = useRef({ value, tell });
  useLayoutEffect(() => {
    const el = document.getElementById(id) as (HTMLInputElement & HTMLTextAreaElement) | null, was = first.current;
    if (el && typeof was.value === "string" && el.value && el.value !== was.value) was.tell(el);
  }, [id]);
}
export const Input = ({ type, ...p }: AntInputProps & { ref?: Ref<InputRef> }) => {
  const f = useField(), own = useId(), id = p.id ?? f.id ?? own;
  useEarly(id, p.value, (el) => p.onChange?.({ target: el, currentTarget: el } as unknown as ChangeEvent<HTMLInputElement>));
  return type === "password" ? <AntInput.Password {...f} {...p} id={id} /> : <AntInput {...f} {...(type ? { type } : {})} {...(type === "search" ? { prefix: <Search className="text-muted" />, allowClear: true } : {})} {...p} id={id} />;
};
export const Textarea = (p: TextAreaProps) => {
  const f = useField(), own = useId(), id = p.id ?? f.id ?? own;
  useEarly(id, p.value, (el) => p.onChange?.({ target: el, currentTarget: el } as unknown as ChangeEvent<HTMLTextAreaElement>));
  return <AntInput.TextArea autoSize={{ minRows: p.rows ?? 3, maxRows: 14 }} {...f} {...p} id={id} />;
};

export type Option = { value: string; label: string };
type SelectProps = { value: string | undefined; onChange: (v: string) => void; options: readonly Option[]; empty?: string; className?: string; disabled?: boolean; "aria-label"?: string; id?: string };
/** One choice from a fixed list. `empty` names what "nothing chosen" means, such as "Any status". */
export function Select({ value, onChange, options, empty, className, disabled, ...p }: SelectProps) {
  return <AntSelect {...useField()} {...p} className={cn("w-full", className)} value={value || undefined} onChange={(v: string | undefined) => onChange(v ?? "")} options={options as Option[]} placeholder={empty ?? "Choose…"} allowClear={empty !== undefined} disabled={disabled ?? false} popupMatchSelectWidth={false} {...(options.length > 8 ? { showSearch: { optionFilterProp: "label" } } : {})} />;
}
export const Check = ({ label, className, children, ...p }: CheckboxProps & { label?: ReactNode }) => <Checkbox {...p} {...(className ? { className } : {})}>{label ?? children}</Checkbox>;
export function Switch({ label, hint, checked, onChange, disabled }: { label: string; hint?: ReactNode; checked: boolean; onChange: (v: boolean) => void; disabled?: boolean }) { return <label className="flex min-h-9 cursor-pointer items-center justify-between gap-4"><span>{label}{hint && <span className="block text-sm text-muted">{hint}</span>}</span><AntSwitch checked={checked} onChange={onChange} disabled={disabled ?? false} aria-label={label} /></label>; }

/** Tells the surrounding drawer or dialog, and the browser, that typed text would be lost. */
export const DirtyCtx = createContext<((dirty: boolean) => void) | null>(null);
/** Pages with entries that are not saved yet. `LeaveGuard` asks before a link leaves one of them. */
export const unsaved = new Set<string>();
export function useGuard(dirty: boolean) {
  const tell = useContext(DirtyCtx), id = useId();
  useEffect(() => { if (!dirty || tell) return; unsaved.add(id); return () => { unsaved.delete(id); }; }, [dirty, tell, id]);
  useEffect(() => { tell?.(dirty); return () => tell?.(false); }, [dirty, tell]);
  useEffect(() => { if (!dirty) return; const stop = (e: BeforeUnloadEvent) => e.preventDefault(); addEventListener("beforeunload", stop); return () => removeEventListener("beforeunload", stop); }, [dirty]);
}
