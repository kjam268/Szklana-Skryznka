import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { MediaItemDetails } from "../store";

export interface LibraryFilterConfig {
  id: string;
  label: string;
  enabled: boolean;
  builtIn?: boolean;
  kind: "all" | "not_found" | "tag" | "custom";
  tags?: string[];
  genres?: string[];
  mediaTypes?: string[];
  minDurationMin?: number | null;
  maxDurationMin?: number | null;
  missingPosterOnly?: boolean;
  hasSubtitlesOnly?: boolean;
}

export const DEFAULT_LIBRARY_FILTERS: LibraryFilterConfig[] = [
  { id: "All", label: "All", enabled: true, builtIn: true, kind: "all" },
  { id: "Movie", label: "Movie", enabled: true, builtIn: true, kind: "tag", tags: ["Movie"] },
  { id: "TV show", label: "TV show", enabled: true, builtIn: true, kind: "tag", tags: ["TV show"] },
  { id: "Documentary", label: "Documentary", enabled: true, builtIn: true, kind: "tag", tags: ["Documentary"] },
  { id: "Animation", label: "Animation", enabled: true, builtIn: true, kind: "tag", tags: ["Animation"] },
  { id: "Shorts", label: "Shorts", enabled: true, builtIn: true, kind: "tag", tags: ["Shorts"] },
  { id: "Favorites", label: "Favorites", enabled: true, builtIn: true, kind: "tag", tags: ["Favorites"] },
  { id: "Kids", label: "Kids", enabled: true, builtIn: true, kind: "tag", tags: ["Kids"] },
  { id: "Classic", label: "Classic", enabled: true, builtIn: true, kind: "tag", tags: ["Classic"] },
  { id: "Not Found", label: "Not Found", enabled: true, builtIn: true, kind: "not_found" },
];

export const TROUBLED_TAB_ID = "Troubled";
const STORAGE_KEY = "szklana_library_filters_v1";
const EVENT_NAME = "szklana-library-filters-changed";

/**
 * Returns human-readable reasons why a media item is flagged as Troubled.
 * Empty array means the item is healthy.
 */
export function getTroubledReasons(details: MediaItemDetails): string[] {
  const reasons: string[] = [];
  if ((details.item.runtime ?? 0) <= 0) {
    reasons.push("0s duration (unreadable or missing container duration)");
  }
  if (!details.files || details.files.length === 0) {
    reasons.push("No media file linked on disk");
    return reasons;
  }
  const f = details.files[0];
  if (!f.file_path || f.file_path.trim().length === 0) {
    reasons.push("Missing file path");
  }
  if ((f.file_size ?? 0) <= 0) {
    reasons.push("0-byte file (empty or corrupt)");
  }
  if ((f.duration ?? 0) <= 0 && (details.item.runtime ?? 0) > 0) {
    reasons.push("Media file track duration is 0s");
  }
  if (f.quality_score_done === 1 && (f.quality_score ?? 0) <= 0) {
    reasons.push("Quality analysis failed (0% VQS)");
  }
  return reasons;
}

/**
 * Returns true if a media item has broken/missing media, 0 duration, empty file size,
 * or failed quality analysis (0% after Pass 2).
 */
export function isTroubledItem(details: MediaItemDetails): boolean {
  return getTroubledReasons(details).length > 0;
}

export function matchesLibraryFilter(
  details: MediaItemDetails,
  filterId: string,
  filters: LibraryFilterConfig[]
): boolean {
  if (filterId === TROUBLED_TAB_ID) {
    return isTroubledItem(details);
  }
  const f = filters.find((x) => x.id === filterId);
  if (!f || f.kind === "all") return true;

  if (f.kind === "not_found") {
    const poster = details.item.poster_path;
    return !Boolean(poster && poster.trim().length > 0);
  }

  if (f.kind === "tag") {
    const reqTags = f.tags && f.tags.length > 0 ? f.tags : [f.id];
    return reqTags.some((t) => details.tags.includes(t));
  }

  // Custom multi-criteria filter
  if (f.tags && f.tags.length > 0) {
    const lowerTags = new Set(details.tags.map((t) => t.toLowerCase()));
    if (!f.tags.some((t) => lowerTags.has(t.toLowerCase()))) return false;
  }
  if (f.genres && f.genres.length > 0) {
    const lowerGenres = new Set((details.genres || []).map((g) => g.toLowerCase()));
    if (!f.genres.some((g) => lowerGenres.has(g.toLowerCase()))) return false;
  }
  if (f.mediaTypes && f.mediaTypes.length > 0) {
    const mt = (details.item.media_type || "").toLowerCase();
    if (!f.mediaTypes.some((m) => m.toLowerCase() === mt)) return false;
  }
  const runtimeMin = (details.item.runtime || 0) / 60;
  if (f.minDurationMin != null && f.minDurationMin > 0 && runtimeMin < f.minDurationMin) {
    return false;
  }
  if (f.maxDurationMin != null && f.maxDurationMin > 0 && runtimeMin > f.maxDurationMin) {
    return false;
  }
  if (f.missingPosterOnly) {
    const poster = details.item.poster_path;
    if (poster && poster.trim().length > 0) return false;
  }
  if (f.hasSubtitlesOnly && (!details.subtitles || details.subtitles.length === 0)) {
    return false;
  }
  return true;
}

export function loadLibraryFiltersSync(): LibraryFilterConfig[] {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_LIBRARY_FILTERS;
    const parsed = JSON.parse(raw);
    if (Array.isArray(parsed) && parsed.length > 0) {
      return parsed;
    }
  } catch {
    // ignore malformed JSON
  }
  return DEFAULT_LIBRARY_FILTERS;
}

export async function saveLibraryFilters(filters: LibraryFilterConfig[]): Promise<void> {
  const serialized = JSON.stringify(filters);
  try {
    localStorage.setItem(STORAGE_KEY, serialized);
  } catch {
    // ignore storage quota
  }
  try {
    await invoke("set_setting", { key: "library_custom_filters", value: serialized });
  } catch {
    // ignore if called from non-main window
  }
  window.dispatchEvent(new CustomEvent(EVENT_NAME, { detail: filters }));
}

export function useLibraryFilters(): LibraryFilterConfig[] {
  const [filters, setFilters] = useState<LibraryFilterConfig[]>(() => loadLibraryFiltersSync());

  useEffect(() => {
    invoke<string | null>("get_setting", { key: "library_custom_filters" })
      .then((raw) => {
        if (!raw) return;
        try {
          const parsed = JSON.parse(raw);
          if (Array.isArray(parsed) && parsed.length > 0) {
            localStorage.setItem(STORAGE_KEY, raw);
            setFilters(parsed);
          }
        } catch {
          // ignore
        }
      })
      .catch(() => {});

    const onChanged = (e: Event) => {
      const detail = (e as CustomEvent<LibraryFilterConfig[]>).detail;
      if (Array.isArray(detail)) {
        setFilters(detail);
      } else {
        setFilters(loadLibraryFiltersSync());
      }
    };
    window.addEventListener(EVENT_NAME, onChanged);
    return () => window.removeEventListener(EVENT_NAME, onChanged);
  }, []);

  return filters;
}
