import { useEffect, useRef } from "react";

type Actions = {
  togglePlay: () => void;
  seekBy: (seconds: number) => void;
  seekTo: (time: number) => void;
  markIn: () => void;
  markOut: () => void;
  close: () => void;
};

/** Seconds the arrow keys move the playhead; Shift moves it by the larger step. */
const SEEK_STEP = 1;
const SEEK_STEP_LARGE = 10;

/** Space plays and pauses, arrows, Home and End seek, I and O mark in and out, Escape closes. */
export function useMediaKeys(actions: Actions) {
  const latest = useRef(actions);
  useEffect(() => {
    latest.current = actions;
  });
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      const act = latest.current;
      if (event.key === "Escape") return act.close();
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      const target = event.target instanceof Element ? event.target : null;
      if (target?.closest("input, select, textarea")) return;
      if (event.key === " " && target?.closest("button")) return;
      const step = event.shiftKey ? SEEK_STEP_LARGE : SEEK_STEP;
      const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
      if (key === " ") act.togglePlay();
      else if (key === "ArrowLeft") act.seekBy(-step);
      else if (key === "ArrowRight") act.seekBy(step);
      else if (key === "Home") act.seekTo(0);
      else if (key === "End") act.seekTo(Number.POSITIVE_INFINITY);
      else if (key === "i") act.markIn();
      else if (key === "o") act.markOut();
      else return;
      event.preventDefault();
    }
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, []);
}
