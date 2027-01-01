/** A page is written in sections. In the database it stays plain Markdown, so nothing but text is ever stored or shown. */
export type Section = { id: string; heading: string; text: string };
let n = 0; const id = () => `s${n++}`;
export const blank = (heading = "", text = ""): Section => ({ id: id(), heading, text });
export function split(markdown: string): Section[] {
  const out: Section[] = []; let at = blank(), fence = false;
  for (const line of markdown.replaceAll("\r\n", "\n").split("\n")) { if (line.startsWith("```")) fence = !fence; const h = fence ? null : /^##\s+(.+)$/.exec(line); if (h) { if (at.heading || at.text.trim()) out.push(at); at = blank(h[1]?.trim()); } else at.text += `${line}\n`; }
  if (at.heading || at.text.trim() || !out.length) out.push(at);
  return out.map((s) => ({ ...s, text: s.text.trim() }));
}
/** A section without a heading only stands at the top. Further down its text joins the section before it. */
export const join = (s: Section[]) => s.map((x) => [x.heading.trim() && `## ${x.heading.trim()}`, x.text.trim()].filter(Boolean).join("\n\n")).filter(Boolean).join("\n\n");
export const READY: [string, string, string][] = [["Text", "", ""], ["Steps in order", "How it works", "1. First step\n2. Second step\n3. Third step"], ["List", "What you need", "- First thing\n- Second thing"], ["Question and answer", "A question people ask", "The answer, in one or two sentences."], ["Link to the vacancies", "Find a job", "See [all open vacancies](/jobs) or [create an account](/portal/register)."]];
