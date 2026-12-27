import { invoke } from "@tauri-apps/api/core";
import type React from "react";

export type SubtitleSize = "small" | "medium" | "large" | "xl";
export type SubtitlePosition = "bottom" | "lower_mid" | "top";
export type SubtitleColor = "#ffffff" | "#fde047" | "#67e8f9" | "#86efac";

export interface SubtitleStyleConfig {
  size: SubtitleSize;
  position: SubtitlePosition;
  color: SubtitleColor;
  bgEnabled: boolean;
}

export const DEFAULT_SUBTITLE_STYLE: SubtitleStyleConfig = {
  size: "medium",
  position: "bottom",
  color: "#fde047",
  bgEnabled: true,
};

export const SUBTITLE_SIZE_PX: Record<SubtitleSize, number> = {
  small: 15,
  medium: 20,
  large: 28,
  xl: 36,
};

export function parseSubtitleStyle(map: Record<string, string | undefined>): SubtitleStyleConfig {
  const size = (["small", "medium", "large", "xl"].includes(map.sub_font_size || "")
    ? map.sub_font_size
    : DEFAULT_SUBTITLE_STYLE.size) as SubtitleSize;
  const position = (["bottom", "lower_mid", "top"].includes(map.sub_position || "")
    ? map.sub_position
    : DEFAULT_SUBTITLE_STYLE.position) as SubtitlePosition;
  const color = (["#ffffff", "#fde047", "#67e8f9", "#86efac"].includes(map.sub_color || "")
    ? map.sub_color
    : DEFAULT_SUBTITLE_STYLE.color) as SubtitleColor;
  const bgEnabled = map.sub_bg_enabled !== "false";
  return { size, position, color, bgEnabled };
}

export async function loadSubtitleStyle(): Promise<SubtitleStyleConfig> {
  try {
    const map = await invoke<Record<string, string>>("get_all_settings");
    return parseSubtitleStyle(map || {});
  } catch {
    return DEFAULT_SUBTITLE_STYLE;
  }
}

export function broadcastSubtitleStyle(style: SubtitleStyleConfig): void {
  window.dispatchEvent(new CustomEvent("subtitle-style-changed", { detail: style }));
}

export function getSubtitleOverlayStyle(
  cfg: SubtitleStyleConfig,
  opts?: { liftBottom?: boolean; compact?: boolean }
): React.CSSProperties {
  const basePx = SUBTITLE_SIZE_PX[cfg.size] ?? 20;
  const fontSize = opts?.compact ? Math.max(12, Math.round(basePx * 0.72)) : basePx;
  const posStyle: React.CSSProperties =
    cfg.position === "top"
      ? { top: opts?.compact ? "14px" : "28px", bottom: "auto" }
      : cfg.position === "lower_mid"
      ? { bottom: opts?.liftBottom ? "26%" : "18%" }
      : { bottom: opts?.liftBottom ? (opts?.compact ? "48px" : "176px") : (opts?.compact ? "16px" : "44px") };

  return {
    ...posStyle,
    fontSize: `${fontSize}px`,
    color: cfg.color,
    backgroundColor: cfg.bgEnabled ? "rgba(0, 0, 0, 0.84)" : "transparent",
    border: cfg.bgEnabled ? "1px solid rgba(255, 255, 255, 0.16)" : "none",
    boxShadow: cfg.bgEnabled ? "0 8px 24px rgba(0, 0, 0, 0.65)" : "none",
    textShadow: cfg.bgEnabled
      ? "0 1px 4px rgba(0, 0, 0, 0.9)"
      : "0 2px 6px rgba(0,0,0,0.98), 0 0 12px rgba(0,0,0,0.95), 1px 1px 2px #000, -1px -1px 2px #000",
    padding: cfg.bgEnabled ? (opts?.compact ? "4px 12px" : "8px 22px") : "2px 8px",
  };
}
