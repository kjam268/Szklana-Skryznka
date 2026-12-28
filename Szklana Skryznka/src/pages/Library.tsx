import React, { useEffect, useState, useMemo, useCallback, useDeferredValue } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useLibraryStore, MediaItemDetails, MediaFile, useNotificationStore, useAnalysisStore } from "../store";
import { Search, Film, Star, CheckCircle, XCircle, Upload, Trash2, FolderOpen, RefreshCw, Crown, ArrowUp, ArrowDown, SlidersHorizontal, CheckSquare, Square, Zap, X, ChevronDown, ChevronUp } from "lucide-react";
import { useKeyboardShortcut } from "../hooks/useKeyboardShortcuts";
import { useKeyBindings } from "../utils/keybindings";
import {
  useLibraryFilters,
  matchesLibraryFilter,
  isTroubledItem,
  getTroubledReasons,
  TROUBLED_TAB_ID,
} from "../utils/libraryFilters";

export const Library: React.FC = () => {
  const items = useLibraryStore((s) => s.items);
  const isLoading = useLibraryStore((s) => s.isLoading);
  const isScanning = useLibraryStore((s) => s.isScanning);
  const scanProgress = useLibraryStore((s) => s.scanProgress);
  const scanLogs = useLibraryStore((s) => s.scanLogs);
  const searchQuery = useLibraryStore((s) => s.searchQuery);
  const fetchItems = useLibraryStore((s) => s.fetchItems);
  const scanLibrary = useLibraryStore((s) => s.scanLibrary);
  const saveMetadata = useLibraryStore((s) => s.saveMetadata);
  const deleteItem = useLibraryStore((s) => s.deleteItem);
  const setSearchQuery = useLibraryStore((s) => s.setSearchQuery);
  const showToast = useNotificationStore((state) => state.showToast);
  const activeProgress = useAnalysisStore((state) => state.activeProgress);
  const keyBindings = useKeyBindings();
  const libraryFilters = useLibraryFilters();

  const [selectedItem, setSelectedItem] = useState<MediaItemDetails | null>(null);
  const [isRefreshing, setIsRefreshing] = useState(false);
  const [scanPath, setScanPath] = useState("");
  const [selectedTab, setSelectedTab] = useState("All");
  const [selectedShow, setSelectedShow] = useState<string | null>(null);
  const [selectedSeason, setSelectedSeason] = useState<number | null>(null);
  const [editTags, setEditTags] = useState("");
  const [editDirectors, setEditDirectors] = useState("");
  const [editActors, setEditActors] = useState("");
  const [vqsDetails, setVqsDetails] = useState<any | null>(null);

  const formatRuntime = (seconds: number) => {
    const h = Math.floor(seconds / 3600);
    const m = Math.floor((seconds % 3600) / 60);
    const s = Math.floor(seconds % 60);
    return `${String(h).padStart(2, "0")}h ${String(m).padStart(2, "0")}m ${String(s).padStart(2, "0")}s`;
  };

  // 7-tier color scale for the Quality Percentage badge:
  // Pass 1 (preliminary): transparent background with tier-colored text & dashed border.
  // Pass 2 (verified): full solid color-scaled background.
  const getQualityBadgeClass = (score: number, isDone: boolean, hasCodec: boolean): string => {
    if (!hasCodec) {
      return "bg-transparent text-blue-300 border-blue-400/70 border-dashed drop-shadow-[0_1px_2px_rgba(0,0,0,0.9)]";
    }
    if (!isDone) {
      const outline =
        score >= 95
          ? "text-cyan-300 border-cyan-300/90"
          : score >= 85
          ? "text-emerald-300 border-emerald-400/90"
          : score >= 75
          ? "text-lime-300 border-lime-400/90"
          : score >= 62
          ? "text-yellow-300 border-yellow-400/90"
          : score >= 48
          ? "text-orange-300 border-orange-400/90"
          : score >= 30
          ? "text-rose-300 border-rose-400/90"
          : "text-red-400 border-red-500/90";
      return `bg-transparent border-dashed drop-shadow-[0_1px_2px_rgba(0,0,0,0.95)] ${outline}`;
    }
    return score >= 95
      ? "bg-cyan-400/95 text-slate-950 border-cyan-200 shadow-[0_0_10px_rgba(34,211,238,0.65)]"
      : score >= 85
      ? "bg-emerald-500/95 text-slate-950 border-emerald-300/70"
      : score >= 75
      ? "bg-lime-400/95 text-slate-950 border-lime-200/70"
      : score >= 62
      ? "bg-yellow-400/95 text-slate-950 border-yellow-200/70"
      : score >= 48
      ? "bg-orange-500/95 text-white border-orange-300/70"
      : score >= 30
      ? "bg-rose-500/95 text-white border-rose-300/70"
      : "bg-red-700/95 text-white border-red-400/70";
  };

  const getQualityTierLabel = (score: number): string => {
    const r = Math.round(score);
    if (r >= 95) return "Reference Quality";
    if (r >= 85) return "Excellent";
    if (r >= 75) return "Very Good";
    if (r >= 62) return "Good";
    if (r >= 48) return "Fair";
    if (r >= 30) return "Poor";
    return "Critically Deficient";
  };

  const computeVideoAudioScores = (f: MediaFile): { video: number; audio: number } => {
    const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));
    const vCodec = (f.video_codec || "").toLowerCase();
    const aCodec = (f.audio_codec || "").toLowerCase();
    const profile = (f.video_profile || "").toLowerCase();

    // Parse height from resolution string (e.g. "1920x1080", "2160p", "4K")
    let height = 0;
    const res = (f.resolution || "").toLowerCase();
    const dimMatch = res.match(/(\d+)\s*x\s*(\d+)/);
    if (dimMatch) {
      height = parseInt(dimMatch[2], 10) || 0;
    } else if (res.includes("4k") || res.includes("2160")) {
      height = 2160;
    } else if (res.includes("1080")) {
      height = 1080;
    } else if (res.includes("720")) {
      height = 720;
    } else if (res.includes("480") || res.includes("sd")) {
      height = 480;
    }

    const isModernV = vCodec.includes("av1") || vCodec.includes("hevc") || vCodec.includes("h265") || vCodec.includes("h.265");
    const isVp9 = vCodec.includes("vp9");
    const isH264 = vCodec.includes("h264") || vCodec.includes("h.264") || vCodec.includes("avc");
    const codecEff = isModernV ? 0.60 : isVp9 ? 0.70 : isH264 ? 1.00 : 1.35;

    const resPts = height >= 2160 ? 45 : height >= 1080 ? 34 : height >= 720 ? 22 : height > 0 ? 10 : 0;
    const refMbps = height >= 2160 ? 40 : height >= 1080 ? 16 : height >= 720 ? 8 : 4;
    const targetMbps = refMbps * codecEff;
    const mbps = (f.video_bitrate || 0) / 1_000_000;
    const bitrateRatio = mbps > 0 && targetMbps > 0 ? clamp(mbps / targetMbps, 0, 1) : 0.55;
    const bitratePts = bitrateRatio * 35;

    const transfer = (f.color_transfer || "").toLowerCase();
    const primaries = (f.color_primaries || "").toLowerCase();
    const isHdr = transfer.includes("smpte2084") || transfer.includes("arib-std-b67") || transfer.includes("pq") || transfer.includes("hlg") || primaries.includes("bt2020");
    const is10Bit = profile.includes("10") || profile.includes("rext") || isHdr;
    const colorPts = isHdr && is10Bit ? 15 : (is10Bit || isHdr) ? 10 : 5;

    const fps = f.frame_rate ?? 24;
    const fpsPts = fps >= 23.9 ? 5 : fps >= 15 ? 3 : 1;

    const techVisual = clamp(resPts + bitratePts + colorPts + fpsPts, 0, 100);
    const video = Math.round(
      f.vmaf_score !== undefined && f.vmaf_score !== null
        ? clamp(techVisual * 0.75 + clamp(f.vmaf_score, 0, 100) * 0.25, 0, 100)
        : techVisual
    );

    let audio = 0;
    if (aCodec && aCodec !== "none" && aCodec !== "unknown") {
      const isLossless = ["truehd", "dts-hd", "dtshd", "flac", "pcm", "alac", "mlp", "atmos"].some(k => aCodec.includes(k));
      const isHigh = aCodec.includes("eac3") || aCodec.includes("dts") || aCodec.includes("opus");
      const isStd = aCodec.includes("aac") || aCodec.includes("ac3");
      const aCodecPts = isLossless ? 45 : isHigh ? 34 : isStd ? 25 : 12;

      const ch = f.audio_channels || 2;
      const chPts = ch >= 8 ? 30 : ch >= 6 ? 24 : ch >= 2 ? 14 : 6;

      const srNum = parseInt((f.audio_sample_rate || "48000").replace(/[^\d]/g, ""), 10) || 48000;
      const srPts = srNum >= 96000 ? 15 : srNum >= 48000 ? 12 : srNum >= 44100 ? 9 : 4;

      let healthPts = 8;
      if (f.ebur128_loudness !== undefined && f.ebur128_loudness !== null) {
        const lufs = f.ebur128_loudness;
        healthPts = lufs >= -26 && lufs <= -14 ? 10 : lufs >= -32 && lufs <= -10 ? 7 : 3;
      }
      audio = Math.round(clamp(aCodecPts + chPts + srPts + healthPts, 0, 100));
    }

    return { video, audio };
  };

  const getQualityTooltip = (f: MediaFile, hasCodec: boolean): string => {
    if (!hasCodec) return "Pending Analysis";
    const { video, audio } = computeVideoAudioScores(f);
    return `Video Score: ${video}% | Audio Score: ${audio}%`;
  };

  const computeGroupAvgVqs = (group: MediaItemDetails[]) => {
    let sum = 0;
    let scoredCount = 0;
    let allDone = true;
    for (let i = 0; i < group.length; i++) {
      const f = group[i].files?.[0];
      if (!f) continue;
      const hasCodec = Boolean(f.video_codec && f.video_codec !== "Unknown");
      if (hasCodec && f.quality_score !== undefined && f.quality_score !== null) {
        sum += f.quality_score;
        scoredCount++;
        if (f.quality_score_done !== 1) allDone = false;
      }
    }
    if (scoredCount === 0) return null;
    const pct = Math.round(sum / scoredCount);
    const isDone = allDone && scoredCount === group.length;
    return { pct, isDone, scoredCount, total: group.length };
  };

  const capitalizeTitle = (title: string): string => {
    if (!title) return "";
    return title
      .toLowerCase()
      .replace(/\b[a-z]/g, char => char.toUpperCase());
  };

  const handleBrowseFolder = async () => {
    try {
      const selected = await invoke<string | null>("select_directory");
      if (selected) {
        setScanPath(selected);
      }
    } catch (e) {
      console.error("Failed to select folder: ", e);
    }
  };
  
  // Metadata edit fields
  const [editTitle, setEditTitle] = useState("");
  const [editOriginalTitle, setEditOriginalTitle] = useState("");
  const [editYear, setEditYear] = useState(2026);
  const [editRuntime, setEditRuntime] = useState(120);
  const [editSynopsis, setEditSynopsis] = useState("");
  const [editRating, setEditRating] = useState(5.0);
  const [editPoster, setEditPoster] = useState("");
  const [editBackdrop, setEditBackdrop] = useState("");
  const [editGenres, setEditGenres] = useState("");
  const [editRtScore, setEditRtScore] = useState("");
  const [editImdbScore, setEditImdbScore] = useState("");
  const [sortBy, setSortBy] = useState("alphabetical");
  const [sortDirection, setSortDirection] = useState<"asc" | "desc">("asc");
  const [manualSearchQuery, setManualSearchQuery] = useState("");
  const [osResults, setOsResults] = useState<any[]>([]);
  const [isSearchingOs, setIsSearchingOs] = useState(false);
  const [downloadingOsId, setDownloadingOsId] = useState<number | null>(null);
  const [isConfirmingDelete, setIsConfirmingDelete] = useState(false);

  // ── Bulk selection state ──────────────────────────────────────────────────
  const [isSelecting, setIsSelecting] = useState(false);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [bulkProgress, setBulkProgress] = useState<{done: number; total: number; label: string} | null>(null);
  const [confirmBulkRemove, setConfirmBulkRemove] = useState(false);

  useEffect(() => {
    setConfirmBulkRemove(false);
  }, [selectedIds, isSelecting]);

  // ── Advanced filter panel state ───────────────────────────────────────────
  const [showFilters, setShowFilters] = useState(false);
  const [filterGenres, setFilterGenres] = useState<Set<string>>(new Set());
  const [filterMinYear, setFilterMinYear] = useState<number>(0);
  const [filterMaxYear, setFilterMaxYear] = useState<number>(0);
  const [filterResolutions, setFilterResolutions] = useState<Set<string>>(new Set());
  const [filterCodecs, setFilterCodecs] = useState<Set<string>>(new Set());
  const [filterMinQuality, setFilterMinQuality] = useState(0);
  const [filterHasSubs, setFilterHasSubs] = useState(false);
  const [filterHasPoster, setFilterHasPoster] = useState(false);

  // ── Derived: all genres present in library ────────────────────────────────
  const allGenres = useMemo(() => {
    const s = new Set<string>();
    items.forEach(d => d.genres?.forEach(g => s.add(g)));
    return [...s].sort();
  }, [items]);

  // ── Derived: year range (loop avoids V8 call-stack limit on 15k+ items) ──
  const [libMinYear, libMaxYear] = useMemo(() => {
    let min = Infinity;
    let max = -Infinity;
    for (let i = 0; i < items.length; i++) {
      const y = items[i].item.year;
      if (y) {
        if (y < min) min = y;
        if (y > max) max = y;
      }
    }
    if (min === Infinity) return [1900, new Date().getFullYear()];
    return [min, max];
  }, [items]);

  // Init year filter range once items load
  useEffect(() => {
    if (items.length > 0 && filterMinYear === 0) {
      setFilterMinYear(libMinYear);
      setFilterMaxYear(libMaxYear);
    }
  }, [libMinYear, libMaxYear, items.length]);

  // Count active filters for badge
  const activeFilterCount = [
    filterGenres.size > 0,
    filterResolutions.size > 0,
    filterCodecs.size > 0,
    filterMinQuality > 0,
    filterHasSubs,
    filterHasPoster,
    filterMinYear > libMinYear || filterMaxYear < libMaxYear,
  ].filter(Boolean).length;

  const clearFilters = useCallback(() => {
    setFilterGenres(new Set());
    setFilterResolutions(new Set());
    setFilterCodecs(new Set());
    setFilterMinQuality(0);
    setFilterHasSubs(false);
    setFilterHasPoster(false);
    setFilterMinYear(libMinYear);
    setFilterMaxYear(libMaxYear);
  }, [libMinYear, libMaxYear]);

  // Shortcut: clear search & filters
  useKeyboardShortcut(keyBindings.clear_search, useCallback(() => {
    setSearchQuery("");
    clearFilters();
  }, [setSearchQuery, clearFilters]));

  // ── Bulk action handler ───────────────────────────────────────────────────
  const handleBulkAction = useCallback(async (action: "rescan" | "quality" | "remove") => {
    const ids = [...selectedIds];
    if (ids.length === 0) return;
    setBulkProgress({ done: 0, total: ids.length, label: action === "rescan" ? "RE-SCANNING" : action === "quality" ? "QUALITY SCORING" : "REMOVING" });
    let done = 0;
    for (const id of ids) {
      try {
        if (action === "rescan") {
          await invoke("refresh_item_metadata", { itemId: id, searchOverride: null });
        } else if (action === "quality") {
          const details = items.find(d => d.item.id === id);
          const fileId = details?.files?.[0]?.id;
          if (fileId) await invoke("enqueue_media_analysis", { mediaFileId: fileId });
        } else if (action === "remove") {
          await deleteItem(id);
        }
      } catch (e) {
        console.error(`Bulk ${action} failed for ${id}:`, e);
      }
      done++;
      setBulkProgress(p => p ? { ...p, done } : null);
    }
    setBulkProgress(null);
    setSelectedIds(new Set());
    setIsSelecting(false);
    if (action !== "remove") fetchItems(true);
    showToast(`Bulk ${action}: ${done}/${ids.length} items processed`, "success");
  }, [selectedIds, items, deleteItem, fetchItems, showToast]);

  const toggleSelect = useCallback((id: string, e: React.MouseEvent) => {
    e.stopPropagation();
    setSelectedIds(prev => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id); else next.add(id);
      return next;
    });
  }, []);

  // Subtitle import fields
  const [subLang, setSubLang] = useState("en");



  useEffect(() => {
    fetchItems();
    
    let active = true;
    let unlistenLib: (() => void) | null = null;
    let unlistenItemUpdated: (() => void) | null = null;
    let unlistenSelect: (() => void) | null = null;
    let unlistenProgress: (() => void) | null = null;
    let libDebounceTimer: ReturnType<typeof setTimeout> | null = null;

    const setupListeners = async () => {
      const unsubLib = await listen("library-updated", () => {
        if (libDebounceTimer) clearTimeout(libDebounceTimer);
        libDebounceTimer = setTimeout(() => {
          fetchItems(true);
        }, 2000);
      });
      const unsubItemUpdated = await listen<string>("library-item-updated", async (event) => {
        const itemId = event.payload;
        if (!itemId) return;
        try {
          const updated = await invoke<MediaItemDetails | null>("get_media_by_id", { id: itemId });
          if (active && updated) {
            useLibraryStore.getState().patchItem(updated);
          }
        } catch (err) {
          console.warn("Failed to patch single media item:", err);
        }
      });
      const unsubSelect = await listen<string>("select-media-item", (event) => {
        const itemId = event.payload;
        const targetItem = useLibraryStore.getState().items.find(i => i.item.id === itemId);
        if (targetItem) {
          handleSelectCard(targetItem);
        }
      });
      const unsubProgress = await listen<{ job_id: string; media_file_id: string; filename: string; progress: number; stage: string }>("analysis-job-progress", (event) => {
        const { media_file_id, progress, stage, filename } = event.payload;
        useAnalysisStore.getState().updateJobProgress(media_file_id, progress, stage, filename);
      });

      if (!active) {
        unsubLib();
        unsubItemUpdated();
        unsubSelect();
        unsubProgress();
      } else {
        unlistenLib = unsubLib;
        unlistenItemUpdated = unsubItemUpdated;
        unlistenSelect = unsubSelect;
        unlistenProgress = unsubProgress;
      }
    };

    setupListeners();

    return () => {
      active = false;
      if (libDebounceTimer) clearTimeout(libDebounceTimer);
      if (unlistenLib) unlistenLib();
      if (unlistenItemUpdated) unlistenItemUpdated();
      if (unlistenSelect) unlistenSelect();
      if (unlistenProgress) unlistenProgress();
    };
  }, [fetchItems]);

  useEffect(() => {
    if (selectedItem?.files?.[0]?.file_path) {
      const targetItemId = selectedItem.item.id;
      const targetFileId = selectedItem.files[0].id;
      invoke("get_video_quality_score", { filePath: selectedItem.files[0].file_path })
        .then((res: any) => {
          setVqsDetails(res);
          // Sync the unified VQS back into the in-memory store & selectedItem so card badge & Inspector always match
          if (res && typeof res.overall === "number") {
            const freshScore = Number(res.overall);
            useLibraryStore.setState((state) => ({
              items: state.items.map((it) =>
                it.item.id === targetItemId
                  ? {
                      ...it,
                      files: it.files.map((f) =>
                        f.id === targetFileId ? { ...f, quality_score: freshScore } : f
                      ),
                    }
                  : it
              ),
            }));
            setSelectedItem((prev) =>
              prev && prev.item.id === targetItemId
                ? {
                    ...prev,
                    files: prev.files.map((f) =>
                      f.id === targetFileId ? { ...f, quality_score: freshScore } : f
                    ),
                  }
                : prev
            );
          }
        })
        .catch((err) => console.warn("VQS eval error:", err));
    } else {
      setVqsDetails(null);
    }
  }, [selectedItem?.item?.id]);

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setSelectedItem(null);
        setIsConfirmingDelete(false);
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, []);

  const areItemDetailsEqual = (a: MediaItemDetails, b: MediaItemDetails): boolean => {
    if (a.item.id !== b.item.id) return false;
    if (a.item.title !== b.item.title) return false;
    if (a.item.original_title !== b.item.original_title) return false;
    if (a.item.year !== b.item.year) return false;
    if (a.item.rating !== b.item.rating) return false;
    if (a.item.runtime !== b.item.runtime) return false;
    if (a.item.synopsis !== b.item.synopsis) return false;
    if (a.item.poster_path !== b.item.poster_path) return false;
    if (a.item.backdrop_path !== b.item.backdrop_path) return false;
    if (a.item.rt_score !== b.item.rt_score) return false;
    if (a.item.imdb_score !== b.item.imdb_score) return false;

    if (a.files.length !== b.files.length) return false;
    for (let i = 0; i < a.files.length; i++) {
      const fA = a.files[i];
      const fB = b.files[i];
      if (fA.id !== fB.id) return false;
      if (fA.quality_score !== fB.quality_score) return false;
      if (fA.quality_score_done !== fB.quality_score_done) return false;
      if (fA.video_codec !== fB.video_codec) return false;
      if (fA.audio_codec !== fB.audio_codec) return false;
      if (fA.resolution !== fB.resolution) return false;
      if (fA.duration !== fB.duration) return false;
      if (fA.ebur128_loudness !== fB.ebur128_loudness) return false;
      if (fA.vmaf_score !== fB.vmaf_score) return false;
    }

    const subALen = a.subtitles?.length || 0;
    const subBLen = b.subtitles?.length || 0;
    if (subALen !== subBLen) return false;
    if (a.subtitles && b.subtitles) {
      for (let i = 0; i < a.subtitles.length; i++) {
        if (a.subtitles[i].id !== b.subtitles[i].id) return false;
        if (a.subtitles[i].language !== b.subtitles[i].language) return false;
      }
    }

    return true;
  };

  useEffect(() => {
    if (selectedItem) {
      const updated = items.find((item) => item.item.id === selectedItem.item.id);
      if (updated) {
        if (!areItemDetailsEqual(selectedItem, updated)) {
          setSelectedItem(updated);
        }
      } else {
        setSelectedItem(null);
      }
    }
  }, [items, selectedItem]);

  const handleSelectCard = (details: MediaItemDetails) => {
    setSelectedItem(details);
    setEditTitle(details.item.title);
    setEditOriginalTitle(details.item.original_title || "");
    setEditYear(details.item.year || 2026);
    setEditRuntime(details.item.runtime);
    setEditSynopsis(details.item.synopsis || "");
    setEditRating(details.item.rating || 5.0);
    setEditPoster(details.item.poster_path || "");
    setEditBackdrop(details.item.backdrop_path || "");
    setEditGenres(details.genres.join(", "));
    setEditTags((details.tags || []).join(", "));
    setEditDirectors((details.directors || []).join(", "));
    setEditActors((details.actors || []).join(", "));
    setEditRtScore(details.item.rt_score || "");
    setEditImdbScore(details.item.imdb_score || "");
    setManualSearchQuery("");
    setIsConfirmingDelete(false);
  };

  const handleSaveMetadata = async () => {
    if (!selectedItem) return;
    const updated: MediaItemDetails = {
      ...selectedItem,
      item: {
        ...selectedItem.item,
        title: editTitle,
        original_title: editOriginalTitle,
        year: editYear,
        runtime: editRuntime,
        synopsis: editSynopsis,
        rating: editRating,
        poster_path: editPoster || undefined,
        backdrop_path: editBackdrop || undefined,
        rt_score: editRtScore || undefined,
        imdb_score: editImdbScore || undefined,
      },
      genres: editGenres.split(",").map((g) => g.trim()).filter((g) => g !== ""),
      tags: (() => {
        const dirs = editDirectors.split(",").map((d) => d.trim()).filter((d) => d !== "");
        let t = editTags.split(",").map((tag) => tag.trim()).filter((tag) => tag !== "");
        if (dirs.some(d => d.toLowerCase().includes("walt disney"))) {
          if (!t.includes("Animation")) {
            t.push("Animation");
          }
        }
        return t;
      })(),
      directors: editDirectors.split(",").map((d) => d.trim()).filter((d) => d !== ""),
      actors: editActors.split(",").map((a) => a.trim()).filter((a) => a !== ""),
    };
    await saveMetadata(updated);
    setSelectedItem(updated);
    showToast("Metadata updated successfully!", "success");
  };

  const handleImportSubtitle = async () => {
    if (!selectedItem) return;
    try {
      
      // 1. Open native Finder file selector
      const pickedPath = await invoke<string | null>("select_subtitle_file");
      if (!pickedPath) return; // User cancelled

      // 2. Import subtitle file
      await invoke("import_subtitle", { 
        mediaItemId: selectedItem.item.id,
        language: subLang,
        subtitleType: "external",
        filePath: pickedPath 
      });
      showToast(`Subtitle file (${subLang.toUpperCase()}) imported!`, "success");
      // Refresh items
      await fetchItems();
    } catch (e) {
      showToast(`Import failed: ${e}`, "error");
    }
  };

  const handleSearchOpenSubtitles = async () => {
    if (!selectedItem) return;
    setIsSearchingOs(true);
    setOsResults([]);
    try {
      
      const results = await invoke<any[]>("search_opensubtitles", { itemId: selectedItem.item.id });
      setOsResults(results);
      if (results.length === 0) {
        showToast("No subtitles found on OpenSubtitles for this item.", "info");
      }
    } catch (e) {
      console.error("OpenSubtitles search failed:", e);
      showToast(`Search failed: ${e}`, "error");
    } finally {
      setIsSearchingOs(false);
    }
  };

  const handleAutoPickBestSubtitle = async (language: "en" | "fr") => {
    if (!selectedItem) return;
    setIsSearchingOs(true);
    try {
      const msg = await invoke<string>("auto_download_best_subtitle", {
        mediaItemId: selectedItem.item.id,
        language,
      });
      showToast(msg, "success");
      await fetchItems(true);
      const updated = useLibraryStore.getState().items.find(i => i.item.id === selectedItem.item.id);
      if (updated) setSelectedItem(updated);
    } catch (e) {
      showToast(`Auto-pick failed: ${e}`, "error");
    } finally {
      setIsSearchingOs(false);
    }
  };

  const handleDownloadOpenSubtitles = async (fileId: number, language: string) => {
    if (!selectedItem) return;
    setDownloadingOsId(fileId);
    try {
      
      await invoke("download_opensubtitles", {
        mediaItemId: selectedItem.item.id,
        fileId,
        language
      });
      showToast(`Successfully downloaded and imported ${language.toUpperCase()} subtitle track!`, "success");
      
      // Refresh library list
      await fetchItems(true);
      
      // Update selected item detail with the newly fetched database state
      const updated = useLibraryStore.getState().items.find(i => i.item.id === selectedItem.item.id);
      if (updated) {
        setSelectedItem(updated);
      }
      
      // Remove downloaded item from search results
      setOsResults(prev => prev.filter(r => r.file_id !== fileId));
    } catch (e) {
      console.error("OpenSubtitles download failed:", e);
      showToast(`Download failed: ${e}`, "error");
    } finally {
      setDownloadingOsId(null);
    }
  };

  const handleScan = async () => {
    let path = scanPath;
    if (!path) {
      try {
        const selected = await invoke<string | null>("select_directory");
        if (selected) {
          setScanPath(selected);
          path = selected;
        } else {
          return; // user cancelled selection silently
        }
      } catch (e) {
        console.error("Failed to select folder: ", e);
        showToast("Failed to open directory selection window", "error");
        return;
      }
    }
    try {
      await scanLibrary(path);
    } catch (e) {
      showToast(`Scan failed: ${e}`, "error");
    }
  };

  const handleStopScan = async () => {
    try {
      await invoke("stop_scan");
    } catch (e) {
      console.error("Failed to stop scan:", e);
    }
  };

  const getShowName = (title: string) => {
    const match = title.match(/^(.*?) - S\d{2}E\d{2}/i);
    if (match) {
      return match[1].trim();
    }
    return title;
  };

  const getSeasonNumber = (title: string): number => {
    const match = title.match(/S(\d{1,3})\s*E\d{1,4}/i) || title.match(/\b(\d{1,2})x\d{1,4}\b/i);
    if (match) {
      return parseInt(match[1], 10);
    }
    return 1;
  };

  const getEpisodeNumber = (title: string): number => {
    const match =
      title.match(/S\d{1,3}\s*E(\d{1,4})/i) ||
      title.match(/\b\d{1,2}x(\d{1,4})\b/i) ||
      title.match(/\b(?:ep(?:isode)?\.?|e)\s*(\d{1,4})\b/i);
    if (match) {
      return parseInt(match[1], 10);
    }
    return Number.MAX_SAFE_INTEGER;
  };

  // Defer search input so typing stays responsive even across 15,000+ items
  const deferredSearchQuery = useDeferredValue(searchQuery);

  const troubledCount = useMemo(() => items.filter(isTroubledItem).length, [items]);

  // If the user was viewing "Troubled" and all troubled items are fixed/removed, auto-switch back to "All"
  useEffect(() => {
    if (selectedTab === TROUBLED_TAB_ID && troubledCount === 0) {
      setSelectedTab("All");
    }
  }, [selectedTab, troubledCount]);

  // Filter items based on search query, tab filter, AND advanced filter panel (memoized)
  const filteredItems = useMemo(() => {
    const q = deferredSearchQuery.toLowerCase();
    return items.filter((details) => {
      const titleMatch =
        !q ||
        details.item.title.toLowerCase().includes(q) ||
        Boolean(details.item.original_title && details.item.original_title.toLowerCase().includes(q));

      if (!titleMatch) return false;

      if (!matchesLibraryFilter(details, selectedTab, libraryFilters)) {
        return false;
      }

      // Advanced filters
      if (filterGenres.size > 0) {
        const itemGenres = new Set(details.genres || []);
        const hasMatch = [...filterGenres].some(g => itemGenres.has(g));
        if (!hasMatch) return false;
      }
      if ((filterMinYear > libMinYear || filterMaxYear < libMaxYear) && filterMinYear > 0 && filterMaxYear > 0) {
        const y = details.item.year || 0;
        if (y < filterMinYear || y > filterMaxYear) return false;
      }
      if (filterResolutions.size > 0) {
        const res = details.files?.[0]?.resolution || "";
        const normalized = res.includes("2160") || res.includes("4K") ? "4K"
          : res.includes("1080") ? "1080p"
          : res.includes("720") ? "720p" : "SD";
        if (!filterResolutions.has(normalized)) return false;
      }
      if (filterCodecs.size > 0) {
        const codec = (details.files?.[0]?.video_codec || "").toLowerCase();
        const normalized = codec.includes("hevc") || codec.includes("h265") ? "H.265"
          : codec.includes("avc") || codec.includes("h264") ? "H.264"
          : codec.includes("av1") ? "AV1"
          : codec.includes("vp9") ? "VP9" : "Other";
        if (!filterCodecs.has(normalized)) return false;
      }
      if (filterMinQuality > 0) {
        const qScore = details.files?.[0]?.quality_score || 0;
        if (qScore < filterMinQuality) return false;
      }
      if (filterHasSubs && !(details.subtitles && details.subtitles.length > 0)) return false;
      if (filterHasPoster) {
        const poster = details.item.poster_path;
        const hasPoster = Boolean(poster && poster.trim().length > 0);
        if (!hasPoster) return false;
      }

      return true;
    });
  }, [
    items,
    deferredSearchQuery,
    selectedTab,
    libraryFilters,
    filterGenres,
    filterMinYear,
    filterMaxYear,
    libMinYear,
    libMaxYear,
    filterResolutions,
    filterCodecs,
    filterMinQuality,
    filterHasSubs,
    filterHasPoster,
  ]);

  const sortedFilteredItems = useMemo(() => {
    const numOrder = sortDirection === "desc" ? 1 : -1;
    const alphaOrder = sortDirection === "asc" ? 1 : -1;

    return [...filteredItems].sort((a, b) => {
      if (sortBy === "alphabetical") {
        return a.item.title.localeCompare(b.item.title) * alphaOrder;
      }
      if (sortBy === "quality_score") {
        const qA = a.files?.[0]?.quality_score ?? 0;
        const qB = b.files?.[0]?.quality_score ?? 0;
        return (qB - qA) * numOrder;
      }
      if (sortBy === "imdb_score") {
        const imdbA = parseFloat(a.item.imdb_score || "0");
        const imdbB = parseFloat(b.item.imdb_score || "0");
        return (imdbB - imdbA) * numOrder;
      }
      if (sortBy === "rotten_tomatoes") {
        const rtA = parseInt(a.item.rt_score?.replace("%", "") || "0");
        const rtB = parseInt(b.item.rt_score?.replace("%", "") || "0");
        return (rtB - rtA) * numOrder;
      }
      if (sortBy === "duration") {
        const durA = a.item.runtime ?? 0;
        const durB = b.item.runtime ?? 0;
        return (durB - durA) * numOrder;
      }
      if (sortBy === "release_date") {
        const yA = a.item.year ?? 0;
        const yB = b.item.year ?? 0;
        if (yA !== yB) return (yB - yA) * numOrder;
        return a.item.title.localeCompare(b.item.title) * alphaOrder;
      }
      return 0;
    });
  }, [filteredItems, sortBy, sortDirection]);

  // Single-pass grouped & sorted render list for flat/All tabs (avoids re-sorting in JSX)
  const sortedRenderList = useMemo(() => {
    const renderList: (MediaItemDetails | { isShowFolder: true; showName: string; episodes: MediaItemDetails[] })[] = [];
    const groupedEpisodes: { [showName: string]: MediaItemDetails[] } = {};

    filteredItems.forEach((details) => {
      if (details.item.media_type === "Episode") {
        const showName = getShowName(details.item.title);
        if (!groupedEpisodes[showName]) {
          groupedEpisodes[showName] = [];
        }
        groupedEpisodes[showName].push(details);
      } else {
        renderList.push(details);
      }
    });

    Object.keys(groupedEpisodes).forEach((showName) => {
      renderList.push({
        isShowFolder: true,
        showName,
        episodes: groupedEpisodes[showName],
      });
    });

    const numOrder = sortDirection === "desc" ? 1 : -1;
    const alphaOrder = sortDirection === "asc" ? 1 : -1;

    const getQuality = (x: MediaItemDetails | { isShowFolder: true; showName: string; episodes: MediaItemDetails[] }) => {
      if ("isShowFolder" in x) {
        const scores = x.episodes.map((e) => e.files?.[0]?.quality_score).filter((s): s is number => s !== undefined && s !== null);
        return scores.length === 0 ? 0 : scores.reduce((sum, s) => sum + s, 0) / scores.length;
      }
      return x.files?.[0]?.quality_score ?? 0;
    };

    const getRT = (x: MediaItemDetails | { isShowFolder: true; showName: string; episodes: MediaItemDetails[] }) => {
      if ("isShowFolder" in x) {
        const scores = x.episodes.map((e) => parseInt(e.item.rt_score?.replace("%", "") || "0")).filter((s) => s > 0);
        return scores.length === 0 ? 0 : scores.reduce((sum, s) => sum + s, 0) / scores.length;
      }
      return parseInt(x.item.rt_score?.replace("%", "") || "0");
    };

    const getIMDb = (x: MediaItemDetails | { isShowFolder: true; showName: string; episodes: MediaItemDetails[] }) => {
      if ("isShowFolder" in x) {
        const scores = x.episodes.map((e) => parseFloat(e.item.imdb_score || "0")).filter((s) => s > 0);
        return scores.length === 0 ? 0 : scores.reduce((sum, s) => sum + s, 0) / scores.length;
      }
      return parseFloat(x.item.imdb_score || "0");
    };

    const getDur = (x: MediaItemDetails | { isShowFolder: true; showName: string; episodes: MediaItemDetails[] }) => {
      if ("isShowFolder" in x) {
        const runtimes = x.episodes.map((e) => e.item.runtime).filter((r) => r > 0);
        return runtimes.length === 0 ? 0 : runtimes.reduce((sum, s) => sum + s, 0) / runtimes.length;
      }
      return x.item.runtime ?? 0;
    };

    const getYear = (x: MediaItemDetails | { isShowFolder: true; showName: string; episodes: MediaItemDetails[] }) => {
      if ("isShowFolder" in x) {
        const years = x.episodes.map((e) => e.item.year).filter((y): y is number => y !== undefined && y !== null);
        return years.length === 0 ? 0 : Math.max(...years);
      }
      return x.item.year ?? 0;
    };

    const getTitleStr = (x: MediaItemDetails | { isShowFolder: true; showName: string; episodes: MediaItemDetails[] }) => {
      return "isShowFolder" in x ? x.showName : x.item.title;
    };

    return renderList.sort((a, b) => {
      if (sortBy === "alphabetical") {
        return getTitleStr(a).localeCompare(getTitleStr(b)) * alphaOrder;
      }
      if (sortBy === "quality_score") {
        return (getQuality(b) - getQuality(a)) * numOrder;
      }
      if (sortBy === "imdb_score") {
        return (getIMDb(b) - getIMDb(a)) * numOrder;
      }
      if (sortBy === "rotten_tomatoes") {
        return (getRT(b) - getRT(a)) * numOrder;
      }
      if (sortBy === "duration") {
        return (getDur(b) - getDur(a)) * numOrder;
      }
      if (sortBy === "release_date") {
        if (getYear(b) !== getYear(a)) {
          return (getYear(b) - getYear(a)) * numOrder;
        }
        return getTitleStr(a).localeCompare(getTitleStr(b)) * alphaOrder;
      }
      return 0;
    });
  }, [filteredItems, sortBy, sortDirection]);

  const visibleLibraryTabs = useMemo(() => {
    const enabled = libraryFilters.filter((f) => f.enabled);
    const tabs = enabled.map((f) => ({ id: f.id, label: f.label }));
    if (troubledCount > 0) {
      tabs.push({ id: TROUBLED_TAB_ID, label: `Troubled (${troubledCount})` });
    }
    return tabs;
  }, [libraryFilters, troubledCount]);

  const getPosterUrl = (path?: string) => {
    if (!path) return "";
    if (path.startsWith("http://") || path.startsWith("https://")) {
      return path;
    }
    return convertFileSrc(path);
  };

  const getFallbackPosterUrl = (_itemId: string) => {
    return "/no_poster_black.svg";
  };

  return (
    <div className="flex-1 h-screen flex bg-background text-gray-200 font-mono overflow-hidden relative">
      {/* MAIN CONTAINER */}
      <div className="flex-1 flex flex-col justify-between p-6 overflow-hidden">
        {/* TOP BAR / CONTROLS */}
        <div className="space-y-4">
          <div className="flex justify-between items-center border-b border-gray-800 pb-3">
            <span className="text-sm font-bold tracking-widest text-accent flex items-center space-x-2">
              <Film size={16} />
              <span>THE LIBRARY</span>
            </span>
            <div className="flex items-center space-x-3">
              <div className="relative flex items-center">
                <input
                  type="text"
                  placeholder="Scan directory path..."
                  value={scanPath}
                  onChange={(e) => setScanPath(e.target.value)}
                  className="bg-gray-900 border border-gray-800 rounded px-3 py-1 pr-8 text-xs w-64 focus:outline-none focus:border-accent"
                />
                <button
                  onClick={handleBrowseFolder}
                  className="absolute right-2 text-gray-500 hover:text-accent focus:outline-none"
                  title="Browse Folder"
                >
                  <FolderOpen size={14} />
                </button>
              </div>
              <button
                onClick={handleScan}
                disabled={isScanning}
                className="bg-accent text-background text-xs font-bold rounded px-4 py-1 hover:bg-cyan-400 transition-colors"
              >
                {isScanning ? "SCANNING..." : "SCAN LIBRARY"}
              </button>
            </div>
          </div>

          {/* SEARCH & FILTERS ROW */}
          <div className="flex space-x-2 items-center">
            <div className="flex-1 relative">
              <Search className="absolute left-3 top-2.5 text-gray-500" size={16} />
              <input type="text" placeholder="Search collection assets..."
                value={searchQuery} onChange={(e) => setSearchQuery(e.target.value)}
                className="w-full bg-gray-900 border border-gray-800 rounded-lg pl-10 pr-4 py-2 text-xs focus:outline-none focus:border-accent" />
              {searchQuery && (
                <button onClick={() => setSearchQuery("")}
                  className="absolute right-3 top-2.5 text-gray-500 hover:text-gray-200">
                  <X size={14} />
                </button>
              )}
            </div>

            {/* FILTERS toggle */}
            <button onClick={() => setShowFilters(p => !p)}
              className={`flex items-center space-x-1.5 text-xs font-bold px-3 py-2 rounded-lg border transition-all ${
                showFilters || activeFilterCount > 0
                  ? "bg-accent/15 text-accent border-accent/30"
                  : "bg-gray-900 border-gray-800 text-gray-400 hover:text-gray-200"
              }`}>
              <SlidersHorizontal size={14} />
              <span>FILTERS</span>
              {activeFilterCount > 0 && (
                <span className="bg-accent text-background text-[9px] font-black px-1.5 py-0.5 rounded-full">
                  {activeFilterCount}
                </span>
              )}
              {showFilters ? <ChevronUp size={12} /> : <ChevronDown size={12} />}
            </button>

            {/* Sort Dropdown */}
            <div className="flex items-center space-x-2 shrink-0 bg-gray-900 border border-gray-800 rounded-lg px-3 py-2 text-xs focus-within:border-accent">
              <span className="text-gray-500 text-[10px] tracking-widest font-extrabold uppercase">SORT:</span>
              <select value={sortBy} onChange={(e) => setSortBy(e.target.value)}
                className="bg-transparent text-gray-200 focus:outline-none cursor-pointer font-sans">
                <option value="alphabetical" className="bg-gray-950 text-gray-200">Alphabetical</option>
                <option value="quality_score" className="bg-gray-950 text-gray-200">Quality Score</option>
                <option value="imdb_score" className="bg-gray-950 text-gray-200">IMDb Score</option>
                <option value="rotten_tomatoes" className="bg-gray-950 text-gray-200">Rotten Tomatoes</option>
                <option value="duration" className="bg-gray-950 text-gray-200">Duration</option>
                <option value="release_date" className="bg-gray-950 text-gray-200">Release Date</option>
              </select>
            </div>

            {/* Sort Direction */}
            <button onClick={() => setSortDirection(prev => prev === "asc" ? "desc" : "asc")}
              className="bg-gray-900 border border-gray-800 rounded-lg p-2.5 hover:border-accent hover:text-accent transition-colors flex items-center justify-center shrink-0 text-gray-400"
              title={sortDirection === "asc" ? "Sort Ascending" : "Sort Descending"}>
              {sortDirection === "asc" ? <ArrowUp size={14} /> : <ArrowDown size={14} />}
            </button>

            {/* SELECT MODE toggle */}
            <button onClick={() => { setIsSelecting(p => !p); setSelectedIds(new Set()); }}
              className={`flex items-center space-x-1.5 text-xs font-bold px-3 py-2 rounded-lg border transition-all ${
                isSelecting ? "bg-accent/15 text-accent border-accent/30" : "bg-gray-900 border-gray-800 text-gray-400 hover:text-gray-200"
              }`}>
              {isSelecting ? <CheckSquare size={14} /> : <Square size={14} />}
              <span>SELECT</span>
            </button>
          </div>

          {/* ADVANCED FILTER PANEL */}
          {showFilters && (
            <div className="bg-gray-900/80 border border-gray-800 rounded-lg p-4 space-y-4 animate-in fade-in duration-200">
              <div className="flex justify-between items-center">
                <span className="text-[10px] font-bold text-accent uppercase tracking-widest">Advanced Filters</span>
                <div className="flex items-center space-x-2">
                  {activeFilterCount > 0 && (
                    <button onClick={clearFilters}
                      className="text-[10px] font-bold text-rose-400 hover:text-rose-300 flex items-center space-x-1">
                      <X size={10} /><span>CLEAR ALL</span>
                    </button>
                  )}
                  <span className="text-[9px] text-gray-600">{filteredItems.length} of {items.length} shown</span>
                </div>
              </div>

              <div className="grid grid-cols-2 md:grid-cols-3 xl:grid-cols-4 gap-4 text-[10px]">
                {/* Genres */}
                <div className="space-y-1.5 col-span-2">
                  <p className="font-bold text-gray-500 uppercase tracking-wider">Genres</p>
                  <div className="flex flex-wrap gap-1.5 max-h-20 overflow-y-auto pr-1">
                    {allGenres.slice(0, 30).map(g => (
                      <button key={g} onClick={() => setFilterGenres(prev => {
                        const next = new Set(prev);
                        if (next.has(g)) next.delete(g); else next.add(g);
                        return next;
                      })} className={`px-2 py-0.5 rounded border text-[9px] font-bold transition-all ${
                        filterGenres.has(g)
                          ? "bg-accent/20 border-accent/40 text-accent"
                          : "bg-gray-800 border-gray-700 text-gray-400 hover:text-gray-200"
                      }`}>{g}</button>
                    ))}
                  </div>
                </div>

                {/* Year Range */}
                <div className="space-y-1.5">
                  <p className="font-bold text-gray-500 uppercase tracking-wider">Year Range</p>
                  <div className="flex items-center space-x-2">
                    <input type="number" value={filterMinYear} min={libMinYear} max={filterMaxYear}
                      onChange={e => setFilterMinYear(parseInt(e.target.value) || libMinYear)}
                      className="w-20 bg-gray-800 border border-gray-700 rounded px-2 py-1 text-[10px] text-gray-200 focus:outline-none focus:border-accent" />
                    <span className="text-gray-600">–</span>
                    <input type="number" value={filterMaxYear} min={filterMinYear} max={libMaxYear}
                      onChange={e => setFilterMaxYear(parseInt(e.target.value) || libMaxYear)}
                      className="w-20 bg-gray-800 border border-gray-700 rounded px-2 py-1 text-[10px] text-gray-200 focus:outline-none focus:border-accent" />
                  </div>
                </div>

                {/* Resolution */}
                <div className="space-y-1.5">
                  <p className="font-bold text-gray-500 uppercase tracking-wider">Resolution</p>
                  <div className="space-y-1">
                    {["4K", "1080p", "720p", "SD"].map(r => (
                      <label key={r} className="flex items-center space-x-2 cursor-pointer">
                        <input type="checkbox" checked={filterResolutions.has(r)}
                          onChange={() => setFilterResolutions(prev => {
                            const next = new Set(prev);
                            if (next.has(r)) next.delete(r); else next.add(r);
                            return next;
                          })} className="accent-cyan-400" />
                        <span className={filterResolutions.has(r) ? "text-accent font-bold" : "text-gray-400"}>{r}</span>
                      </label>
                    ))}
                  </div>
                </div>

                {/* Codec */}
                <div className="space-y-1.5">
                  <p className="font-bold text-gray-500 uppercase tracking-wider">Video Codec</p>
                  <div className="space-y-1">
                    {["H.264", "H.265", "AV1", "VP9", "Other"].map(c => (
                      <label key={c} className="flex items-center space-x-2 cursor-pointer">
                        <input type="checkbox" checked={filterCodecs.has(c)}
                          onChange={() => setFilterCodecs(prev => {
                            const next = new Set(prev);
                            if (next.has(c)) next.delete(c); else next.add(c);
                            return next;
                          })} className="accent-cyan-400" />
                        <span className={filterCodecs.has(c) ? "text-accent font-bold" : "text-gray-400"}>{c}</span>
                      </label>
                    ))}
                  </div>
                </div>

                {/* Quality Score */}
                <div className="space-y-1.5">
                  <p className="font-bold text-gray-500 uppercase tracking-wider">Min Quality Score</p>
                  <div className="flex items-center space-x-2">
                    <input type="range" min={0} max={100} step={5} value={filterMinQuality}
                      onChange={e => setFilterMinQuality(parseInt(e.target.value))}
                      className="flex-1 accent-cyan-400 h-1" />
                    <span className="text-accent font-bold w-8 text-right">{filterMinQuality}</span>
                  </div>
                  {filterMinQuality > 0 && <p className="text-[9px] text-gray-600">Showing ≥ {filterMinQuality} quality</p>}
                </div>

                {/* Toggles */}
                <div className="space-y-2">
                  <p className="font-bold text-gray-500 uppercase tracking-wider">Attributes</p>
                  <label className="flex items-center space-x-2 cursor-pointer">
                    <input type="checkbox" checked={filterHasSubs}
                      onChange={e => setFilterHasSubs(e.target.checked)} className="accent-cyan-400" />
                    <span className={filterHasSubs ? "text-accent font-bold" : "text-gray-400"}>Has Subtitles</span>
                  </label>
                  <label className="flex items-center space-x-2 cursor-pointer">
                    <input type="checkbox" checked={filterHasPoster}
                      onChange={e => setFilterHasPoster(e.target.checked)} className="accent-cyan-400" />
                    <span className={filterHasPoster ? "text-accent font-bold" : "text-gray-400"}>Has Poster Art</span>
                  </label>
                </div>
              </div>
            </div>
          )}

          {/* BULK ACTION TOOLBAR */}
          {isSelecting && (
            <div className="flex items-center justify-between bg-gray-900 border border-accent/20 rounded-lg px-4 py-2.5">
              <div className="flex items-center space-x-3">
                <button onClick={() => {
                  const allVisible = sortedFilteredItems.map(d => d.item.id);
                  setSelectedIds(prev => prev.size === allVisible.length ? new Set() : new Set(allVisible));
                }} className="text-[10px] font-bold text-accent hover:text-cyan-300 flex items-center space-x-1.5">
                  <CheckSquare size={12} />
                  <span>{selectedIds.size === sortedFilteredItems.length ? "DESELECT ALL" : "SELECT ALL"}</span>
                </button>
                <span className="text-[10px] text-gray-500 font-bold">
                  {selectedIds.size} / {sortedFilteredItems.length} SELECTED
                </span>
                {bulkProgress && (
                  <span className="text-[10px] text-amber-400 font-bold animate-pulse">
                    {bulkProgress.label}: {bulkProgress.done}/{bulkProgress.total}
                  </span>
                )}
              </div>
              {selectedIds.size > 0 && !bulkProgress && (
                <div className="flex items-center space-x-2">
                  <button onClick={() => handleBulkAction("rescan")}
                    className="flex items-center space-x-1.5 bg-blue-500/10 border border-blue-500/30 text-blue-400 hover:bg-blue-500/20 text-[10px] font-bold px-3 py-1.5 rounded transition-all">
                    <RefreshCw size={11} /><span>RE-SCAN METADATA</span>
                  </button>
                  <button onClick={() => handleBulkAction("quality")}
                    className="flex items-center space-x-1.5 bg-purple-500/10 border border-purple-500/30 text-purple-400 hover:bg-purple-500/20 text-[10px] font-bold px-3 py-1.5 rounded transition-all">
                    <Zap size={11} /><span>QUALITY SCORE</span>
                  </button>
                  {confirmBulkRemove ? (
                    <div className="flex items-center space-x-1.5">
                      <button onClick={() => { setConfirmBulkRemove(false); handleBulkAction("remove"); }}
                        className="flex items-center space-x-1.5 bg-rose-600 hover:bg-rose-500 text-white text-[10px] font-bold px-3 py-1.5 rounded transition-all">
                        <Trash2 size={11} /><span>CONFIRM REMOVE ({selectedIds.size})</span>
                      </button>
                      <button onClick={() => setConfirmBulkRemove(false)}
                        className="bg-gray-800 hover:bg-gray-700 text-gray-300 text-[10px] font-bold px-2.5 py-1.5 rounded transition-all">
                        CANCEL
                      </button>
                    </div>
                  ) : (
                    <button onClick={() => setConfirmBulkRemove(true)}
                      className="flex items-center space-x-1.5 bg-rose-500/10 border border-rose-500/30 text-rose-400 hover:bg-rose-500/20 text-[10px] font-bold px-3 py-1.5 rounded transition-all">
                      <Trash2 size={11} /><span>REMOVE ({selectedIds.size})</span>
                    </button>
                  )}
                </div>
              )}
            </div>
          )}
          <div className="flex space-x-1.5 overflow-x-auto w-full scrollbar-none">
              {visibleLibraryTabs.map((tab) => {
                const isNotFound = tab.id === "Not Found";
                const isTroubled = tab.id === TROUBLED_TAB_ID;
                let btnStyle = "";
                
                if (selectedTab === tab.id) {
                  if (isTroubled) {
                    btnStyle = "bg-red-500/25 text-red-400 border border-red-500/60 font-bold shadow-[0_0_12px_rgba(239,68,68,0.28)]";
                  } else if (isNotFound) {
                    btnStyle = "bg-amber-500/15 text-amber-500 border border-amber-500/30 font-bold shadow-[0_0_10px_rgba(245,158,11,0.15)]";
                  } else {
                    btnStyle = "bg-accent/15 text-accent border border-accent/30 font-bold";
                  }
                } else {
                  if (isTroubled) {
                    btnStyle = "bg-red-950/20 border border-red-500/40 text-red-400/90 hover:text-red-300 hover:bg-red-950/40";
                  } else if (isNotFound) {
                    btnStyle = "bg-amber-950/5 border border-amber-950/20 text-amber-500/60 hover:text-amber-400 hover:bg-amber-950/15";
                  } else {
                    btnStyle = "bg-panel border border-gray-800 text-gray-400 hover:text-gray-200";
                  }
                }

                return (
                  <button
                    key={tab.id}
                    onClick={() => {
                      setSelectedTab(tab.id);
                      setSelectedShow(null);
                      setSelectedSeason(null);
                    }}
                    className={`text-xs px-3 py-2 rounded-lg font-mono transition-all whitespace-nowrap ${btnStyle}`}
                  >
                    {tab.label.toUpperCase()}
                  </button>
                );
              })}
            </div>
          </div>

        {/* SCAN STATUS LOGS OVERLAY */}
        {isScanning && (
          <div className="bg-cyan-950/20 border border-accent/20 rounded-lg p-3 text-xs text-accent mt-3 space-y-2">
            <div className="flex justify-between items-center font-bold">
              <span className="truncate max-w-[70%]">{scanLogs}</span>
              <div className="flex items-center space-x-3">
                <span>{scanProgress}%</span>
                <button
                  onClick={handleStopScan}
                  className="bg-rose-500/20 hover:bg-rose-500/35 text-rose-500 border border-rose-500/30 text-[10px] px-2 py-0.5 rounded font-mono transition-colors focus:outline-none"
                >
                  STOP SCAN
                </button>
              </div>
            </div>
            <div className="w-full bg-gray-900 rounded-full h-1.5 overflow-hidden border border-gray-800">
              <div className="bg-accent h-1.5 transition-all duration-300" style={{ width: `${scanProgress}%` }}></div>
            </div>
          </div>
        )}

        {/* POSTERS GRID */}
        <div className="flex-1 overflow-y-auto mt-4 pr-2">
          {isLoading ? (
            <div className="h-full flex items-center justify-center text-xs text-gray-500">
              Loading library metadata index...
            </div>
          ) : filteredItems.length === 0 ? (
            <div className="h-full flex items-center justify-center text-xs text-gray-600">
              No media items matching filters in this collection.
            </div>
          ) : selectedShow ? (
            (() => {
              // Level 2 / Level 3: Seasons and Episodes drill-down
              // 1. Gather all episodes for this show from all items
              const allShowEpisodes = items.filter(details => details.item.media_type === "Episode" && getShowName(details.item.title) === selectedShow);
              
              // Group episodes of the selected show by Season
              const groupedSeasons: { [seasonNum: number]: MediaItemDetails[] } = {};
              allShowEpisodes.forEach((details) => {
                const sNum = getSeasonNumber(details.item.title);
                if (!groupedSeasons[sNum]) {
                  groupedSeasons[sNum] = [];
                }
                groupedSeasons[sNum].push(details);
              });

              if (selectedSeason !== null) {
                // Render Level 3: Episodes of the selected Season (default: show order E01, E02, E03...)
                const epDir = sortDirection === "asc" ? 1 : -1;
                const numOrder = sortDirection === "desc" ? 1 : -1;
                const seasonEpisodes = [...(groupedSeasons[selectedSeason] || [])].sort((a, b) => {
                  const epDiff = getEpisodeNumber(a.item.title) - getEpisodeNumber(b.item.title);
                  if (sortBy === "alphabetical") {
                    if (epDiff !== 0) return epDiff * epDir;
                    return a.item.title.localeCompare(b.item.title, undefined, { numeric: true }) * epDir;
                  }
                  if (sortBy === "quality_score") {
                    const diff = ((b.files?.[0]?.quality_score ?? 0) - (a.files?.[0]?.quality_score ?? 0)) * numOrder;
                    if (diff !== 0) return diff;
                  } else if (sortBy === "imdb_score") {
                    const diff = (parseFloat(b.item.imdb_score || "0") - parseFloat(a.item.imdb_score || "0")) * numOrder;
                    if (diff !== 0) return diff;
                  } else if (sortBy === "rotten_tomatoes") {
                    const diff = (parseInt(b.item.rt_score?.replace("%", "") || "0") - parseInt(a.item.rt_score?.replace("%", "") || "0")) * numOrder;
                    if (diff !== 0) return diff;
                  } else if (sortBy === "duration") {
                    const diff = ((b.item.runtime ?? 0) - (a.item.runtime ?? 0)) * numOrder;
                    if (diff !== 0) return diff;
                  } else if (sortBy === "release_date") {
                    const diff = ((b.item.year ?? 0) - (a.item.year ?? 0)) * numOrder;
                    if (diff !== 0) return diff;
                  }
                  return epDiff !== 0 ? epDiff : a.item.title.localeCompare(b.item.title, undefined, { numeric: true });
                });
                return (
                  <div className="space-y-4">
                    <div className="flex items-center space-x-3 mb-2">
                      <button
                        onClick={() => setSelectedSeason(null)}
                        className="text-[10px] bg-gray-900 border border-gray-800 text-gray-400 hover:text-accent font-bold px-3 py-1.5 rounded transition-all focus:outline-none flex items-center space-x-1"
                      >
                        <span>←</span> <span>BACK TO SEASONS</span>
                      </button>
                      <span className="text-xs text-gray-500 tracking-wider">
                        {selectedShow.toUpperCase()} &gt; SEASON {selectedSeason}
                      </span>
                    </div>

                    <div className="grid grid-cols-2 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4 py-2">
                      {seasonEpisodes.map((details) => {
                        const isSelected = selectedItem?.item.id === details.item.id;
                        const isZeroDuration = details.item.runtime === 0;
                        const troubledReasons = selectedTab === TROUBLED_TAB_ID ? getTroubledReasons(details) : [];
                        return (
                          <div
                              key={details.item.id}
                              title={troubledReasons.length > 0 ? `Troubled: ${troubledReasons.join(" · ")}` : undefined}
                              onClick={() => isSelecting ? toggleSelect(details.item.id, {} as any) : handleSelectCard(details)}
                              className={`group/card bg-panel border rounded-lg overflow-hidden cursor-pointer hover:scale-[1.02] transition-all duration-200 shadow-lg ${
                                isSelecting && selectedIds.has(details.item.id)
                                  ? "border-accent shadow-[0_0_12px_rgba(6,182,212,0.3)] scale-[1.01]"
                                  : isSelected 
                                    ? "border-accent cyan-glow" 
                                    : (isZeroDuration 
                                        ? "border-2 border-red-500 shadow-[0_0_18px_rgba(239,68,68,0.35)] hover:border-red-400" 
                                        : "border-gray-800 hover:border-gray-600")
                              }`}
                            >
                              <div className="aspect-[2/3] bg-gray-950 flex items-center justify-center relative overflow-hidden">
                                <img
                                  src={(!isZeroDuration && details.item.poster_path) ? getPosterUrl(details.item.poster_path) : getFallbackPosterUrl(details.item.id)}
                                  alt={details.item.title}
                                  className="w-full h-full object-cover"
                                  loading="lazy" decoding="async"
                                />

                                {/* Bulk select checkbox overlay */}
                                {isSelecting && (
                                  <div className={`absolute inset-0 flex items-center justify-center transition-all ${
                                    selectedIds.has(details.item.id) ? "bg-accent/20" : "bg-black/0 hover:bg-black/20"
                                  }`}>
                                    <div className={`w-7 h-7 rounded-full border-2 flex items-center justify-center transition-all ${
                                      selectedIds.has(details.item.id)
                                        ? "bg-accent border-accent text-background"
                                        : "bg-black/50 border-gray-400"
                                    }`}>
                                      {selectedIds.has(details.item.id) && <CheckSquare size={16} />}
                                    </div>
                                  </div>
                                )}
                              
                              {/* Classic Film Toggle Overlay (Top Right) */}
                              <button
                                onClick={async (e) => {
                                  e.stopPropagation();
                                  const isClassic = details.tags.includes("Classic");
                                  let newTags;
                                  if (isClassic) {
                                    newTags = details.tags.filter(t => t !== "Classic");
                                  } else {
                                    newTags = [...details.tags, "Classic"];
                                  }
                                  
                                  try {
                                    const updatedDetails = {
                                      ...details,
                                      tags: newTags,
                                    };
                                    
                                    await saveMetadata(updatedDetails);
                                    showToast(isClassic ? "Removed from Classics" : "Added to Classics", "success");
                                  } catch (err) {
                                    console.error("Failed to toggle classic:", err);
                                  }
                                }}
                                className="absolute top-2 right-8 focus:outline-none transition-transform duration-200 active:scale-75 z-20 drop-shadow-md"
                                title={details.tags.includes("Classic") ? "Remove from Classics" : "Mark as Classic"}
                              >
                                <Film 
                                  size={15} 
                                  className={details.tags.includes("Classic") ? "text-cyan-400 fill-cyan-400 hover:text-cyan-500" : "text-gray-400 hover:text-cyan-400"}
                                />
                              </button>

                              {/* Favorites Star Toggle Overlay (Top Right) */}
                              <button
                                onClick={async (e) => {
                                  e.stopPropagation();
                                  const isFav = details.tags.includes("Favorites");
                                  let newTags;
                                  if (isFav) {
                                    newTags = details.tags.filter(t => t !== "Favorites");
                                  } else {
                                    newTags = [...details.tags, "Favorites"];
                                  }
                                  
                                  try {
                                    const updatedDetails = {
                                      ...details,
                                      tags: newTags,
                                    };
                                    
                                    await saveMetadata(updatedDetails);
                                    showToast(isFav ? "Removed from Favorites" : "Added to Favorites", "success");
                                  } catch (err) {
                                    console.error("Failed to toggle favorite:", err);
                                  }
                                }}
                                className="absolute top-2 right-2 focus:outline-none transition-transform duration-200 active:scale-75 z-20 drop-shadow-md"
                                title={details.tags.includes("Favorites") ? "Remove from Favorites" : "Mark as Favorite"}
                              >
                                <Star 
                                  size={15} 
                                  className={details.tags.includes("Favorites") ? "text-yellow-400 fill-yellow-400 hover:text-yellow-500" : "text-gray-400 hover:text-yellow-400"}
                                />
                              </button>

                              {/* Rating Badges Overlay (Top Right, stacked vertically below the Star button) */}
                              <div className="absolute top-8 right-2 flex flex-col space-y-1 items-end z-20">
                                {details.item.imdb_score && (
                                  <span className="bg-black/90 border border-yellow-500/30 text-yellow-400 font-extrabold px-1.5 rounded text-[9.5px] font-sans tracking-tight shrink-0 shadow-lg flex items-center justify-center h-[20px]">
                                    IMDb {details.item.imdb_score}
                                  </span>
                                )}
                                {details.item.rt_score && (
                                  <span className="bg-black/90 border border-red-500/30 text-red-400 font-extrabold px-1.5 rounded text-[9.5px] font-sans tracking-tight shrink-0 shadow-lg flex items-center justify-center space-x-0.5 h-[20px]">
                                    <span className="text-[11px] leading-none">🍅</span>
                                    <span className="leading-none">{details.item.rt_score}</span>
                                  </span>
                                )}
                              </div>

                              {/* Overlaid Tag Badges (Top Left) */}
                              <div className="absolute top-2 left-2 flex flex-col space-y-1 items-start z-20">
                                {isZeroDuration && (
                                  <div className="text-[8px] px-1.5 py-0.5 rounded tracking-wider font-extrabold uppercase bg-red-600/90 text-white border border-red-400/20 shadow-md">
                                    0 DURATION
                                  </div>
                                )}
                                {details.tags && details.tags.map((tag) => {
                                  if (tag === "Favorites") return null;
                                  let tagStyle = "bg-accent/90 text-white border border-accent/20";
                                  if (tag === "Animation") tagStyle = "bg-violet-600/90 text-white border border-violet-400/20";
                                  else if (tag === "Shorts") tagStyle = "bg-teal-600/90 text-white border border-teal-400/20";
                                  else if (tag === "Documentary") tagStyle = "bg-amber-600/90 text-white border border-amber-400/20";
                                  return (
                                    <div key={tag} className={`text-[8px] px-1.5 py-0.5 rounded tracking-wider font-extrabold uppercase ${tagStyle}`}>
                                      {tag}
                                    </div>
                                  );
                                })}
                                {details.files && details.files[0] && details.files[0].quality_score !== undefined && details.files[0].quality_score !== null && (() => {
                                  const f = details.files[0];
                                  const hasCodec = Boolean(f.video_codec && f.video_codec !== "Unknown");
                                  const isDone = f.quality_score_done === 1;
                                  const pct = Math.round(f.quality_score!);
                                  return (
                                    <div
                                      title={getQualityTooltip(f, hasCodec)}
                                      className={`text-[8.5px] px-1.5 py-0.5 rounded tracking-wider font-extrabold flex items-center space-x-1 border ${isDone ? "shadow" : ""} ${getQualityBadgeClass(pct, isDone, hasCodec)}`}
                                    >
                                      <Crown size={8} className="fill-current" />
                                      <span>{hasCodec ? `${isDone ? "" : "~"}${pct}%` : "-"}</span>
                                    </div>
                                  );
                                })()}
                              </div>

                              {/* Troubled Reason Hover Overlay (visible when browsing the Troubled filter) */}
                          {troubledReasons.length > 0 && (
                            <div className="absolute inset-x-0 bottom-0 bg-red-950/95 border-t border-red-500/60 p-2 z-30 opacity-0 group-hover/card:opacity-100 transition-opacity duration-200 pointer-events-none">
                              <div className="text-[8px] font-extrabold uppercase tracking-wider text-red-300 mb-0.5">
                                WHY IT'S TROUBLED
                              </div>
                              <ul className="space-y-0.5 text-[9px] text-red-100 font-sans leading-tight">
                                {troubledReasons.map((reason, idx) => (
                                  <li key={idx}>• {reason}</li>
                                ))}
                              </ul>
                            </div>
                          )}

                          {/* Live Background Analysis Progress Bar Overlay */}
                              {details.files && details.files[0] && activeProgress[details.files[0].id] && activeProgress[details.files[0].id].progress < 100 && (
                                <div className="absolute bottom-0 inset-x-0 bg-black/90 p-1.5 z-20 border-t border-amber-500/40 font-mono text-[8px] flex flex-col space-y-1">
                                  <div className="flex justify-between items-center text-amber-300 font-extrabold">
                                    <span className="truncate max-w-[120px]">{activeProgress[details.files[0].id].stage}</span>
                                    <span>{activeProgress[details.files[0].id].progress}%</span>
                                  </div>
                                  <div className="w-full bg-gray-800 rounded-full h-1 overflow-hidden">
                                    <div 
                                      className="bg-gradient-to-r from-amber-500 to-yellow-300 h-full rounded-full transition-all duration-300"
                                      style={{ width: `${activeProgress[details.files[0].id].progress}%` }}
                                    />
                                  </div>
                                </div>
                              )}
                            </div>
                            <div className="p-3 space-y-1">
                              <div className="text-xs font-bold text-gray-200 truncate">{capitalizeTitle(details.item.title)}</div>
                              <div className="flex justify-between items-center text-[10px] text-gray-500">
                                <div className="flex items-center space-x-1.5 min-w-0">
                                  <span className="shrink-0">{details.item.year || "Unknown"}</span>
                                  {details.subtitles && details.subtitles.length > 0 && (
                                    <div className="flex items-center space-x-0.5 overflow-hidden">
                                      {details.subtitles.some(s => s.language === "en") && (
                                        <span className="text-[7.5px] font-extrabold px-1 rounded bg-emerald-600/90 text-white tracking-widest leading-none py-[2px] border border-emerald-400/20 shrink-0" title="English Subtitles Available">EN</span>
                                      )}
                                      {details.subtitles.some(s => s.language === "fr") && (
                                        <span className="text-[7.5px] font-extrabold px-1 rounded bg-violet-600/90 text-white tracking-widest leading-none py-[2px] border border-violet-400/20 shrink-0" title="French Subtitles Available">FR</span>
                                      )}
                                      {(() => {
                                        const otherSubs = details.subtitles
                                          .filter(s => s.language !== "en" && s.language !== "fr")
                                          .map(s => s.language.toUpperCase());
                                        if (otherSubs.length > 0) {
                                          const uniqueOthers = Array.from(new Set(otherSubs));
                                          return (
                                            <span 
                                              className="text-[7.5px] font-extrabold px-1 rounded bg-slate-700/90 text-white leading-none py-[2px] border border-slate-600/20 cursor-pointer shrink-0"
                                              title={uniqueOthers.join(", ")}
                                            >
                                              +
                                            </span>
                                          );
                                        }
                                        return null;
                                      })()}
                                    </div>
                                  )}
                                </div>
                                <span className={`text-[8.5px] font-mono tracking-tighter bg-gray-950 px-1 py-0.5 rounded border shrink-0 ${isZeroDuration ? "text-red-400 border-red-950/50 font-bold shadow-[0_0_8px_rgba(239,68,68,0.25)]" : "text-gray-400 border-gray-900"}`}>{formatRuntime(details.item.runtime)}</span>
                              </div>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                );
              }

              // Level 2: Seasons of the selected Show
              const seasonNums = Object.keys(groupedSeasons).map(Number).sort((a, b) => a - b);
              return (
                <div className="space-y-4">
                  <div className="flex items-center space-x-3 mb-2">
                    <button
                      onClick={() => setSelectedShow(null)}
                      className="text-[10px] bg-gray-900 border border-gray-800 text-gray-400 hover:text-accent font-bold px-3 py-1.5 rounded transition-all focus:outline-none flex items-center space-x-1"
                    >
                      <span>←</span> <span>BACK TO TV SHOWS</span>
                    </button>
                    <span className="text-xs font-bold text-accent tracking-widest">{selectedShow.toUpperCase()}</span>
                  </div>

                  <div className="grid grid-cols-2 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4 py-2">
                    {seasonNums.map((sNum) => {
                      const seasonGroup = groupedSeasons[sNum];
                      const posterItem = seasonGroup.find(item => item.item.poster_path && item.item.runtime > 0) || seasonGroup.find(item => item.item.poster_path) || seasonGroup[0];
                      const isZeroDuration = seasonGroup.every(item => item.item.runtime === 0);
                      
                      return (
                        <div
                          key={sNum}
                          onClick={() => setSelectedSeason(sNum)}
                          className="bg-panel border border-gray-800 hover:border-accent/40 rounded-lg overflow-hidden cursor-pointer hover:scale-[1.02] transition-all duration-200 shadow-lg"
                        >
                          <div className="aspect-[2/3] bg-gray-950 flex items-center justify-center relative overflow-hidden">
                            <img
                              src={(!isZeroDuration && posterItem.item.poster_path) ? getPosterUrl(posterItem.item.poster_path) : getFallbackPosterUrl(posterItem.item.id)}
                              alt={`Season ${sNum}`}
                              className="w-full h-full object-cover"
                              loading="lazy" decoding="async"
                            />
                             <div className="absolute top-2 left-2 text-[9px] bg-accent/80 px-1.5 py-0.5 rounded text-background tracking-wider font-extrabold shadow border border-accent/20">
                               SEASON {sNum}
                             </div>

                             {/* Classic Film Toggle Overlay (Top Right) */}
                             <button
                               onClick={async (e) => {
                                 e.stopPropagation();
                                 const isClassic = seasonGroup.some(details => details.tags.includes("Classic"));
                                 try {
                                   
                                   for (const details of seasonGroup) {
                                     const alreadyClassic = details.tags.includes("Classic");
                                     let newTags;
                                     if (isClassic && alreadyClassic) {
                                       newTags = details.tags.filter(t => t !== "Classic");
                                     } else if (!isClassic && !alreadyClassic) {
                                       newTags = [...details.tags, "Classic"];
                                     } else {
                                       continue;
                                     }
                                     const updatedDetails = { ...details, tags: newTags };
                                     await invoke("save_media", { details: updatedDetails });
                                   }
                                   await fetchItems(true);
                                   showToast(isClassic ? "Removed Season from Classics" : "Added Season to Classics", "success");
                                 } catch (err) {
                                   console.error("Failed to toggle classic for season:", err);
                                 }
                               }}
                               className="absolute top-2 right-8 focus:outline-none transition-transform duration-200 active:scale-75 z-20 drop-shadow-md"
                               title={seasonGroup.some(details => details.tags.includes("Classic")) ? "Remove Season from Classics" : "Mark Season as Classic"}
                             >
                               <Film 
                                 size={15} 
                                 className={seasonGroup.some(details => details.tags.includes("Classic")) ? "text-cyan-400 fill-cyan-400 hover:text-cyan-500" : "text-gray-400 hover:text-cyan-400"}
                               />
                             </button>

                             {/* Favorites Star Toggle Overlay (Top Right) */}
                             <button
                               onClick={async (e) => {
                                 e.stopPropagation();
                                 const isFav = seasonGroup.some(details => details.tags.includes("Favorites"));
                                 try {
                                   
                                   for (const details of seasonGroup) {
                                     const alreadyFav = details.tags.includes("Favorites");
                                     let newTags;
                                     if (isFav && alreadyFav) {
                                       newTags = details.tags.filter(t => t !== "Favorites");
                                     } else if (!isFav && !alreadyFav) {
                                       newTags = [...details.tags, "Favorites"];
                                     } else {
                                       continue;
                                     }
                                     const updatedDetails = { ...details, tags: newTags };
                                     await invoke("save_media", { details: updatedDetails });
                                   }
                                   await fetchItems(true);
                                   showToast(isFav ? "Removed Season from Favorites" : "Added Season to Favorites", "success");
                                 } catch (err) {
                                   console.error("Failed to toggle favorite for season:", err);
                                 }
                               }}
                               className="absolute top-2 right-2 focus:outline-none transition-transform duration-200 active:scale-75 z-20 drop-shadow-md"
                               title={seasonGroup.some(details => details.tags.includes("Favorites")) ? "Remove Season from Favorites" : "Mark Season as Favorite"}
                             >
                               <Star 
                                 size={15} 
                                 className={seasonGroup.some(details => details.tags.includes("Favorites")) ? "text-yellow-400 fill-yellow-400 hover:text-yellow-500" : "text-gray-400 hover:text-yellow-400"}
                               />
                             </button>
                           </div>
                          <div className="p-3 space-y-1">
                            <div className="text-xs font-bold text-gray-200 truncate">Season {sNum}</div>
                            <div className="flex justify-between items-center text-[10px] text-accent">
                              <span className="font-bold tracking-wider font-mono">{seasonGroup.length} {seasonGroup.length === 1 ? "EPISODE" : "EPISODES"}</span>
                            </div>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                </div>
              );
            })()
          ) : selectedTab === "TV show" ? (
            (() => {
              // Level 1 TV Shows list for "TV show" Tab (Only TV Show folder cards)
              const groupedShows: { [showName: string]: MediaItemDetails[] } = {};
              sortedFilteredItems.forEach((details) => {
                const showName = getShowName(details.item.title);
                if (!groupedShows[showName]) {
                  groupedShows[showName] = [];
                }
                groupedShows[showName].push(details);
              });

              const showNames = Object.keys(groupedShows).sort((a, b) => {
                const numOrder = sortDirection === "desc" ? 1 : -1;
                const alphaOrder = sortDirection === "asc" ? 1 : -1;
                const groupA = groupedShows[a];
                const groupB = groupedShows[b];
                
                if (sortBy === "alphabetical") {
                  return a.localeCompare(b) * alphaOrder;
                }
                if (sortBy === "quality_score") {
                  const getAvgQ = (g: any[]) => g.reduce((sum, item) => sum + (item.files?.[0]?.quality_score ?? 0), 0) / g.length;
                  return (getAvgQ(groupB) - getAvgQ(groupA)) * numOrder;
                }
                if (sortBy === "imdb_score") {
                  const getAvgIMDb = (g: any[]) => g.reduce((sum, item) => sum + parseFloat(item.item.imdb_score || "0"), 0) / g.length;
                  return (getAvgIMDb(groupB) - getAvgIMDb(groupA)) * numOrder;
                }
                if (sortBy === "rotten_tomatoes") {
                  const getAvgRT = (g: any[]) => g.reduce((sum, item) => sum + parseInt(item.item.rt_score?.replace("%", "") || "0"), 0) / g.length;
                  return (getAvgRT(groupB) - getAvgRT(groupA)) * numOrder;
                }
                if (sortBy === "duration") {
                  const getAvgDur = (g: any[]) => g.reduce((sum, item) => sum + (item.item.runtime ?? 0), 0) / g.length;
                  return (getAvgDur(groupB) - getAvgDur(groupA)) * numOrder;
                }
                if (sortBy === "release_date") {
                  const getNewestYear = (g: any[]) => Math.max(...g.map(item => item.item.year ?? 0));
                  return (getNewestYear(groupB) - getNewestYear(groupA)) * numOrder;
                }
                return 0;
              });
              return (
                <div className="grid grid-cols-2 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4 py-2">
                  {showNames.map((showName) => {
                    const group = groupedShows[showName];
                    const firstItem = group[0];
                    const posterItem = group.find(item => item.item.poster_path && item.item.runtime > 0) || group.find(item => item.item.poster_path) || firstItem;
                    const posterPath = posterItem ? posterItem.item.poster_path : undefined;
                    const isZeroDuration = group.every(item => item.item.runtime === 0);
                    
                    return (
                      <div
                        key={showName}
                        onClick={() => { setSelectedShow(showName); setSelectedSeason(null); }}
                        className="bg-panel border border-gray-800 hover:border-accent/40 rounded-lg overflow-hidden cursor-pointer hover:scale-[1.02] transition-all duration-200 shadow-lg"
                      >
                        <div className="aspect-[2/3] bg-gray-950 flex items-center justify-center relative overflow-hidden">
                          <img
                            src={(!isZeroDuration && posterPath) ? getPosterUrl(posterPath) : getFallbackPosterUrl(showName)}
                            alt={showName}
                            className="w-full h-full object-cover"
                            loading="lazy" decoding="async"
                          />
                          <div className="absolute top-2 left-2 flex flex-col space-y-1 items-start z-20">
                            <div className="text-[9px] bg-accent/80 px-1.5 py-0.5 rounded text-background tracking-wider font-extrabold shadow border border-accent/20">
                              TV SHOW
                            </div>
                            {(() => {
                              const avg = computeGroupAvgVqs(group);
                              if (!avg) return null;
                              return (
                                <div
                                  title={`Average VQS: ${avg.pct}% (${getQualityTierLabel(avg.pct)}) across ${avg.scoredCount}/${avg.total} episodes`}
                                  className={`text-[8.5px] px-1.5 py-0.5 rounded tracking-wider font-extrabold flex items-center space-x-1 border ${avg.isDone ? "shadow" : ""} ${getQualityBadgeClass(avg.pct, avg.isDone, true)}`}
                                >
                                  <Crown size={8} className="fill-current" />
                                  <span>{avg.isDone ? "" : "~"}{avg.pct}%</span>
                                </div>
                              );
                            })()}
                          </div>

                          {/* Classic Film Toggle Overlay (Top Right) */}
                          <button
                            onClick={async (e) => {
                              e.stopPropagation();
                              const isClassic = group.some(details => details.tags.includes("Classic"));
                              try {
                                
                                for (const details of group) {
                                  const alreadyClassic = details.tags.includes("Classic");
                                  let newTags;
                                  if (isClassic && alreadyClassic) {
                                    newTags = details.tags.filter(t => t !== "Classic");
                                  } else if (!isClassic && !alreadyClassic) {
                                    newTags = [...details.tags, "Classic"];
                                  } else {
                                    continue;
                                  }
                                  const updatedDetails = { ...details, tags: newTags };
                                  await invoke("save_media", { details: updatedDetails });
                                }
                                await fetchItems(true);
                                showToast(isClassic ? "Removed Show from Classics" : "Added Show to Classics", "success");
                              } catch (err) {
                                console.error("Failed to toggle classic for show:", err);
                              }
                            }}
                            className="absolute top-2 right-8 focus:outline-none transition-transform duration-200 active:scale-75 z-20 drop-shadow-md"
                            title={group.some(details => details.tags.includes("Classic")) ? "Remove Show from Classics" : "Mark Show as Classic"}
                          >
                            <Film 
                              size={15} 
                              className={group.some(details => details.tags.includes("Classic")) ? "text-cyan-400 fill-cyan-400 hover:text-cyan-500" : "text-gray-400 hover:text-cyan-400"}
                            />
                          </button>

                          {/* Favorites Star Toggle Overlay (Top Right) */}
                          <button
                            onClick={async (e) => {
                              e.stopPropagation();
                              const isFav = group.some(details => details.tags.includes("Favorites"));
                              try {
                                
                                for (const details of group) {
                                  const alreadyFav = details.tags.includes("Favorites");
                                  let newTags;
                                  if (isFav && alreadyFav) {
                                    newTags = details.tags.filter(t => t !== "Favorites");
                                  } else if (!isFav && !alreadyFav) {
                                    newTags = [...details.tags, "Favorites"];
                                  } else {
                                    continue;
                                  }
                                  const updatedDetails = { ...details, tags: newTags };
                                  await invoke("save_media", { details: updatedDetails });
                                }
                                await fetchItems(true);
                                showToast(isFav ? "Removed Show from Favorites" : "Added Show to Favorites", "success");
                              } catch (err) {
                                console.error("Failed to toggle favorite for show:", err);
                              }
                            }}
                            className="absolute top-2 right-2 focus:outline-none transition-transform duration-200 active:scale-75 z-20 drop-shadow-md"
                            title={group.some(details => details.tags.includes("Favorites")) ? "Remove Show from Favorites" : "Mark Show as Favorite"}
                          >
                            <Star 
                              size={15} 
                              className={group.some(details => details.tags.includes("Favorites")) ? "text-yellow-400 fill-yellow-400 hover:text-yellow-500" : "text-gray-400 hover:text-yellow-400"}
                            />
                          </button>
                        </div>
                        <div className="p-3 space-y-1">
                          <div className="text-xs font-bold text-gray-200 truncate">{showName}</div>
                          <div className="flex justify-between items-center text-[10px] text-accent">
                            <span className="font-bold tracking-wider font-mono">{group.length} {group.length === 1 ? "EPISODE" : "EPISODES"}</span>
                          </div>
                        </div>
                      </div>
                    );
                  })}
                </div>
              );
            })()
          ) : (
            // Flat grid of items for other tabs (AND "All" tab, with TV show folder cards substituted)
            <div className="grid grid-cols-2 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-4 py-2">
              {sortedRenderList.map((entry) => {
                if ("isShowFolder" in entry) {
                  // Render TV Show Folder Card in "All" view
                  const group = entry.episodes;
                  const firstItem = group[0];
                  const posterItem = group.find(item => item.item.poster_path && item.item.runtime > 0) || group.find(item => item.item.poster_path) || firstItem;
                  const posterPath = posterItem ? posterItem.item.poster_path : undefined;
                  const isZeroDuration = group.every(item => item.item.runtime === 0);

                  return (
                    <div
                      key={entry.showName}
                      onClick={() => { setSelectedShow(entry.showName); setSelectedSeason(null); }}
                      className="media-card-opt bg-panel border border-gray-800 hover:border-accent/40 rounded-lg overflow-hidden cursor-pointer hover:scale-[1.02] transition-all duration-200 shadow-lg"
                    >
                          <div className="aspect-[2/3] bg-gray-950 flex items-center justify-center relative overflow-hidden">
                            <img
                              src={(!isZeroDuration && posterPath) ? getPosterUrl(posterPath) : getFallbackPosterUrl(entry.showName)}
                              alt={entry.showName}
                              className="w-full h-full object-cover"
                              loading="lazy" decoding="async"
                            />
                            <div className="absolute top-2 left-2 flex flex-col space-y-1 items-start z-20">
                              <div className="text-[9px] bg-accent/80 px-1.5 py-0.5 rounded text-background tracking-wider font-extrabold shadow border border-accent/20">
                                TV SHOW
                              </div>
                              {(() => {
                                const avg = computeGroupAvgVqs(group);
                                if (!avg) return null;
                                return (
                                  <div
                                    title={`Average VQS: ${avg.pct}% (${getQualityTierLabel(avg.pct)}) across ${avg.scoredCount}/${avg.total} episodes`}
                                    className={`text-[8.5px] px-1.5 py-0.5 rounded tracking-wider font-extrabold flex items-center space-x-1 border ${avg.isDone ? "shadow" : ""} ${getQualityBadgeClass(avg.pct, avg.isDone, true)}`}
                                  >
                                    <Crown size={8} className="fill-current" />
                                    <span>{avg.isDone ? "" : "~"}{avg.pct}%</span>
                                  </div>
                                );
                              })()}
                            </div>

                            {/* Classic Film Toggle Overlay (Top Right) */}
                            <button
                              onClick={async (e) => {
                                e.stopPropagation();
                                const isClassic = group.some(details => details.tags.includes("Classic"));
                                try {
                                  
                                  for (const details of group) {
                                    const alreadyClassic = details.tags.includes("Classic");
                                    let newTags;
                                    if (isClassic && alreadyClassic) {
                                      newTags = details.tags.filter(t => t !== "Classic");
                                    } else if (!isClassic && !alreadyClassic) {
                                      newTags = [...details.tags, "Classic"];
                                    } else {
                                      continue;
                                    }
                                    const updatedDetails = { ...details, tags: newTags };
                                    await invoke("save_media", { details: updatedDetails });
                                  }
                                  await fetchItems(true);
                                  showToast(isClassic ? "Removed Show from Classics" : "Added Show to Classics", "success");
                                } catch (err) {
                                  console.error("Failed to toggle classic for show:", err);
                                }
                              }}
                              className="absolute top-2 right-8 focus:outline-none transition-transform duration-200 active:scale-75 z-20 drop-shadow-md"
                              title={group.some(details => details.tags.includes("Classic")) ? "Remove Show from Classics" : "Mark Show as Classic"}
                            >
                              <Film 
                                size={15} 
                                className={group.some(details => details.tags.includes("Classic")) ? "text-cyan-400 fill-cyan-400 hover:text-cyan-500" : "text-gray-400 hover:text-cyan-400"}
                              />
                            </button>

                            {/* Favorites Star Toggle Overlay (Top Right) */}
                            <button
                              onClick={async (e) => {
                                e.stopPropagation();
                                const isFav = group.some(details => details.tags.includes("Favorites"));
                                try {
                                  
                                  for (const details of group) {
                                    const alreadyFav = details.tags.includes("Favorites");
                                    let newTags;
                                    if (isFav && alreadyFav) {
                                      newTags = details.tags.filter(t => t !== "Favorites");
                                    } else if (!isFav && !alreadyFav) {
                                      newTags = [...details.tags, "Favorites"];
                                    } else {
                                      continue;
                                    }
                                    const updatedDetails = { ...details, tags: newTags };
                                    await invoke("save_media", { details: updatedDetails });
                                  }
                                  await fetchItems(true);
                                  showToast(isFav ? "Removed Show from Favorites" : "Added Show to Favorites", "success");
                                } catch (err) {
                                  console.error("Failed to toggle favorite for show:", err);
                                }
                              }}
                              className="absolute top-2 right-2 focus:outline-none transition-transform duration-200 active:scale-75 z-20 drop-shadow-md"
                              title={group.some(details => details.tags.includes("Favorites")) ? "Remove Show from Favorites" : "Mark Show as Favorite"}
                            >
                              <Star 
                                size={15} 
                                className={group.some(details => details.tags.includes("Favorites")) ? "text-yellow-400 fill-yellow-400 hover:text-yellow-500" : "text-gray-400 hover:text-yellow-400"}
                              />
                            </button>
                          </div>
                          <div className="p-3 space-y-1">
                            <div className="text-xs font-bold text-gray-200 truncate">{entry.showName}</div>
                            <div className="flex justify-between items-center text-[10px] text-accent">
                              <span className="font-bold tracking-wider font-mono">{group.length} {group.length === 1 ? "EPISODE" : "EPISODES"}</span>
                            </div>
                          </div>
                        </div>
                      );
                    }

                    // Render Standard card (e.g. Movies, Bumpers)
                    const details = entry;
                    const isSelected = selectedItem?.item.id === details.item.id;
                    const isZeroDuration = details.item.runtime === 0;
                    const troubledReasons = selectedTab === TROUBLED_TAB_ID ? getTroubledReasons(details) : [];
                    return (
                      <div
                        key={details.item.id}
                        title={troubledReasons.length > 0 ? `Troubled: ${troubledReasons.join(" · ")}` : undefined}
                        onClick={() => isSelecting ? toggleSelect(details.item.id, {} as any) : handleSelectCard(details)}
                        className={`group/card media-card-opt bg-panel border rounded-lg overflow-hidden cursor-pointer hover:scale-[1.02] transition-all duration-200 shadow-lg ${
                          isSelecting && selectedIds.has(details.item.id)
                            ? "border-accent shadow-[0_0_12px_rgba(6,182,212,0.3)] scale-[1.01]"
                            : isSelected 
                              ? "border-accent cyan-glow" 
                              : (isZeroDuration 
                                  ? "border-2 border-red-500 shadow-[0_0_18px_rgba(239,68,68,0.35)] hover:border-red-400" 
                                  : "border-gray-800 hover:border-gray-600")
                        }`}
                      >
                        <div className="aspect-[2/3] bg-gray-950 flex items-center justify-center relative overflow-hidden">
                          <img
                            src={(!isZeroDuration && details.item.poster_path) ? getPosterUrl(details.item.poster_path) : getFallbackPosterUrl(details.item.id)}
                            alt={details.item.title}
                            className="w-full h-full object-cover"
                            loading="lazy" decoding="async"
                          />

                          {/* Bulk select checkbox overlay */}
                          {isSelecting && (
                            <div className={`absolute inset-0 flex items-center justify-center transition-all ${
                              selectedIds.has(details.item.id) ? "bg-accent/20" : "bg-black/0 hover:bg-black/20"
                            }`}>
                              <div className={`w-7 h-7 rounded-full border-2 flex items-center justify-center transition-all ${
                                selectedIds.has(details.item.id)
                                  ? "bg-accent border-accent text-background"
                                  : "bg-black/50 border-gray-400"
                              }`}>
                                {selectedIds.has(details.item.id) && <CheckSquare size={16} />}
                              </div>
                            </div>
                          )}

                          {/* Classic Film Toggle Overlay (Top Right) */}
                          <button
                            onClick={async (e) => {
                              e.stopPropagation();
                              const isClassic = details.tags.includes("Classic");
                              let newTags;
                              if (isClassic) {
                                newTags = details.tags.filter(t => t !== "Classic");
                              } else {
                                newTags = [...details.tags, "Classic"];
                              }
                              
                              try {
                                const updatedDetails = {
                                  ...details,
                                  tags: newTags,
                                };
                                
                                await saveMetadata(updatedDetails);
                                showToast(isClassic ? "Removed from Classics" : "Added to Classics", "success");
                              } catch (err) {
                                console.error("Failed to toggle classic:", err);
                              }
                            }}
                            className="absolute top-2 right-8 focus:outline-none transition-transform duration-200 active:scale-75 z-20 drop-shadow-md"
                            title={details.tags.includes("Classic") ? "Remove from Classics" : "Mark as Classic"}
                          >
                            <Film 
                              size={15} 
                              className={details.tags.includes("Classic") ? "text-cyan-400 fill-cyan-400 hover:text-cyan-500" : "text-gray-400 hover:text-cyan-400"}
                            />
                          </button>

                          {/* Favorites Star Toggle Overlay (Top Right) */}
                          <button
                            onClick={async (e) => {
                              e.stopPropagation();
                              const isFav = details.tags.includes("Favorites");
                              let newTags;
                              if (isFav) {
                                newTags = details.tags.filter(t => t !== "Favorites");
                              } else {
                                newTags = [...details.tags, "Favorites"];
                              }
                              
                              try {
                                const updatedDetails = {
                                  ...details,
                                  tags: newTags,
                                };
                                
                                await saveMetadata(updatedDetails);
                                showToast(isFav ? "Removed from Favorites" : "Added to Favorites", "success");
                              } catch (err) {
                                console.error("Failed to toggle favorite:", err);
                              }
                            }}
                            className="absolute top-2 right-2 focus:outline-none transition-transform duration-200 active:scale-75 z-20 drop-shadow-md"
                            title={details.tags.includes("Favorites") ? "Remove from Favorites" : "Mark as Favorite"}
                          >
                            <Star 
                              size={15} 
                              className={details.tags.includes("Favorites") ? "text-yellow-400 fill-yellow-400 hover:text-yellow-500" : "text-gray-400 hover:text-yellow-400"}
                            />
                          </button>

                          {/* Rating Badges Overlay (Top Right, stacked vertically below the Star button) */}
                          <div className="absolute top-8 right-2 flex flex-col space-y-1 items-end z-20">
                            {details.item.imdb_score && (
                              <span className="bg-black/90 border border-yellow-500/30 text-yellow-400 font-extrabold px-1.5 rounded text-[9.5px] font-sans tracking-tight shrink-0 shadow-lg flex items-center justify-center h-[20px]">
                                IMDb {details.item.imdb_score}
                              </span>
                            )}
                            {details.item.rt_score && (
                              <span className="bg-black/90 border border-red-500/30 text-red-400 font-extrabold px-1.5 rounded text-[9.5px] font-sans tracking-tight shrink-0 shadow-lg flex items-center justify-center space-x-0.5 h-[20px]">
                                <span className="text-[11px] leading-none">🍅</span>
                                <span className="leading-none">{details.item.rt_score}</span>
                              </span>
                            )}
                          </div>

                          {/* Overlaid Tag Badges (Top Left) */}
                          <div className="absolute top-2 left-2 flex flex-col space-y-1 items-start z-20">
                            {/* File Type & Container Badge */}
                            {details.files && details.files[0] && (
                              <div className="text-[8px] px-1.5 py-0.5 rounded tracking-wider font-extrabold uppercase bg-black/90 text-cyan-300 border border-cyan-400/30 shadow-lg flex items-center space-x-1 font-mono">
                                <span>{details.files[0].file_path.split('.').pop()?.toUpperCase() || 'FILE'}</span>
                                {details.files[0].video_codec && details.files[0].video_codec !== 'Unknown' && (
                                  <span className="text-gray-400 font-normal">| {details.files[0].video_codec.toUpperCase()}</span>
                                )}
                              </div>
                            )}
                            {isZeroDuration && (
                              <div className="text-[8px] px-1.5 py-0.5 rounded tracking-wider font-extrabold uppercase bg-red-600/90 text-white border border-red-400/20 shadow-md">
                                0 DURATION
                              </div>
                            )}
                            {details.tags && details.tags.map((tag) => {
                              if (tag === "Favorites") return null;
                              let tagStyle = "bg-accent/90 text-white border border-accent/20";
                              if (tag === "Animation") tagStyle = "bg-violet-600/90 text-white border border-violet-400/20";
                              else if (tag === "Shorts") tagStyle = "bg-teal-600/90 text-white border border-teal-400/20";
                              else if (tag === "Documentary") tagStyle = "bg-amber-600/90 text-white border border-amber-400/20";
                              return (
                                <div key={tag} className={`text-[8px] px-1.5 py-0.5 rounded tracking-wider font-extrabold uppercase ${tagStyle}`}>
                                  {tag}
                                </div>
                              );
                            })}
                            {details.files && details.files[0] && details.files[0].quality_score !== undefined && details.files[0].quality_score !== null && (() => {
                              const f = details.files[0];
                              const hasCodec = Boolean(f.video_codec && f.video_codec !== "Unknown");
                              const isDone = f.quality_score_done === 1;
                              const pct = Math.round(f.quality_score!);
                              return (
                                <div
                                  title={getQualityTooltip(f, hasCodec)}
                                  className={`text-[8.5px] px-1.5 py-0.5 rounded tracking-wider font-extrabold flex items-center space-x-1 border ${isDone ? "shadow" : ""} ${getQualityBadgeClass(pct, isDone, hasCodec)}`}
                                >
                                  <Crown size={8} className="fill-current" />
                                  <span>{hasCodec ? `${isDone ? "" : "~"}${pct}%` : "-"}</span>
                                </div>
                              );
                            })()}
                          </div>

                          {/* Troubled Reason Hover Overlay (visible when browsing the Troubled filter) */}
                          {troubledReasons.length > 0 && (
                            <div className="absolute inset-x-0 bottom-0 bg-red-950/95 border-t border-red-500/60 p-2 z-30 opacity-0 group-hover/card:opacity-100 transition-opacity duration-200 pointer-events-none">
                              <div className="text-[8px] font-extrabold uppercase tracking-wider text-red-300 mb-0.5">
                                WHY IT'S TROUBLED
                              </div>
                              <ul className="space-y-0.5 text-[9px] text-red-100 font-sans leading-tight">
                                {troubledReasons.map((reason, idx) => (
                                  <li key={idx}>• {reason}</li>
                                ))}
                              </ul>
                            </div>
                          )}

                          {/* Live Background Analysis Progress Bar Overlay */}
                          {details.files && details.files[0] && activeProgress[details.files[0].id] && activeProgress[details.files[0].id].progress < 100 && (
                            <div className="absolute bottom-0 inset-x-0 bg-black/90 p-1.5 z-20 border-t border-amber-500/40 font-mono text-[8px] flex flex-col space-y-1">
                              <div className="flex justify-between items-center text-amber-300 font-extrabold">
                                <span className="truncate max-w-[120px]">{activeProgress[details.files[0].id].stage}</span>
                                <span>{activeProgress[details.files[0].id].progress}%</span>
                              </div>
                              <div className="w-full bg-gray-800 rounded-full h-1 overflow-hidden">
                                <div 
                                  className="bg-gradient-to-r from-amber-500 to-yellow-300 h-full rounded-full transition-all duration-300"
                                  style={{ width: `${activeProgress[details.files[0].id].progress}%` }}
                                />
                              </div>
                            </div>
                          )}
                        </div>
                        <div className="p-3 space-y-1">
                          <div className="text-xs font-bold text-gray-200 truncate">{capitalizeTitle(details.item.title)}</div>
                          <div className="flex justify-between items-center text-[10px] text-gray-500">
                            <div className="flex items-center space-x-1.5 min-w-0">
                              <span className="shrink-0">{details.item.year || "Unknown"}</span>
                              {details.subtitles && details.subtitles.length > 0 && (
                                <div className="flex items-center space-x-0.5 overflow-hidden">
                                  {details.subtitles.some(s => s.language === "en") && (
                                    <span className="text-[7.5px] font-extrabold px-1 rounded bg-emerald-600/90 text-white tracking-widest leading-none py-[2px] border border-emerald-400/20 shrink-0" title="English Subtitles Available">EN</span>
                                  )}
                                  {details.subtitles.some(s => s.language === "fr") && (
                                    <span className="text-[7.5px] font-extrabold px-1 rounded bg-violet-600/90 text-white tracking-widest leading-none py-[2px] border border-violet-400/20 shrink-0" title="French Subtitles Available">FR</span>
                                  )}
                                  {(() => {
                                    const otherSubs = details.subtitles
                                      .filter(s => s.language !== "en" && s.language !== "fr")
                                      .map(s => s.language.toUpperCase());
                                    if (otherSubs.length > 0) {
                                      const uniqueOthers = Array.from(new Set(otherSubs));
                                      return (
                                        <span 
                                          className="text-[7.5px] font-extrabold px-1 rounded bg-slate-700/90 text-white leading-none py-[2px] border border-slate-600/20 cursor-pointer shrink-0"
                                          title={uniqueOthers.join(", ")}
                                        >
                                          +
                                        </span>
                                      );
                                    }
                                    return null;
                                  })()}
                                </div>
                              )}
                            </div>
                            <span className={`text-[8.5px] font-mono tracking-tighter bg-gray-950 px-1 py-0.5 rounded border shrink-0 ${isZeroDuration ? "text-red-400 border-red-950/50 font-bold shadow-[0_0_8px_rgba(239,68,68,0.25)]" : "text-gray-400 border-gray-900"}`}>{formatRuntime(details.item.runtime)}</span>
                          </div>
                        </div>
                      </div>
                    );
                  })}
                </div>
          )}
        </div>
      </div>

      {/* METADATA INSPECTOR BACKDROP OVERLAY */}
      {selectedItem && (
        <div 
          onClick={() => setSelectedItem(null)}
          className="absolute inset-0 bg-black/40 z-20 backdrop-blur-[1px] transition-all duration-300 cursor-pointer"
        />
      )}

      {/* METADATA SIDE EDIT PANEL */}
      <div 
        className={`absolute right-0 top-0 h-full bg-panel/80 backdrop-blur-md flex flex-col justify-between transition-all duration-300 z-30 shadow-2xl border-l border-gray-800/40 ${
          selectedItem ? "w-96 p-6 opacity-100" : "w-0 p-0 overflow-hidden opacity-0 pointer-events-none"
        }`}
      >
        {selectedItem && (
          <div className="flex flex-col h-full justify-between overflow-y-auto pr-1">
            <div className="space-y-5">
              <div className="flex justify-between items-center border-b border-gray-800 pb-3">
                <span className="text-xs font-bold tracking-widest text-accent">METADATA INSPECTOR</span>
                <button 
                  onClick={() => setSelectedItem(null)}
                  className="text-gray-500 hover:text-gray-200 text-xs font-bold"
                >
                  CLOSE
                </button>
              </div>

              {/* Poster Preview & Edit Option */}
              <div className="relative group rounded-lg overflow-hidden border border-gray-800 bg-gray-950 aspect-[2/3] max-w-[140px] mx-auto flex items-center justify-center shadow-lg">
                {editPoster ? (
                  <img
                    src={getPosterUrl(editPoster)}
                    alt="Poster Preview"
                    className="w-full h-full object-cover"
                  />
                ) : (
                  <div className="flex flex-col items-center justify-center text-gray-700 space-y-1 p-4 text-center">
                    <Film size={24} />
                    <span className="text-[9px] text-gray-500">NO POSTER</span>
                  </div>
                )}
                <button
                  onClick={async () => {
                    try {
                      
                      const customPosterPath = await invoke<string | null>("select_custom_poster");
                      if (customPosterPath) {
                        setEditPoster(customPosterPath);
                        const updatedDetails = {
                          ...selectedItem,
                          item: {
                            ...selectedItem.item,
                            poster_path: customPosterPath,
                          }
                        };
                        setSelectedItem(updatedDetails);
                        await invoke("save_media", { details: updatedDetails });
                        await fetchItems(true);
                      }
                    } catch (err) {
                      showToast(`Failed to select custom poster: ${err}`, "error");
                    }
                  }}
                  className="absolute inset-0 bg-black/75 opacity-0 group-hover:opacity-100 transition-opacity duration-200 flex flex-col items-center justify-center text-white space-y-1 cursor-pointer focus:outline-none"
                  title="Change Poster Image"
                >
                  <Upload size={18} className="text-accent" />
                  <span className="text-[9px] font-bold tracking-widest">CHANGE ART</span>
                </button>
              </div>

              {/* Editable Fields */}
              <div className="space-y-4 text-xs">
                <div className="space-y-1.5">
                  <label className="text-[10px] text-gray-500 tracking-wider">ORIGINAL TITLE</label>
                  <input
                    type="text"
                    value={editOriginalTitle}
                    onChange={(e) => setEditOriginalTitle(e.target.value)}
                    className="w-full bg-gray-900 border border-gray-800 rounded px-2.5 py-1.5 focus:outline-none focus:border-accent text-gray-200 font-sans"
                  />
                </div>

                <div className="space-y-1.5">
                  <label className="text-[10px] text-gray-500 tracking-wider">POSTER IMAGE (URL OR PATH)</label>
                  <input
                    type="text"
                    value={editPoster}
                    onChange={(e) => setEditPoster(e.target.value)}
                    className="w-full bg-gray-900 border border-gray-800 rounded px-2.5 py-1.5 focus:outline-none focus:border-accent text-gray-200"
                  />
                </div>



                <div className="space-y-1.5">
                  <label className="text-[10px] text-gray-500 tracking-wider">GENRES (COMMA-SEPARATED)</label>
                  <input
                    type="text"
                    value={editGenres}
                    onChange={(e) => setEditGenres(e.target.value)}
                    className="w-full bg-gray-900 border border-gray-800 rounded px-2.5 py-1.5 focus:outline-none focus:border-accent text-gray-200"
                  />
                </div>

                <div className="space-y-1.5">
                  <label className="text-[10px] text-gray-500 tracking-wider">DIRECTOR(S) (COMMA-SEPARATED)</label>
                  <input
                    type="text"
                    value={editDirectors}
                    onChange={(e) => setEditDirectors(e.target.value)}
                    className="w-full bg-gray-900 border border-gray-800 rounded px-2.5 py-1.5 focus:outline-none focus:border-accent text-gray-200"
                  />
                </div>

                <div className="space-y-1.5">
                  <label className="text-[10px] text-gray-500 tracking-wider">CAST / ACTORS (COMMA-SEPARATED)</label>
                  <input
                    type="text"
                    value={editActors}
                    onChange={(e) => setEditActors(e.target.value)}
                    className="w-full bg-gray-900 border border-gray-800 rounded px-2.5 py-1.5 focus:outline-none focus:border-accent text-gray-200"
                  />
                </div>

                <div className="space-y-1.5">
                  <label className="text-[10px] text-gray-500 tracking-wider">TAGS (COMMA-SEPARATED)</label>
                  
                  {editTags.split(",").map(t => t.trim()).filter(t => t !== "").length > 0 && (
                    <div className="flex flex-wrap gap-1 pb-1">
                      {editTags.split(",").map((tag, idx) => {
                        const trimmed = tag.trim();
                        if (!trimmed) return null;
                        return (
                          <span key={`${trimmed}-${idx}`} className="bg-accent/15 border border-accent/30 text-accent px-1.5 py-0.5 rounded text-[9px] font-bold font-mono flex items-center space-x-1 shadow-sm">
                            <span>{trimmed}</span>
                            <button
                              type="button"
                              onClick={() => {
                                const newTags = editTags.split(",")
                                  .map(t => t.trim())
                                  .filter((_, i) => i !== idx);
                                setEditTags(newTags.join(", "));
                              }}
                              className="text-accent/50 hover:text-accent focus:outline-none text-[9px] font-sans font-bold pl-0.5"
                            >
                              ×
                            </button>
                          </span>
                        );
                      })}
                    </div>
                  )}

                  <input
                    type="text"
                    value={editTags}
                    onChange={(e) => setEditTags(e.target.value)}
                    className="w-full bg-gray-900 border border-gray-800 rounded px-2.5 py-1.5 focus:outline-none focus:border-accent text-accent font-bold font-mono text-xs"
                    placeholder="e.g. Classic, Shorts, Animation"
                  />
                </div>

                <div className="space-y-1.5">
                  <label className="text-[10px] text-gray-500 tracking-wider">SYNOPSIS</label>
                  <textarea
                    rows={4}
                    value={editSynopsis}
                    onChange={(e) => setEditSynopsis(e.target.value)}
                    className="w-full bg-gray-900 border border-gray-800 rounded px-2.5 py-1.5 focus:outline-none focus:border-accent text-gray-200 font-sans leading-relaxed text-xs"
                  />
                </div>

                {/* Subtitles Monitor panel */}
                <div className="border-t border-gray-800 pt-4 space-y-2">
                  <div className="text-[10px] text-gray-500 tracking-wider">SUBTITLES AVAILABILITY</div>
                  <div className="flex space-x-4 text-[10px] bg-gray-950 p-2.5 rounded border border-gray-800 justify-between">
                    <div className="flex items-center space-x-1.5">
                      {selectedItem.subtitles.some(s => s.language === 'en') ? <CheckCircle size={12} className="text-emerald-500" /> : <XCircle size={12} className="text-rose-500" />}
                      <span>ENGLISH SUBS</span>
                    </div>
                    <div className="flex items-center space-x-1.5">
                      {selectedItem.subtitles.some(s => s.language === 'fr') ? <CheckCircle size={12} className="text-emerald-500" /> : <XCircle size={12} className="text-rose-500" />}
                      <span>FRENCH SUBS</span>
                    </div>
                  </div>
                  {/* Import subtitle box */}
                  <div className="space-y-1.5 mt-2">
                    <div className="flex space-x-2">
                      <select 
                        value={subLang} 
                        onChange={(e) => setSubLang(e.target.value)}
                        className="bg-gray-900 border border-gray-800 rounded text-xs px-2 focus:outline-none focus:border-accent"
                      >
                        <option value="en">EN</option>
                        <option value="fr">FR</option>
                        <option value="es">ES</option>
                        <option value="de">DE</option>
                        <option value="it">IT</option>
                        <option value="pl">PL</option>
                      </select>
                      <button
                        onClick={handleImportSubtitle}
                        className="bg-gray-800 border border-gray-700 px-2 py-1 rounded hover:bg-accent hover:text-background text-[10px] flex items-center space-x-1"
                      >
                        <Upload size={10} />
                        <span>ADD</span>
                      </button>
                    </div>
                  </div>

                  {/* OpenSubtitles integration */}
                  <div className="space-y-1.5 pt-2 border-t border-gray-900 mt-2">
                    <div className="flex justify-between items-center gap-1.5 flex-wrap">
                      <span className="text-[9px] text-gray-500 font-bold uppercase tracking-wider">OpenSubtitles</span>
                      <div className="flex items-center space-x-1">
                        <button
                          onClick={() => handleAutoPickBestSubtitle("en")}
                          disabled={isSearchingOs || downloadingOsId !== null}
                          title="Automatically pick & download the highest-scoring English subtitle (MovieHash + release match)"
                          className="bg-emerald-500/15 border border-emerald-500/35 text-emerald-400 hover:bg-emerald-500 hover:text-background font-extrabold text-[8px] px-1.5 py-0.5 rounded transition-all disabled:opacity-50"
                        >
                          ★ AUTO EN
                        </button>
                        <button
                          onClick={() => handleAutoPickBestSubtitle("fr")}
                          disabled={isSearchingOs || downloadingOsId !== null}
                          title="Automatically pick & download the highest-scoring French subtitle (MovieHash + release match)"
                          className="bg-emerald-500/15 border border-emerald-500/35 text-emerald-400 hover:bg-emerald-500 hover:text-background font-extrabold text-[8px] px-1.5 py-0.5 rounded transition-all disabled:opacity-50"
                        >
                          ★ AUTO FR
                        </button>
                        <button
                          onClick={handleSearchOpenSubtitles}
                          disabled={isSearchingOs}
                          className="bg-accent/15 border border-accent/35 text-accent hover:bg-accent hover:text-background font-extrabold text-[8px] px-2 py-0.5 rounded transition-all focus:outline-none disabled:opacity-50 flex items-center space-x-1"
                        >
                          <RefreshCw size={8} className={isSearchingOs ? "animate-spin" : ""} />
                          <span>{isSearchingOs ? "SEARCHING..." : "SEARCH"}</span>
                        </button>
                      </div>
                    </div>

                    {osResults.length > 0 && (
                      <div className="bg-gray-950 rounded border border-gray-900 p-2 max-h-64 overflow-y-auto space-y-1.5 scrollbar-thin">
                        {osResults.map((result) => {
                          const isDownloading = downloadingOsId === result.file_id;
                          return (
                            <div key={result.file_id} className="flex justify-between items-center text-[8.5px] border-b border-gray-900 pb-1.5 last:border-b-0 last:pb-0">
                              <div className="flex-1 min-w-0 pr-2">
                                <div className="text-gray-300 truncate font-mono" title={result.release}>
                                  {result.release}
                                </div>
                                <div className="text-gray-500 font-sans flex items-center flex-wrap gap-1 mt-0.5">
                                  <span className="bg-accent/10 text-accent font-bold px-1 rounded text-[7.5px] uppercase">
                                    {result.language}
                                  </span>
                                  {result.is_best && (
                                    <span className="bg-amber-500/20 text-amber-300 border border-amber-500/40 font-extrabold px-1 rounded text-[7px] uppercase">
                                      ★ BEST
                                    </span>
                                  )}
                                  {result.moviehash_match && (
                                    <span className="bg-emerald-500/20 text-emerald-300 border border-emerald-500/40 font-extrabold px-1 rounded text-[7px] uppercase">
                                      HASH MATCH
                                    </span>
                                  )}
                                  <span>{result.download_count} DLs</span>
                                  {typeof result.score === "number" && (
                                    <span className="text-gray-600">· pts {result.score}</span>
                                  )}
                                </div>
                              </div>
                              <button
                                onClick={() => handleDownloadOpenSubtitles(result.file_id, result.language)}
                                disabled={downloadingOsId !== null}
                                className="bg-emerald-500/10 border border-emerald-500/35 hover:bg-emerald-500 hover:text-background text-emerald-500 font-extrabold px-2 py-0.5 rounded transition-all focus:outline-none shrink-0"
                              >
                                {isDownloading ? "DOWNLOADING..." : "DOWNLOAD"}
                              </button>
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </div>
                </div>

                {/* File Telemetry Details */}
                {selectedItem.files && selectedItem.files.length > 0 && (
                  <div className="border-t border-gray-800 pt-4 space-y-2">
                    <div className="text-[10px] text-gray-500 tracking-wider">MEDIA FILE TELEMETRY</div>
                    <div className="bg-gray-950 p-2.5 rounded border border-gray-800 space-y-2 text-[10px] font-mono text-gray-400">
                      <div className="flex flex-col space-y-1 border-b border-gray-900 pb-2">
                        <span className="text-gray-500">FILEPATH:</span>
                        <span
                          className="text-gray-300 break-all select-all text-[9.5px] leading-snug bg-black/40 border border-gray-900 rounded px-2 py-1"
                          title={selectedItem.files[0].file_path}
                        >
                          {selectedItem.files[0].file_path}
                        </span>
                      </div>
                      <div className="flex justify-between items-center border-b border-gray-900 pb-1.5">
                        <span className="text-gray-500">QUALITY SCORE:</span>
                        {selectedItem.files[0].quality_score !== undefined && selectedItem.files[0].quality_score !== null ? (() => {
                          const f = selectedItem.files[0];
                          const hasCodec = Boolean(f.video_codec && f.video_codec !== "Unknown");
                          const isDone = f.quality_score_done === 1;
                          const pct = Math.round(f.quality_score!);
                          const { video: videoScore, audio: audioScore } = computeVideoAudioScores(f);
                          return (
                            <div className="relative group inline-flex items-center">
                              <span
                                title={getQualityTooltip(f, hasCodec)}
                                className={`text-[10px] px-2 py-0.5 rounded font-extrabold border cursor-help ${getQualityBadgeClass(pct, isDone, hasCodec)}`}
                              >
                                {hasCodec
                                  ? `${isDone ? "" : "~"}${pct}% · ${getQualityTierLabel(pct)} (${isDone ? "Verified" : "Quick Pass"})`
                                  : "Pending Analysis"}
                              </span>
                              {hasCodec && (
                                <div className="pointer-events-none opacity-0 group-hover:opacity-100 transition-opacity duration-150 absolute right-0 top-full mt-1.5 z-50 w-44 p-2 rounded-lg bg-gray-950 border border-accent/30 shadow-2xl text-[10px] text-gray-300 font-mono space-y-1">
                                  <div className="flex justify-between">
                                    <span className="text-gray-400">Video Score:</span>
                                    <span className="text-accent font-bold">{videoScore}%</span>
                                  </div>
                                  <div className="flex justify-between">
                                    <span className="text-gray-400">Audio Score:</span>
                                    <span className="text-accent font-bold">{audioScore}%</span>
                                  </div>
                                </div>
                              )}
                            </div>
                          );
                        })() : (
                          <span className="text-gray-500 font-bold">N/A</span>
                        )}
                      </div>
                      <div className="flex justify-between">
                        <span className="text-gray-500">RESOLUTION:</span>
                        <span className="text-accent font-bold">{selectedItem.files[0].resolution || "N/A"}</span>
                      </div>
                      <div className="flex justify-between">
                        <span className="text-gray-500">VIDEO CODEC:</span>
                        <span className="text-gray-300">{(selectedItem.files[0].video_codec || "unknown").toUpperCase()}</span>
                      </div>
                      <div className="flex justify-between">
                        <span className="text-gray-500">VIDEO BITRATE:</span>
                        <span className="text-gray-300">
                          {selectedItem.files[0].video_bitrate 
                            ? `${(selectedItem.files[0].video_bitrate / 1_000_000).toFixed(2)} Mbps` 
                            : "N/A"}
                        </span>
                      </div>
                      <div className="flex justify-between">
                        <span className="text-gray-500">FRAME RATE:</span>
                        <span className="text-gray-300">
                          {selectedItem.files[0].frame_rate 
                            ? `${selectedItem.files[0].frame_rate.toFixed(3)} fps` 
                            : "N/A"}
                        </span>
                      </div>
                      <div className="flex justify-between">
                        <span className="text-gray-500">AUDIO CODEC:</span>
                        <span className="text-gray-300">{(selectedItem.files[0].audio_codec || "unknown").toUpperCase()}</span>
                      </div>
                      <div className="flex justify-between">
                        <span className="text-gray-500">AUDIO CHANNELS:</span>
                        <span className="text-gray-300">
                          {selectedItem.files[0].audio_channels 
                            ? `${selectedItem.files[0].audio_channels} ch (${selectedItem.files[0].audio_channels === 6 ? "5.1" : selectedItem.files[0].audio_channels === 2 ? "Stereo" : "Mono"})` 
                            : "N/A"}
                        </span>
                      </div>
                      <div className="flex justify-between">
                        <span className="text-gray-500">AUDIO LANGUAGE:</span>
                        <span className="text-gray-300">{(selectedItem.files[0].audio_language || "N/A").toUpperCase()}</span>
                      </div>
                      <div className="flex flex-col border-t border-gray-900 pt-1.5 mt-1 space-y-1">
                        <span className="text-gray-500 text-[9px] font-bold">ALL AUDIO TRACKS:</span>
                        <span className="text-gray-300 text-[9px] leading-tight whitespace-normal break-words">
                          {selectedItem.files[0].audio_tracks || "N/A"}
                        </span>
                      </div>
                      <div className="flex flex-col border-t border-gray-900 pt-1.5 mt-1 space-y-1">
                        <span className="text-gray-500 text-[9px] font-bold">EMBEDDED SUBTITLES:</span>
                        <span className="text-gray-300 text-[9px] leading-tight whitespace-normal break-words">
                          {selectedItem.files[0].embedded_subtitles || "None"}
                        </span>
                      </div>

                      <button
                        onClick={async () => {
                          if (selectedItem.files?.[0]?.id) {
                            await useAnalysisStore.getState().enqueueMedia(selectedItem.files[0].id);
                            showToast("Enqueued file for deep frame quality scan", "success");
                            await fetchItems(true);
                          }
                        }}
                        className="w-full mt-2 py-1.5 px-3 bg-amber-500/15 border border-amber-500/30 hover:bg-amber-500 hover:text-black text-amber-300 text-xs font-bold rounded flex items-center justify-center space-x-1.5 transition-all cursor-pointer font-mono"
                      >
                        <RefreshCw size={12} />
                        <span>RE-ANALYZE QUALITY (DEEP SCAN)</span>
                      </button>

                      {/* DETAILED VQS ANALYSIS BREAKDOWN */}
                      {vqsDetails && (
                        <div className="mt-3 p-3 rounded-lg border bg-gray-950/90 border-amber-500/20 font-mono text-[10px] space-y-2.5 shadow-xl">
                          <div className="flex items-center justify-between border-b border-amber-500/20 pb-2">
                            <div className="flex items-center space-x-1.5 font-bold text-amber-400">
                              <Crown size={12} className="fill-current text-amber-400" />
                              <span>VIDEO QUALITY SCORE (VQS)</span>
                            </div>
                            <span className="px-2 py-0.5 rounded bg-amber-500/20 text-amber-300 font-extrabold border border-amber-500/40">
                              {vqsDetails.overall.toFixed(1)} / 100 ({vqsDetails.qualitative_rating})
                            </span>
                          </div>

                          <div className="grid grid-cols-2 gap-1.5 text-[9px] pt-1">
                            <div className="flex justify-between bg-gray-900/60 p-1.5 rounded">
                              <span className="text-gray-500">Visual Quality:</span>
                              <span className="text-gray-200 font-bold">{vqsDetails.visual_quality}</span>
                            </div>
                            <div className="flex justify-between bg-gray-900/60 p-1.5 rounded">
                              <span className="text-gray-500">Encoding:</span>
                              <span className="text-gray-200 font-bold">{vqsDetails.encoding_quality}</span>
                            </div>
                            <div className="flex justify-between bg-gray-900/60 p-1.5 rounded">
                              <span className="text-gray-500">Audio Quality:</span>
                              <span className="text-gray-200 font-bold">{vqsDetails.audio_quality}</span>
                            </div>
                            <div className="flex justify-between bg-gray-900/60 p-1.5 rounded">
                              <span className="text-gray-500">Container:</span>
                              <span className="text-gray-200 font-bold">{vqsDetails.container_quality}</span>
                            </div>
                            <div className="flex justify-between bg-gray-900/60 p-1.5 rounded">
                              <span className="text-gray-500">Integrity:</span>
                              <span className="text-gray-200 font-bold">{vqsDetails.integrity}</span>
                            </div>
                            <div className="flex justify-between bg-gray-900/60 p-1.5 rounded">
                              <span className="text-gray-500">Compatibility:</span>
                              <span className="text-gray-200 font-bold">{vqsDetails.compatibility}</span>
                            </div>
                          </div>

                          {vqsDetails.deductions && vqsDetails.deductions.length > 0 && (
                            <div className="space-y-1 border-t border-gray-900 pt-2">
                              <div className="text-rose-400 font-bold text-[9px]">DETECTED DEDUCTIONS:</div>
                              {vqsDetails.deductions.map((issue: any, idx: number) => (
                                <div key={idx} className="text-rose-300/80 text-[8.5px] leading-tight flex justify-between">
                                  <span>• [{issue.category}] {issue.description}</span>
                                  <span className="font-bold text-rose-400">-{issue.penalty}</span>
                                </div>
                              ))}
                            </div>
                          )}
                        </div>
                      )}
                    </div>

                  </div>
                )}
              </div>
            </div>

            <div className="pt-6 border-t border-gray-800 space-y-3">
              <div className="space-y-1">
                <label className="text-[9px] text-gray-500 tracking-wider block">MANUAL SEARCH OVERRIDE (FOR ONLINE REFRESH)</label>
                <input
                  type="text"
                  placeholder="Custom title or TMDb URL (e.g. City Lights or themoviedb.org/movie/901)..."
                  value={manualSearchQuery}
                  onChange={(e) => setManualSearchQuery(e.target.value)}
                  className="w-full bg-gray-900 border border-gray-850 rounded px-2.5 py-1.5 focus:outline-none focus:border-accent text-xs text-gray-200 font-sans"
                />
              </div>

              <button
                onClick={async () => {
                  setIsRefreshing(true);
                  try {
                    const effectiveOverride = manualSearchQuery.trim() || selectedItem.item.title.trim() || null;
                    await invoke("refresh_item_metadata", { itemId: selectedItem.item.id, searchOverride: effectiveOverride });
                    showToast("Metadata successfully refreshed from online API!", "success");
                    await fetchItems();
                    const updated = useLibraryStore.getState().items.find(i => i.item.id === selectedItem.item.id);
                    if (updated) {
                      handleSelectCard(updated);
                    }
                  } catch (e) {
                    showToast(`Failed to refresh metadata: ${e}`, "error");
                  } finally {
                    setIsRefreshing(false);
                  }
                }}
                disabled={isRefreshing}
                className="w-full bg-emerald-500/15 border border-emerald-500/35 text-emerald-500 hover:bg-emerald-500 hover:text-background font-bold text-xs py-2 rounded-lg transition-colors flex items-center justify-center space-x-1.5 focus:outline-none disabled:opacity-50"
              >
                <RefreshCw size={12} className={isRefreshing ? "animate-spin" : ""} />
                <span>{isRefreshing ? "REFRESHING..." : "REFRESH FROM ONLINE"}</span>
              </button>

              <div className="flex space-x-3">
                <button
                  onClick={handleSaveMetadata}
                  className="flex-1 bg-accent text-background font-bold text-xs py-2 rounded-lg hover:bg-cyan-400 transition-colors focus:outline-none"
                >
                  SAVE CHANGES
                </button>
                <button
                  onClick={() => setIsConfirmingDelete(true)}
                  className="bg-rose-950/20 border border-rose-800 text-rose-500 p-2 rounded-lg hover:bg-rose-600 hover:text-white transition-colors focus:outline-none"
                  title="Delete item from library"
                >
                  <Trash2 size={16} />
                </button>
              </div>
            </div>
          </div>
        )}
      </div>

      {isConfirmingDelete && selectedItem && (
        <div className="fixed inset-0 bg-black/60 backdrop-blur-sm z-[100] flex items-center justify-center p-4">
          <div className="bg-panel border border-rose-950/60 rounded-xl max-w-sm w-full p-6 shadow-2xl space-y-4">
            <div className="text-sm font-bold text-rose-500 flex items-center space-x-2">
              <Trash2 size={16} />
              <span>DELETE MEDIA ITEM?</span>
            </div>
            <p className="text-xs text-gray-300 leading-relaxed font-sans">
              Are you sure you want to delete <span className="font-semibold text-white">{selectedItem.item.title}</span> permanently from your library? This action cannot be undone.
            </p>
            <div className="flex justify-end space-x-2 pt-2">
              <button
                onClick={() => setIsConfirmingDelete(false)}
                className="px-3 py-1.5 bg-gray-800 text-gray-200 text-[10px] rounded hover:bg-gray-700 transition-colors font-bold tracking-wider uppercase"
              >
                Cancel
              </button>
              <button
                onClick={async () => {
                  try {
                    await deleteItem(selectedItem.item.id);
                    setSelectedItem(null);
                    setIsConfirmingDelete(false);
                    showToast("Media item deleted from library", "success");
                  } catch (err) {
                    console.error("Failed to delete item:", err);
                    showToast("Failed to delete item", "error");
                  }
                }}
                className="px-3 py-1.5 bg-rose-600 text-white text-[10px] rounded hover:bg-rose-500 transition-colors font-bold tracking-wider uppercase"
              >
                Delete
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
