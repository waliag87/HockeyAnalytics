/** The Iceplot mark: a trend line ending in a goal-light dot. Decorative. */
export function Logo() {
  return (
    <svg viewBox="0 0 32 32" aria-hidden="true" focusable="false">
      <rect width="32" height="32" rx="7" fill="currentColor" />
      <path
        d="M6 24 L13 15 L19 19 L26 8"
        fill="none"
        stroke="var(--ice)"
        strokeWidth="3"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <circle cx="26" cy="8" r="3.2" fill="var(--redline)" />
    </svg>
  );
}
