import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export type KeyBindingAction =
  | "toggle_mute"
  | "cycle_subtitles"
  | "cycle_audio"
  | "grid_prev_week"
  | "grid_next_week"
  | "grid_today"
  | "grid_toggle_drawer"
  | "show_shortcuts"
  | "clear_search";

export type KeyBindingsMap = Record<KeyBindingAction, string>;

export interface KeyBindingSpec {
  action: KeyBindingAction;
  label: string;
  category: "On Air" | "The Grid" | "General";
  defaultKey: string;
}

export const KEY_BINDING_SPECS: KeyBindingSpec[] = [
  { action: "toggle_mute",        label: "Mute / Unmute Monitor",   category: "On Air",   defaultKey: " " },
  { action: "cycle_subtitles",    label: "Cycle Subtitles",         category: "On Air",   defaultKey: "s" },
  { action: "cycle_audio",        label: "Cycle Audio Language",    category: "On Air",   defaultKey: "a" },
  { action: "grid_prev_week",     label: "Previous Week",           category: "The Grid", defaultKey: "ArrowLeft" },
  { action: "grid_next_week",     label: "Next Week",               category: "The Grid", defaultKey: "ArrowRight" },
  { action: "grid_today",         label: "Jump to This Week",       category: "The Grid", defaultKey: "t" },
  { action: "grid_toggle_drawer", label: "Toggle Library Drawer",   category: "The Grid", defaultKey: "l" },
  { action: "show_shortcuts",     label: "Toggle Shortcuts Help",   category: "General",  defaultKey: "?" },
  { action: "clear_search",       label: "Clear Search & Filters",  category: "General",  defaultKey: "Escape" },
];

export const DEFAULT_KEY_BINDINGS: KeyBindingsMap = KEY_BINDING_SPECS.reduce((acc, spec) => {
  acc[spec.action] = spec.defaultKey;
  return acc;
}, {} as KeyBindingsMap);

let cachedBindings: KeyBindingsMap = { ...DEFAULT_KEY_BINDINGS };

export function parseKeyBindings(raw: string | null | undefined): KeyBindingsMap {
  if (!raw) return { ...DEFAULT_KEY_BINDINGS };
  try {
    const parsed = JSON.parse(raw) as Partial<Record<KeyBindingAction, string>>;
    const merged: KeyBindingsMap = { ...DEFAULT_KEY_BINDINGS };
    for (const spec of KEY_BINDING_SPECS) {
      const val = parsed[spec.action];
      if (typeof val === "string" && val.length > 0) {
        merged[spec.action] = val;
      }
    }
    return merged;
  } catch {
    return { ...DEFAULT_KEY_BINDINGS };
  }
}

export async function loadKeyBindings(): Promise<KeyBindingsMap> {
  try {
    const raw = await invoke<string | null>("get_setting", { key: "key_bindings" });
    cachedBindings = parseKeyBindings(raw);
  } catch {
    // keep cached/defaults
  }
  return cachedBindings;
}

export async function saveKeyBindings(next: KeyBindingsMap): Promise<void> {
  cachedBindings = { ...next };
  window.dispatchEvent(new CustomEvent("key-bindings-changed", { detail: cachedBindings }));
  await invoke("set_setting", { key: "key_bindings", value: JSON.stringify(cachedBindings) });
}

export async function resetKeyBindings(): Promise<KeyBindingsMap> {
  const defaults = { ...DEFAULT_KEY_BINDINGS };
  await saveKeyBindings(defaults);
  return defaults;
}

export function useKeyBindings(): KeyBindingsMap {
  const [bindings, setBindings] = useState<KeyBindingsMap>(cachedBindings);
  useEffect(() => {
    loadKeyBindings().then(setBindings);
    const onChange = (e: Event) => {
      const custom = e as CustomEvent<KeyBindingsMap>;
      if (custom.detail) setBindings({ ...custom.detail });
    };
    window.addEventListener("key-bindings-changed", onChange);
    return () => window.removeEventListener("key-bindings-changed", onChange);
  }, []);
  return bindings;
}

/** Case-insensitive match for single alphabetic keys, exact match for special keys. */
export function matchesKeyBinding(eventKey: string, boundKey: string): boolean {
  if (boundKey.length === 1 && /^[a-zA-Z]$/.test(boundKey)) {
    return eventKey.toLowerCase() === boundKey.toLowerCase();
  }
  return eventKey === boundKey;
}

export function formatKeyLabel(key: string): string {
  switch (key) {
    case " ":          return "Space";
    case "ArrowLeft":  return "←";
    case "ArrowRight": return "→";
    case "ArrowUp":    return "↑";
    case "ArrowDown":  return "↓";
    case "Escape":     return "Esc";
    case "Enter":      return "Enter";
    case "Backspace":  return "⌫";
    default:           return key.length === 1 ? key.toUpperCase() : key;
  }
}
