/** A small QR encoder (byte mode, level M, versions 1–10). Enough for a sign-in key; nothing leaves the browser. */
const EC = [[10, 1, 16, 0, 0], [16, 1, 28, 0, 0], [26, 1, 44, 0, 0], [18, 2, 32, 0, 0], [24, 2, 43, 0, 0], [16, 4, 27, 0, 0], [18, 4, 31, 0, 0], [22, 2, 38, 2, 39], [22, 3, 36, 2, 37], [26, 4, 43, 1, 44]] as const;
const ALIGN = [[], [6, 18], [6, 22], [6, 26], [6, 30], [6, 34], [6, 22, 38], [6, 24, 42], [6, 26, 46], [6, 28, 50]];
const EXP: number[] = [], LOG: number[] = []; for (let i = 0, x = 1; i < 255; i++) { EXP[i] = x; LOG[x] = i; x <<= 1; if (x & 256) x ^= 285; }
const mul = (a: number, b: number) => (a && b ? (EXP[((LOG[a] ?? 0) + (LOG[b] ?? 0)) % 255] ?? 0) : 0);
function ecc(data: number[], n: number): number[] { let g = [1]; for (let i = 0; i < n; i++) { const next = new Array<number>(g.length + 1).fill(0); g.forEach((c, j) => { next[j] = (next[j] ?? 0) ^ c; next[j + 1] = (next[j + 1] ?? 0) ^ mul(c, EXP[i] ?? 0); }); g = next; } const r = [...data, ...new Array<number>(n).fill(0)]; for (let i = 0; i < data.length; i++) { const f = r[i] ?? 0; if (f) g.forEach((c, j) => { r[i + j] = (r[i + j] ?? 0) ^ mul(c, f); }); } return r.slice(data.length); }
export function matrix(text: string): boolean[][] {
  const bytes = [...new TextEncoder().encode(text)];
  const v = EC.findIndex(([, a, b, c, d]) => a * b + c * d >= bytes.length + 3) + 1; if (!v) throw new Error("text too long for the QR code");
  const [n, a, b, c, d] = EC[v - 1] as (typeof EC)[number], cap = a * b + c * d; const bits: number[] = []; const put = (x: number, l: number) => { for (let i = l - 1; i >= 0; i--) bits.push((x >> i) & 1); };
  put(4, 4); put(bytes.length, v > 9 ? 16 : 8); bytes.forEach((x) => put(x, 8)); put(0, Math.min(4, cap * 8 - bits.length)); while (bits.length % 8) bits.push(0);
  const data: number[] = []; for (let i = 0; i < bits.length; i += 8) data.push(parseInt(bits.slice(i, i + 8).join(""), 2)); for (let p = 236; data.length < cap; p ^= 253) data.push(p);
  const blocks: number[][] = []; let at = 0; for (let i = 0; i < a + c; i++) { const l = i < a ? b : d; blocks.push(data.slice(at, at + l)); at += l; } const codes = blocks.map((x) => ecc(x, n)); const out: number[] = [];
  for (let i = 0; i < Math.max(b, d); i++) for (const x of blocks) if (i < x.length) out.push(x[i] ?? 0); for (let i = 0; i < n; i++) for (const x of codes) out.push(x[i] ?? 0);
  const size = 17 + 4 * v, m = Array.from({ length: size }, () => new Array<boolean>(size).fill(false)), used = Array.from({ length: size }, () => new Array<boolean>(size).fill(false));
  const set = (r: number, q: number, on: boolean) => { const row = m[r], u = used[r]; if (row && u && q >= 0 && q < size) { row[q] = on; u[q] = true; } };
  for (const [r, q] of [[0, 0], [0, size - 7], [size - 7, 0]] as const) for (let i = -1; i < 8; i++) for (let j = -1; j < 8; j++) set(r + i, q + j, i >= 0 && i < 7 && j >= 0 && j < 7 && (i === 0 || i === 6 || j === 0 || j === 6 || (i > 1 && i < 5 && j > 1 && j < 5)));
  for (let i = 8; i < size - 8; i++) { set(6, i, i % 2 === 0); set(i, 6, i % 2 === 0); }
  const al = ALIGN[v - 1] ?? []; for (const r of al) for (const q of al) if (!used[r]?.[q] || (r === 6) !== (q === 6)) { if ((r === 6 && (q === 6 || q === size - 7)) || (q === 6 && r === size - 7)) continue; for (let i = -2; i < 3; i++) for (let j = -2; j < 3; j++) set(r + i, q + j, Math.max(Math.abs(i), Math.abs(j)) !== 1); }
  const format = (() => { let x = 0 << 10; for (let i = 4; i >= 0; i--) if ((x >> (i + 10)) & 1) x ^= 0x537 << i; return (x | 0) ^ 0x5412; })();
  for (let i = 0; i < 15; i++) { const on = ((format >> i) & 1) === 1; set(i < 6 ? i : i < 8 ? i + 1 : size - 15 + i, 8, on); set(8, i < 8 ? size - 1 - i : i < 9 ? 7 : 14 - i, on); } set(size - 8, 8, true);
  if (v > 6) { let x = v << 12; for (let i = 5; i >= 0; i--) if ((x >> (i + 12)) & 1) x ^= 0x1f25 << i; x |= v << 12; for (let i = 0; i < 18; i++) { const on = ((x >> i) & 1) === 1, r = Math.floor(i / 3), q = size - 11 + (i % 3); set(r, q, on); set(q, r, on); } }
  let k = 0; for (let q = size - 1; q > 0; q -= 2) { if (q === 6) q--; for (let i = 0; i < size; i++) for (const w of [q, q - 1]) { const r = ((q + 1) & 2) === 0 ? size - 1 - i : i; if (used[r]?.[w]) continue; const bit = ((out[k >> 3] ?? 0) >> (7 - (k & 7))) & 1; k++; const row = m[r]; if (row) row[w] = (bit === 1) !== ((r + w) % 2 === 0); } }
  return m;
}
export async function qr(text: string): Promise<string> { const m = matrix(text), n = m.length + 4; let d = ""; m.forEach((row, r) => row.forEach((on, c) => { if (on) d += `M${c + 2} ${r + 2}h1v1h-1z`; })); return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${n} ${n}" shape-rendering="crispEdges"><path fill="#fff" d="M0 0h${n}v${n}H0z"/><path d="${d}"/></svg>`; }
