import { useEffect } from "react";
import { useSecurityPrefs } from "./security-prefs";

const ACTIVITY_EVENTS = ["mousemove", "mousedown", "keydown", "wheel", "touchstart", "focus"] as const;
const CHECK_EVERY_MS = 10_000;

/**
 * Locks the vault after `autoLockMinutes` without user activity.
 *
 * Uses wall-clock time rather than a single long timer, so time spent with
 * the Mac asleep or the window hidden counts too: the first check after
 * waking locks immediately if the limit has passed.
 */
export function useAutoLock(enabled: boolean, lock: () => void) {
  const { autoLockMinutes } = useSecurityPrefs();

  useEffect(() => {
    if (!enabled || autoLockMinutes <= 0) return;

    const limitMs = autoLockMinutes * 60_000;
    let lastActivity = Date.now();
    let locked = false;

    const markActive = () => {
      lastActivity = Date.now();
    };
    const check = () => {
      if (!locked && Date.now() - lastActivity >= limitMs) {
        locked = true;
        lock();
      }
    };
    const onVisibility = () => {
      // Check before counting the return to the window as activity.
      check();
      if (document.visibilityState === "visible") markActive();
    };

    ACTIVITY_EVENTS.forEach((e) => window.addEventListener(e, markActive, { passive: true }));
    document.addEventListener("visibilitychange", onVisibility);
    const timer = window.setInterval(check, CHECK_EVERY_MS);

    return () => {
      ACTIVITY_EVENTS.forEach((e) => window.removeEventListener(e, markActive));
      document.removeEventListener("visibilitychange", onVisibility);
      window.clearInterval(timer);
    };
  }, [enabled, autoLockMinutes, lock]);
}
