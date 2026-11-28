// The clock (his calls, 28 Nov): an update every 15 minutes on the UTC quarter hour (:00, :15, :30, :45);
// markets close 1 minute before each update; each update runs a fixed 5 world years (measured choice,
// examples/slice_years.rs; the adaptive clock comes after the submission).

export const PERIOD_MS = 15 * 60 * 1000;
export const CLOSE_BEFORE_MS = 60 * 1000;
export const YEARS_PER_UPDATE = 5;

/** The first quarter hour strictly after `nowMs` (Unix ms). */
export function nextTick(nowMs: number): number {
  return (Math.floor(nowMs / PERIOD_MS) + 1) * PERIOD_MS;
}

/** When markets on the update at `tickMs` close. */
export function closeTime(tickMs: number): number {
  return tickMs - CLOSE_BEFORE_MS;
}
