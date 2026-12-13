/** Short on-chart labels for people. */

/** Everything after the first name: "Connor McDavid" → "McDavid", "J.T. Miller" → "Miller". */
export function surname(name: string): string {
  const space = name.indexOf(' ');
  return space === -1 ? name : name.slice(space + 1);
}
