/** "APP-000012 · Prakash Rai" read the way people say it: the name, then the number. */
export function Who({ label }: { label: string }) { const [no, ...name] = label.split(" · "); return name.length ? <>{name.join(" · ")} <span className="num ms-1 text-sm font-normal text-muted">{no}</span></> : <>{label || "–"}</>; }
