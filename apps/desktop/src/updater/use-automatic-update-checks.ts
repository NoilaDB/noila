import { useEffect } from "react";
import { checkInBackground, loadUpdateSettings } from "./update-actions";
import { useUpdateStore } from "./update-store";

/** The first automatic check runs this long after start-up, or after the user turns the setting on. */
export const FIRST_CHECK_DELAY_MS = 10_000;

/** While Noila runs, the automatic check repeats this often: once a day (MASTER.md §9.2). */
export const CHECK_INTERVAL_MS = 24 * 60 * 60 * 1000;

/**
 * Runs the automatic update check: shortly after start-up, then once a day, while the setting is on. Mounted once,
 * in the status bar, which shows what the check finds.
 */
export function useAutomaticUpdateChecks(): void {
  const enabled = useUpdateStore((state) => state.checkAutomatically);

  useEffect(() => {
    void loadUpdateSettings();
  }, []);

  useEffect(() => {
    if (enabled !== true) {
      return;
    }
    const first = setTimeout(() => {
      void checkInBackground();
    }, FIRST_CHECK_DELAY_MS);
    const daily = setInterval(() => {
      void checkInBackground();
    }, CHECK_INTERVAL_MS);
    return () => {
      clearTimeout(first);
      clearInterval(daily);
    };
  }, [enabled]);
}
