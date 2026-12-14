import { useCallback, useEffect, useMemo, useRef } from 'react';
import { useStore } from '../store';
import { api } from './api';

/** How long the pen must rest before the stroke is straightened. */
const HOLD_MS = 500;
/** Screen pixels the pen may drift and still count as resting. */
const HOLD_TOLERANCE_PX = 4;

/**
 * Straighten-as-you-draw: while drawing with the pen, holding still for
 * `HOLD_MS` sends the stroke to `straighten_stroke` and, when it comes back as
 * a clean shape, swaps the in-progress points for the clean outline. The stroke
 * is then locked until the pen lifts, and `endStroke` commits it as one undo
 * step like any other stroke.
 *
 * The canvas calls `begin` on pen-down, `move` on every pen move (it returns
 * true while the stroke is locked, so the point must be dropped) and `finish`
 * on pen-up with the function that commits the stroke.
 */
export function useStraightenOnHold() {
  const timer = useRef<number | null>(null);
  const anchor = useRef<{ x: number; y: number } | null>(null);
  /** Bumped whenever the pen moves on, so a late answer can tell it is stale. */
  const generation = useRef(0);
  const snapped = useRef(false);
  const pending = useRef<Promise<void> | null>(null);

  const cancel = useCallback(() => {
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = null;
  }, []);

  const trySnap = useCallback(() => {
    timer.current = null;
    const { currentStroke, tool, snapShapes } = useStore.getState();
    if (!snapShapes || tool !== 'pen' || !currentStroke || snapped.current || pending.current) {
      return;
    }

    const strokeId = currentStroke.id;
    const asked = generation.current;
    pending.current = api
      .straightenStroke(currentStroke)
      .then(result => {
        const live = useStore.getState().currentStroke;
        // Apply only if the pen has not moved on since we asked.
        if (result && live?.id === strokeId && generation.current === asked) {
          useStore.getState().setCurrentStrokePoints(result.points);
          snapped.current = true;
        }
      })
      // Outside Tauri, or any backend failure: the stroke simply stays as drawn.
      .catch(() => {})
      .finally(() => {
        pending.current = null;
      });
  }, []);

  const arm = useCallback(
    (x: number, y: number) => {
      cancel();
      generation.current += 1;
      anchor.current = { x, y };
      timer.current = window.setTimeout(trySnap, HOLD_MS);
    },
    [cancel, trySnap]
  );

  const begin = useCallback(
    (clientX: number, clientY: number) => {
      snapped.current = false;
      arm(clientX, clientY);
    },
    [arm]
  );

  /** Returns true when the stroke is locked and this point must be ignored. */
  const move = useCallback(
    (clientX: number, clientY: number): boolean => {
      if (snapped.current) return true;
      const a = anchor.current;
      if (!a || Math.hypot(clientX - a.x, clientY - a.y) > HOLD_TOLERANCE_PX) {
        arm(clientX, clientY);
      }
      return false;
    },
    [arm]
  );

  const finish = useCallback(
    (commit: () => void) => {
      cancel();
      anchor.current = null;
      snapped.current = false;

      const inFlight = pending.current;
      if (!inFlight) {
        commit();
        return;
      }
      // Lifted while the answer was on its way (it takes milliseconds): let it
      // land first, unless a new stroke has started in the meantime — the
      // canvas then commits this one as drawn before starting the next (see
      // `isPending`).
      const strokeId = useStore.getState().currentStroke?.id;
      void inFlight.then(() => {
        if (useStore.getState().currentStroke?.id === strokeId) commit();
      });
    },
    [cancel]
  );

  /** Before starting a new stroke: is the previous one still waiting? */
  const isPending = useCallback(() => pending.current !== null, []);

  useEffect(() => cancel, [cancel]);

  return useMemo(() => ({ begin, move, finish, isPending }), [begin, move, finish, isPending]);
}
