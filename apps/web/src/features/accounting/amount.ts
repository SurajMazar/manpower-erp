const ONES = ["", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
const TENS = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
const below100 = (n: number) => (n < 20 ? (ONES[n] ?? "") : `${TENS[Math.floor(n / 10)]}${n % 10 ? `-${ONES[n % 10]}` : ""}`);
function whole(n: bigint): string {
  const parts: string[] = [], take = (unit: bigint, name: string) => { const q = n / unit; n %= unit; if (q) parts.push(`${q > 99n ? whole(q) : below100(Number(q))} ${name}`); };
  take(10_000_000n, "crore"); take(100_000n, "lakh"); take(1000n, "thousand"); take(100n, "hundred"); if (n) parts.push(below100(Number(n)));
  return parts.join(" ") || "zero";
}
/** An amount the way it is written out on a voucher: with lakh and crore, and the hundredths as paisa. Works on text, never on floating point numbers. */
export function inWords(amount: string, currency: string): string {
  const m = /^-?(\d+)(?:\.(\d{1,2}))?/.exec(amount); if (!m) return "";
  const small = Number((m[2] ?? "").padEnd(2, "0")), rupees = currency === "NPR", t = `${rupees ? "Rupees " : `${currency} `}${whole(BigInt(m[1] ?? "0"))}${small ? ` and ${below100(small)} ${rupees ? "paisa" : "hundredths"}` : ""} only`;
  return t.charAt(0).toUpperCase() + t.slice(1);
}
