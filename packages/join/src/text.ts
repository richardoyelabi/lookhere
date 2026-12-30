/** Recorded words are data, so nothing in them may open a heading, list, link or code span. */
export function inline(raw: string): string {
  return raw
    .replace(/[\u0000-\u001f\u007f\u2028\u2029]+/g, " ")
    .replace(/[<>[\]`|]/g, " ")
    .replace(/\s{2,}/g, " ")
    .trim();
}

/** `MM:SS`, or `H:MM:SS` from an hour on, as the AREC format asks. */
export function clockTime(ms: number): string {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  const pad = (n: number) => String(n).padStart(2, "0");
  const hours = Math.floor(seconds / 3600);
  return `${hours ? `${hours}:` : ""}${pad(Math.floor(seconds / 60) % 60)}:${pad(seconds % 60)}`;
}

export function count(n: number, thing: string): string {
  return `${n} ${thing}${n === 1 ? "" : "s"}`;
}
