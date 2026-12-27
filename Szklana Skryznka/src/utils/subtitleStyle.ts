import React from "react";
import { invoke } from "@tauri-apps/api/core";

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

const SAFE_COLOR_RE = /^(#[0-9a-fA-F]{3,8}|[a-zA-Z]{3,20})$/;

/**
 * Safely parses SRT / ASS subtitle formatting tags (`<i>`, `<b>`, `<u>`, `<font color="...">`,
 * `{\i1}`, `{\b1}`, `{\u1}`, `<br>`, `\N`) into React elements without `dangerouslySetInnerHTML`.
 */
export function renderFormattedSubtitle(raw: string): React.ReactNode {
  if (!raw) return null;

  // Normalize ASS linebreaks & simple ASS style overrides into standard tags
  const normalized = raw
    .replace(/\\N|\\n/g, "\n")
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/\{\\i1\}/gi, "<i>")
    .replace(/\{\\i0\}/gi, "</i>")
    .replace(/\{\\b1\}/gi, "<b>")
    .replace(/\{\\b0\}/gi, "</b>")
    .replace(/\{\\u1\}/gi, "<u>")
    .replace(/\{\\u0\}/gi, "</u>")
    .replace(/\{\\[^}]*\}/g, ""); // strip other ASS positioning tags like {\an8}

  const lines = normalized.split("\n");
  return lines.map((line, lineIdx) => {
    let italic = false;
    let bold = false;
    let underline = false;
    const colorStack: string[] = [];

    const nodes: React.ReactNode[] = [];
    const tokenRe = /(<\/?(?:i|b|u|font)(?:\s+[^>]*)?>|<[^>]+>)/gi;
    let lastIdx = 0;
    let m: RegExpExecArray | null;
    let segIdx = 0;

    const pushSegment = (text: string) => {
      if (!text) return;
      const color = colorStack.length > 0 ? colorStack[colorStack.length - 1] : undefined;
      const style: React.CSSProperties = {};
      if (italic) style.fontStyle = "italic";
      if (bold) style.fontWeight = 900;
      if (underline) style.textDecoration = "underline";
      if (color) style.color = color;
      if (Object.keys(style).length === 0) {
        nodes.push(text);
      } else {
        nodes.push(
          React.createElement("span", { key: `s-${lineIdx}-${segIdx++}`, style }, text)
        );
      }
    };

    while ((m = tokenRe.exec(line)) !== null) {
      if (m.index > lastIdx) {
        pushSegment(line.slice(lastIdx, m.index));
      }
      const tag = m[0];
      const lower = tag.toLowerCase();
      if (lower === "<i>") italic = true;
      else if (lower === "</i>") italic = false;
      else if (lower === "<b>") bold = true;
      else if (lower === "</b>") bold = false;
      else if (lower === "<u>") underline = true;
      else if (lower === "</u>") underline = false;
      else if (lower.startsWith("<font")) {
        const cm = tag.match(/color\s*=\s*["']?([^"'\s>]+)["']?/i);
        if (cm && SAFE_COLOR_RE.test(cm[1])) {
          colorStack.push(cm[1]);
        }
      } else if (lower === "</font>") {
        colorStack.pop();
      }
      // Any other unknown HTML tag is intentionally dropped safely
      lastIdx = tokenRe.lastIndex;
    }

    if (lastIdx < line.length) {
      pushSegment(line.slice(lastIdx));
    }

    return React.createElement(
      React.Fragment,
      { key: `l-${lineIdx}` },
      lineIdx > 0 ? React.createElement("br") : null,
      ...nodes
    );
  });
}
