import { useEffect, useRef } from "react";

interface ShortcutOptions {
  allowInInput?: boolean;
  ctrl?: boolean;
  shift?: boolean;
  alt?: boolean;
}

function isInTextField(e: KeyboardEvent): boolean {
  const target = e.target as HTMLElement;
  const tag = target?.tagName?.toLowerCase();
  return tag === "input" || tag === "textarea" || tag === "select" || !!target?.isContentEditable;
}

export function useKeyboardShortcut(
  key: string,
  handler: (e: KeyboardEvent) => void,
  opts: ShortcutOptions = {}
) {
  const handlerRef = useRef(handler);
  handlerRef.current = handler;

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!opts.allowInInput && isInTextField(e)) return;
      if (opts.ctrl !== undefined && e.ctrlKey !== opts.ctrl) return;
      if (opts.shift !== undefined && e.shiftKey !== opts.shift) return;
      if (opts.alt !== undefined && e.altKey !== opts.alt) return;
      const isAlpha = key.length === 1 && /^[a-zA-Z]$/.test(key);
      if (isAlpha ? e.key.toLowerCase() === key.toLowerCase() : e.key === key) {
        handlerRef.current(e);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [key, opts.allowInInput, opts.ctrl, opts.shift, opts.alt]);
}

export function useKeyboardShortcuts(
  map: Record<string, (e: KeyboardEvent) => void>,
  opts: ShortcutOptions = {}
) {
  const mapRef = useRef(map);
  mapRef.current = map;

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!opts.allowInInput && isInTextField(e)) return;
      if (opts.ctrl !== undefined && e.ctrlKey !== opts.ctrl) return;
      if (opts.shift !== undefined && e.shiftKey !== opts.shift) return;
      if (opts.alt !== undefined && e.altKey !== opts.alt) return;
      const direct = mapRef.current[e.key];
      if (direct) {
        direct(e);
        return;
      }
      if (e.key.length === 1) {
        const lower = mapRef.current[e.key.toLowerCase()];
        if (lower) {
          lower(e);
          return;
        }
        const upper = mapRef.current[e.key.toUpperCase()];
        if (upper) upper(e);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [opts.allowInInput, opts.ctrl, opts.shift, opts.alt]);
}
