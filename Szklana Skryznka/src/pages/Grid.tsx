import React, { useState, useRef, useEffect, useCallback, useMemo, useDeferredValue } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { Calendar, ChevronLeft, ChevronRight, Menu, Search, X, Film, Radio, Layout, Subtitles } from "lucide-react";
import { useLibraryStore, useChannelStore, useNotificationStore, MediaItemDetails, AudioStreamInfo, SubtitleRecordInfo } from "../store";
import { TemplatesPanel } from "../components/TemplatesPanel";
import { useKeyboardShortcuts } from "../hooks/useKeyboardShortcuts";
import { useKeyBindings } from "../utils/keybindings";


export const Grid: React.FC = () => {
  interface ScheduleEntryDetails {
    id: string;
    schedule_id: string;
    media_item_id: string;
    start_time: string;
    end_time: string;
    is_locked: number;
    explanation: string | null;
    preferred_audio_track?: number | null;
    preferred_subtitle_id?: string | null;
    item_title: string;
    media_type: string;
    duration: number;
    poster_path: string | null;
    backdrop_path: string | null;
    file_path: string | null;
  }

  const items = useLibraryStore((s) => s.items);
  const fetchItems = useLibraryStore((s) => s.fetchItems);
  const channels = useChannelStore((s) => s.channels);
  const fetchChannels = useChannelStore((s) => s.fetchChannels);
  const activeChannelId = useChannelStore((s) => s.activeChannelId);
  const setActiveChannelId = useChannelStore((s) => s.setActiveChannelId);
  const showToast = useNotificationStore((state) => state.showToast);

  // Per-entry Audio & Subtitle pre-selection modal state
  const [trackModalEntry, setTrackModalEntry] = useState<ScheduleEntryDetails | null>(null);
  const [modalAudioTracks, setModalAudioTracks] = useState<AudioStreamInfo[]>([]);
  const [modalSubtitles, setModalSubtitles] = useState<SubtitleRecordInfo[]>([]);
  const [modalLoadingTracks, setModalLoadingTracks] = useState(false);
  const [modalSelectedAudio, setModalSelectedAudio] = useState<string>("auto");
  const [modalSelectedSub, setModalSelectedSub] = useState<string>("auto");
  const [modalSavingTracks, setModalSavingTracks] = useState(false);

  const openTrackModal = useCallback(async (entry: ScheduleEntryDetails) => {
    setTrackModalEntry(entry);
    setModalSelectedAudio(entry.preferred_audio_track != null ? String(entry.preferred_audio_track) : "auto");
    setModalSelectedSub(entry.preferred_subtitle_id ?? "auto");
    setModalAudioTracks([]);
    setModalSubtitles([]);
    setModalLoadingTracks(true);
    try {
      const [subs, streams] = await Promise.all([
        invoke<SubtitleRecordInfo[]>("get_media_subtitles", {
          mediaItemId: entry.media_item_id,
          filePath: entry.file_path || null,
        }).catch(() => []),
        entry.file_path
          ? invoke<{ audio: AudioStreamInfo[] }>("list_media_streams", { path: entry.file_path }).catch(() => ({ audio: [] }))
          : Promise.resolve({ audio: [] }),
      ]);
      setModalSubtitles(subs || []);
      setModalAudioTracks(streams?.audio || []);
    } finally {
      setModalLoadingTracks(false);
    }
  }, []);



  const [isDrawerOpen, setIsDrawerOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [selectedTab, setSelectedTab] = useState("All");
  const [activeShowName, setActiveShowName] = useState<string | null>(null);
  const [scheduleEntries, setScheduleEntries] = useState<ScheduleEntryDetails[]>([]);
  const [draggedOverCell, setDraggedOverCell] = useState<{ dayIdx: number; slotIdx: number; isBottomHalf: boolean } | null>(null);
  const [draggedItemId, setDraggedItemId] = useState<string | null>(null);
  const [draggedOriginEntryId, setDraggedOriginEntryId] = useState<string | null>(null);
  const draggedMediaItemIdRef = useRef<string | null>(null);
  const draggedOriginEntryIdRef = useRef<string | null>(null);
  const isDraggingRef = useRef<boolean>(false); // true while a library card is being dragged
  const libraryTabs = ["All", "Movie", "TV show", "Documentary", "Animation", "Shorts", "Favorites", "Kids", "Classic", "Not Found"];

  const channelId = activeChannelId || channels[0]?.id || "chan_default";


  // Snap rolling week to start on the current week's Monday at 07:00
  const [startOfWeek, setStartOfWeek] = useState<Date>(() => {
    const d = new Date();
    const day = d.getDay(); // 0 = Sun, 1 = Mon, ..., 6 = Sat
    const diff = d.getDate() - day + (day === 0 ? -6 : 1);
    const monday = new Date(d.setDate(diff));
    monday.setHours(7, 0, 0, 0);
    return monday;
  });

  const gridCellsRef = useRef<HTMLDivElement>(null);
  const activeChannelRef = useRef<string>(channelId);
  useEffect(() => {
    activeChannelRef.current = channelId;
    // Clear stale entries immediately on channel switch so previous channel's grid never lingers
    setScheduleEntries([]);
  }, [channelId]);

  const fetchSchedule = async (targetChannelId: string = channelId) => {
    try {
      // Include 24h before Monday 07:00 so overnight programs starting Sunday carry over into Monday morning
      const queryStart = new Date(startOfWeek.getTime() - 24 * 60 * 60 * 1000);
      const startIso = queryStart.toISOString();
      const endOfWeek = new Date(startOfWeek.getTime() + 7 * 24 * 60 * 60 * 1000);
      const endIso = endOfWeek.toISOString();
      const data = await invoke<ScheduleEntryDetails[]>("get_schedule_entries", {
        channelId: targetChannelId,
        startTimeIso: startIso,
        endTimeIso: endIso,
      });
      // Ignore stale response if user switched channels while fetch was in flight
      if (activeChannelRef.current !== targetChannelId) return;
      setScheduleEntries(data);
    } catch (err) {
      console.error("Failed to fetch schedule entries:", err);
    }
  };


  const handleDeleteEntry = async (entryId: string) => {
    try {
      await invoke("delete_schedule_entry", { entryId });
      showToast("Deleted schedule entry", "success");
      fetchSchedule(channelId);
    } catch (err) {
      showToast(`Delete failed: ${err}`, "error");
      console.error("Failed to delete schedule entry:", err);
    }
  };

  // Load channels and library once on mount (do not re-fetch 15k library items on week/channel navigation)
  useEffect(() => {
    fetchChannels();
    if (useLibraryStore.getState().items.length === 0) {
      fetchItems();
    }
  }, [fetchChannels, fetchItems]);

  // Fetch only the 7-day schedule slice when week or channel changes
  useEffect(() => {
    let cancelled = false;
    invoke("get_channel_status")
      .then(() => {
        if (!cancelled) fetchSchedule(channelId);
      })
      .catch(() => {
        if (!cancelled) fetchSchedule(channelId);
      });
    return () => { cancelled = true; };
  }, [startOfWeek, channelId]);


  // Automatically scroll to the current time slot on mount/load
  useEffect(() => {
    const timer = setTimeout(() => {
      if (gridCellsRef.current) {
        const now = new Date();
        const currentHour = now.getHours();
        const currentMinute = now.getMinutes();

        let hoursElapsed = currentHour - 7;
        if (hoursElapsed < 0) {
          hoursElapsed += 24;
        }

        const elapsedMinutes = hoursElapsed * 60 + currentMinute;
        const currentSlotIndex = Math.floor(elapsedMinutes / 30);
        
        const slotOffsetTop = currentSlotIndex * 64;
        const viewportHeight = gridCellsRef.current.clientHeight || 500;
        const targetScrollTop = Math.max(0, slotOffsetTop - viewportHeight / 2 + 32);
        
        gridCellsRef.current.scrollTop = targetScrollTop;
      }
    }, 250);

    return () => clearTimeout(timer);
  }, [startOfWeek]);

  // O(1) lookup map for drag-ghost and drop conflict checks across 15k+ library items
  const itemsById = useMemo(() => {
    const m = new Map<string, MediaItemDetails>();
    for (let i = 0; i < items.length; i++) {
      m.set(items[i].item.id, items[i]);
    }
    return m;
  }, [items]);

  // Calculate 7 rolling days of the week starting from Monday (startOfWeek)
  const weekDays = useMemo(() => {
    return Array.from({ length: 7 }, (_, i) => {
      const d = new Date(startOfWeek);
      d.setDate(d.getDate() + i);
      return d;
    });
  }, [startOfWeek]);

  // Pre-compute per-day entries, covered 30-min slots, and overlap columns once per schedule/week change
  const weekDayData = useMemo(() => {
    return weekDays.map((dayDate) => {
      const dayStart = new Date(dayDate);
      dayStart.setHours(7, 0, 0, 0);
      const dayStartMs = dayStart.getTime();
      const dayEndMs = dayStartMs + 24 * 60 * 60 * 1000;
      const dayEnd = new Date(dayEndMs);

      const dayEntries = scheduleEntries.filter((details) => {
        const entryStartMs = new Date(details.start_time).getTime();
        const realEndMs = Math.max(
          new Date(details.end_time).getTime(),
          entryStartMs + Math.max(details.duration, 60) * 1000
        );
        return entryStartMs < dayEndMs && realEndMs > dayStartMs;
      });

      const coveredSlots = new Set<number>();
      for (const entry of dayEntries) {
        const eStartMs = new Date(entry.start_time).getTime();
        const eEndMs = Math.max(
          new Date(entry.end_time).getTime(),
          eStartMs + Math.max(entry.duration, 60) * 1000
        );
        const firstSlot = Math.max(0, Math.floor((eStartMs - dayStartMs) / (30 * 60 * 1000)));
        const lastSlot = Math.min(47, Math.ceil((eEndMs - dayStartMs) / (30 * 60 * 1000)) - 1);
        for (let s = firstSlot; s <= lastSlot; s++) {
          coveredSlots.add(s);
        }
      }

      const entryLayouts = new Map<string, { leftPercent: number; rightPercent: number; hasConflict: boolean }>();
      for (const details of dayEntries) {
        const entryStartMs = new Date(details.start_time).getTime();
        const entryEndMs = Math.max(
          new Date(details.end_time).getTime(),
          entryStartMs + Math.max(details.duration, 60) * 1000
        );
        const clampedStartMs = Math.max(entryStartMs, dayStartMs);
        const clampedEndMs = Math.min(entryEndMs, dayEndMs);

        const overlaps = dayEntries.filter((other) => {
          if (other.id === details.id) return false;
          const oStartRaw = new Date(other.start_time).getTime();
          const oEndRaw = Math.max(
            new Date(other.end_time).getTime(),
            oStartRaw + Math.max(other.duration, 60) * 1000
          );
          const oStart = Math.max(oStartRaw, dayStartMs);
          const oEnd = Math.min(oEndRaw, dayEndMs);
          return clampedStartMs < oEnd && clampedEndMs > oStart;
        });

        const hasConflict = overlaps.length > 0;
        let leftPercent = 4;
        let rightPercent = 4;
        if (hasConflict) {
          const group = [...overlaps, details].sort((a, b) => {
            const aStart = new Date(a.start_time).getTime();
            const bStart = new Date(b.start_time).getTime();
            if (aStart !== bStart) return aStart - bStart;
            return a.id.localeCompare(b.id);
          });
          const indexInGroup = group.findIndex((item) => item.id === details.id);
          const colWidth = 92 / group.length;
          leftPercent = 4 + indexInGroup * colWidth;
          rightPercent = 100 - (leftPercent + colWidth);
        }
        entryLayouts.set(details.id, { leftPercent, rightPercent, hasConflict });
      }

      return { dayStart, dayEnd, dayEntries, coveredSlots, entryLayouts };
    });
  }, [weekDays, scheduleEntries]);

  const getShowName = (title: string) => {
    const match = title.match(/^(.*?) - S\d{2}E\d{2}/i);
    if (match) {
      return match[1].trim();
    }
    return title;
  };

  const deferredSearchQuery = useDeferredValue(searchQuery);

  // Memoize Library drawer render list so drag-over never re-filters 15k+ items
  // Sort TV episodes in numeric show order (S01E01, S01E02, ..., S01E10, S02E01)
  const drawerShowEpisodes = useMemo(() => {
    if (!isDrawerOpen || !activeShowName) return [];
    const getEpKey = (title: string): [number, number] => {
      const m = title.match(/S(\d{1,3})\s*E(\d{1,4})/i) || title.match(/\b(\d{1,2})x(\d{1,4})\b/i);
      if (m) return [parseInt(m[1], 10), parseInt(m[2], 10)];
      const epOnly = title.match(/\b(?:ep(?:isode)?\.?|e)\s*(\d{1,4})\b/i);
      if (epOnly) return [1, parseInt(epOnly[1], 10)];
      return [Number.MAX_SAFE_INTEGER, Number.MAX_SAFE_INTEGER];
    };
    return items
      .filter((details) => details.item.media_type === "Episode" && getShowName(details.item.title) === activeShowName)
      .sort((a, b) => {
        const [sA, eA] = getEpKey(a.item.title);
        const [sB, eB] = getEpKey(b.item.title);
        if (sA !== sB) return sA - sB;
        if (eA !== eB) return eA - eB;
        return a.item.title.localeCompare(b.item.title, undefined, { numeric: true });
      });
  }, [isDrawerOpen, activeShowName, items]);

  const drawerRenderList = useMemo(() => {
    if (!isDrawerOpen || activeShowName) return [];
    const q = deferredSearchQuery.toLowerCase();
    const renderList: (MediaItemDetails | { isShowFolder: true; showName: string; episodes: MediaItemDetails[] })[] = [];
    const groupedEpisodes: { [showName: string]: MediaItemDetails[] } = {};

    for (let i = 0; i < items.length; i++) {
      const details = items[i];
      const titleMatch =
        !q ||
        details.item.title.toLowerCase().includes(q) ||
        Boolean(details.item.original_title && details.item.original_title.toLowerCase().includes(q));
      if (!titleMatch) continue;

      let tagMatch = false;
      if (selectedTab === "All") {
        tagMatch = true;
      } else if (selectedTab === "Not Found") {
        const poster = details.item.poster_path;
        tagMatch = !Boolean(poster && poster.trim().length > 0);
      } else {
        tagMatch = details.tags.includes(selectedTab);
      }
      if (!tagMatch) continue;

      if (details.item.media_type === "Episode") {
        const showName = getShowName(details.item.title);
        if (!groupedEpisodes[showName]) groupedEpisodes[showName] = [];
        groupedEpisodes[showName].push(details);
      } else {
        renderList.push(details);
      }
    }

    for (const showName of Object.keys(groupedEpisodes)) {
      renderList.push({
        isShowFolder: true,
        showName,
        episodes: groupedEpisodes[showName],
      });
    }

    return renderList;
  }, [isDrawerOpen, activeShowName, items, deferredSearchQuery, selectedTab]);

  // Adjust start of week by +/- 7 days
  const handlePrevWeek = () => {
    const d = new Date(startOfWeek);
    d.setDate(d.getDate() - 7);
    setStartOfWeek(d);
  };

  const handleNextWeek = () => {
    const d = new Date(startOfWeek);
    d.setDate(d.getDate() + 7);
    setStartOfWeek(d);
  };

  const handleResetToToday = () => {
    const d = new Date();
    const day = d.getDay();
    const diff = d.getDate() - day + (day === 0 ? -6 : 1);
    const monday = new Date(d.setDate(diff));
    monday.setHours(7, 0, 0, 0);
    setStartOfWeek(monday);
  };

  const formatRuntime = (seconds: number) => {
    const h = Math.floor(seconds / 3600);
    const m = Math.floor((seconds % 3600) / 60);
    const s = Math.floor(seconds % 60);
    return `${String(h).padStart(2, "0")}h ${String(m).padStart(2, "0")}m ${String(s).padStart(2, "0")}s`;
  };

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

  const parseEpisodeTitle = (title: string) => {
    const match = title.match(/^(.*?)\s*-\s*S(\d{2})E(\d{2})(?:\s*-\s*(.*))?$/i);
    if (match) {
      const showName = match[1].trim();
      const season = match[2];
      const episode = match[3];
      const epName = match[4] ? match[4].trim() : "Episode " + parseInt(episode, 10);
      return {
        showName,
        season,
        episode,
        epName,
        isEpisode: true
      };
    }
    return {
      showName: title,
      season: "",
      episode: "",
      epName: "",
      isEpisode: false
    };
  };

  const formatMondayDate = (d: Date) => {
    return d.toLocaleDateString("en-US", { month: "short", day: "numeric", year: "numeric" });
  };

  const [showTemplates, setShowTemplates] = useState(false);

  const keyBindings = useKeyBindings();

  // ── Keyboard shortcuts (customizable in Settings → Shortcuts) ─────────────
  useKeyboardShortcuts({
    [keyBindings.grid_prev_week]:     useCallback(() => handlePrevWeek(), [handlePrevWeek]),
    [keyBindings.grid_next_week]:     useCallback(() => handleNextWeek(), [handleNextWeek]),
    [keyBindings.grid_today]:         useCallback(() => handleResetToToday(), [handleResetToToday]),
    [keyBindings.grid_toggle_drawer]: useCallback(() => setIsDrawerOpen(p => !p), []),
  });

  return (
    <div className="flex-1 h-screen flex flex-row bg-background text-gray-200 font-mono overflow-hidden relative">

      {/* TIMELINE LIST CONTAINER */}
      <div className="flex-1 flex flex-col justify-between p-6 overflow-hidden">
        {/* Timeline Header Controls */}
        <div className="space-y-4">
          <div className="flex justify-between items-end border-b border-gray-800 pb-3">
            <div className="flex flex-col space-y-1">
              <span className="text-lg font-extrabold tracking-widest text-accent flex items-center space-x-2">
                <Calendar size={20} className="text-accent" />
                <span>THE GRID</span>
              </span>
              <span className="text-[10px] text-gray-500 font-bold uppercase tracking-wider">
                Weekly schedule: Monday {formatMondayDate(weekDays[0])} - Monday {formatMondayDate(new Date(startOfWeek.getTime() + 7 * 24 * 60 * 60 * 1000))}
              </span>
            </div>
            <div className="flex items-center space-x-3">
              {/* Channel Switcher for Grid */}
              {channels.length > 1 && (
                <div className="flex items-center space-x-1 bg-gray-900 border border-gray-800 rounded px-2 py-1">
                  <Radio size={11} className="text-accent" />
                  <select
                    value={channelId}
                    onChange={e => setActiveChannelId(e.target.value)}
                    className="bg-transparent text-[10px] font-bold text-gray-300 focus:outline-none cursor-pointer"
                  >
                    {channels.map(ch => (
                      <option key={ch.id} value={ch.id}>{ch.name}</option>
                    ))}
                  </select>
                </div>
              )}
              <div className="flex items-center space-x-3 bg-gray-950 p-1 border border-gray-900 rounded-lg">
                <button
                  onClick={handlePrevWeek}
                  className="p-1 hover:text-accent hover:bg-gray-900 rounded transition-all"
                  title="Previous Week"
                >
                  <ChevronLeft size={16} />
                </button>
                <button
                  onClick={handleResetToToday}
                  className="text-[10px] px-2.5 py-0.5 bg-panel border border-gray-800 rounded hover:border-accent text-gray-400 font-bold transition-all"
                >
                  THIS WEEK
                </button>
                <span className="text-[10px] text-gray-400 font-bold px-2">
                  {weekDays[0].toLocaleDateString("en-US", { month: "short", day: "numeric" })} - {weekDays[6].toLocaleDateString("en-US", { month: "short", day: "numeric", year: "numeric" })}
                </span>
                <button
                  onClick={handleNextWeek}
                  className="p-1 hover:text-accent hover:bg-gray-900 rounded transition-all"
                  title="Next Week"
                >
                  <ChevronRight size={16} />
                </button>
              </div>
              <button
                onClick={() => setShowTemplates(prev => !prev)}
                className={`text-xs px-3.5 py-1.5 font-bold rounded-lg transition-all flex items-center space-x-1.5 border ${
                  showTemplates
                    ? "bg-accent/15 text-accent border-accent/30 shadow-[0_0_12px_rgba(6,182,212,0.2)]"
                    : "bg-panel border-gray-800 text-gray-400 hover:text-gray-200 hover:border-gray-600"
                }`}
              >
                <Layout size={14} />
                <span>TEMPLATES</span>
              </button>
              <button
                onClick={() => setIsDrawerOpen(prev => !prev)}
                className={`text-xs px-3.5 py-1.5 font-bold rounded-lg transition-all flex items-center space-x-1.5 border ${
                  isDrawerOpen 
                    ? "bg-accent/15 text-accent border-accent/30 shadow-[0_0_12px_rgba(6,182,212,0.2)]" 
                    : "bg-panel border-gray-800 text-gray-400 hover:text-gray-200 hover:border-gray-600"
                }`}
              >
                <Menu size={14} />
                <span>LIBRARY</span>
              </button>
            </div>
          </div>
        </div>

        {/* TIMELINE LIST CANVAS */}
        <div className="flex-1 overflow-hidden mt-6 border border-gray-800 bg-gray-950 rounded-lg shadow-inner">
          <div
            ref={gridCellsRef}
            onDragLeave={() => setDraggedOverCell(null)}
            className="w-full h-full overflow-auto scrollbar-thin"
          >
            <div className="min-w-[1250px] flex flex-col">
              {/* Header row — day columns with gentle current-day highlight */}
              <div className="flex border-b border-gray-800 bg-gray-900/90 sticky top-0 z-30">
                {weekDays.map((day, idx) => {
                  const now = new Date();
                  const isToday =
                    day.getFullYear() === now.getFullYear() &&
                    day.getMonth() === now.getMonth() &&
                    day.getDate() === now.getDate();
                  return (
                    <div
                      key={idx}
                      className={`flex-1 p-2 text-center border-r border-gray-800 text-xs font-bold select-none transition-colors ${
                        isToday
                          ? "bg-accent/15 border-b-2 border-b-accent"
                          : ""
                      }`}
                    >
                      <div className="flex items-center justify-center gap-1.5 leading-tight">
                        <span className={isToday ? "text-white" : "text-accent"}>
                          {day.toLocaleDateString("en-US", { weekday: "short", month: "short", day: "numeric" }).toUpperCase()}
                        </span>
                        {isToday && (
                          <span className="text-[8px] font-mono font-black tracking-wider px-1.5 py-0.5 rounded bg-accent/25 text-accent border border-accent/40">
                            TODAY
                          </span>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>

              {/* Grid slots cells */}
              <div className="flex">
                {weekDays.map((dayDate, dayIdx) => {
                  const { dayStart, dayEnd, dayEntries, coveredSlots, entryLayouts } = weekDayData[dayIdx];
                  const now = new Date();
                  const isTodayCol =
                    dayDate.getFullYear() === now.getFullYear() &&
                    dayDate.getMonth() === now.getMonth() &&
                    dayDate.getDate() === now.getDate();

                  return (
                    <div 
                      key={dayIdx} 
                      className={`flex-1 flex flex-col relative border-r border-gray-900 transition-colors ${
                        isTodayCol
                          ? "bg-accent/[0.045] ring-1 ring-inset ring-accent/25"
                          : ""
                      }`}
                    >
                      {/* Grid cells */}
                      {Array.from({ length: 48 }, (_, slotIdx) => {
                        const hourIdx = Math.floor(slotIdx / 2);
                        const isHalfHour = slotIdx % 2 === 1;
                        const hour = (7 + hourIdx) % 24;
                        const timeStr = hour.toString().padStart(2, "0") + (isHalfHour ? ":30" : ":00");

                        let blockColor = "";
                        let textColor = "";
                        if (hour >= 7 && hour < 12) {
                          blockColor = "from-emerald-950/15 to-emerald-900/5 hover:from-emerald-950/30 hover:to-emerald-900/15 border-emerald-800/20";
                          textColor = "text-emerald-400/30 group-hover:text-emerald-400";
                        } else if (hour >= 12 && hour < 17) {
                          blockColor = "from-amber-950/15 to-amber-900/5 hover:from-amber-950/30 hover:to-amber-900/15 border-amber-800/20";
                          textColor = "text-amber-400/30 group-hover:text-amber-400";
                        } else if (hour >= 17 && hour < 22) {
                          blockColor = "from-rose-950/15 to-rose-900/5 hover:from-rose-950/30 hover:to-rose-900/15 border-rose-800/20";
                          textColor = "text-rose-400/30 group-hover:text-rose-400";
                        } else {
                          blockColor = "from-indigo-950/15 to-indigo-900/5 hover:from-indigo-950/30 hover:to-indigo-900/15 border-indigo-800/20";
                          textColor = "text-indigo-400/30 group-hover:text-indigo-400";
                        }

                        const isDraggedOver = draggedOverCell?.dayIdx === dayIdx && draggedOverCell?.slotIdx === slotIdx;
                        const hoveredIsBottomHalf = isDraggedOver && draggedOverCell?.isBottomHalf;
                        const isCovered = coveredSlots.has(slotIdx);

                        return (
                          <div 
                            key={slotIdx}
                            onDragOver={(e) => {
                              e.preventDefault();
                              if (e.dataTransfer) {
                                e.dataTransfer.dropEffect = "move";
                              }
                              const rect = e.currentTarget.getBoundingClientRect();
                              const mouseY = e.clientY - rect.top;
                              const isBottom = mouseY >= rect.height / 2;
                              if (
                                draggedOverCell?.dayIdx !== dayIdx ||
                                draggedOverCell?.slotIdx !== slotIdx ||
                                draggedOverCell?.isBottomHalf !== isBottom
                              ) {
                                setDraggedOverCell({ dayIdx, slotIdx, isBottomHalf: isBottom });
                              }
                            }}
                            onDragEnter={(e) => {
                              e.preventDefault();
                            }}
                            onDrop={async (e) => {
                              e.preventDefault();
                              const isBottom = draggedOverCell?.isBottomHalf || false;
                              setDraggedOverCell(null);
                              const mediaItemId = e.dataTransfer.getData("text/plain") || draggedItemId || draggedMediaItemIdRef.current;
                              if (!mediaItemId) {
                                showToast("Failed to schedule: No media item ID was dragged", "error");
                                return;
                              }
                              
                              // Calculate exact target start date and time including 15-minute slip
                              let targetTime = new Date(dayStart.getTime() + slotIdx * 30 * 60 * 1000 + (isBottom ? 15 : 0) * 60 * 1000);

                              const originId = e.dataTransfer.getData("originEntryId") || draggedOriginEntryId || draggedOriginEntryIdRef.current;

                              // Smart conflict auto-resolution (including overnight continuations from the previous day):
                              const dayEntriesForDrop = scheduleEntries.filter((details) => {
                                if (originId && details.id === originId) return false;
                                const entryStart = new Date(details.start_time);
                                const entryEndMs = Math.max(
                                  new Date(details.end_time).getTime(),
                                  entryStart.getTime() + Math.max(details.duration, 60) * 1000
                                );
                                return entryStart.getTime() < dayEnd.getTime() && entryEndMs > dayStart.getTime();
                              });

                              const overlappingEarlier = dayEntriesForDrop.find((details) => {
                                const entryStart = new Date(details.start_time);
                                const entryEndMs = Math.max(
                                  new Date(details.end_time).getTime(),
                                  entryStart.getTime() + Math.max(details.duration, 60) * 1000
                                );
                                return entryStart.getTime() <= targetTime.getTime() && entryEndMs > targetTime.getTime();
                              });

                              if (overlappingEarlier) {
                                const entryStart = new Date(overlappingEarlier.start_time);
                                const entryEndMs = Math.max(
                                  new Date(overlappingEarlier.end_time).getTime(),
                                  entryStart.getTime() + Math.max(overlappingEarlier.duration, 60) * 1000
                                );
                                targetTime = new Date(entryEndMs);
                              }

                              try {
                                await invoke("create_schedule", {
                                  channelId,
                                  mediaItemId,
                                  startTimeIso: targetTime.toISOString(),
                                  isLocked: true,
                                  explanation: "Manual drag and drop programming",
                                });

                                // Delete original entry if we dragged an existing scheduled card
                                if (originId) {
                                  await invoke("delete_schedule_entry", { entryId: originId });
                                }

                                // Check if there is an overlap conflict with the newly scheduled media
                                const draggedAsset = itemsById.get(mediaItemId);
                                const assetRuntimeSec = Math.max(draggedAsset?.item.runtime || 0, 60);
                                const targetEndTime = new Date(targetTime.getTime() + assetRuntimeSec * 1000);

                                const hasConflictAfterDrop = dayEntriesForDrop.some((other) => {
                                  if (originId && other.id === originId) return false;
                                  const otherStart = new Date(other.start_time);
                                  const otherEndMs = Math.max(
                                    new Date(other.end_time).getTime(),
                                    otherStart.getTime() + Math.max(other.duration, 60) * 1000
                                  );
                                  return (targetTime.getTime() < otherEndMs && targetEndTime.getTime() > otherStart.getTime());
                                });

                                if (hasConflictAfterDrop) {
                                  showToast(originId ? "Program moved (overlaps with another media)!" : "Program scheduled with overlap conflicts!", "error");
                                } else {
                                  showToast(originId ? "Program moved successfully" : "Program scheduled successfully", "success");
                                }

                                fetchSchedule();
                              } catch (err) {
                                showToast(`Action failed: ${err}`, "error");
                                console.error("Move/Schedule insertion failed:", err);
                              }
                            }}
                            className={`group h-[64px] shrink-0 flex items-center ${
                              isCovered ? "justify-start pl-3" : "justify-center"
                            } transition-all duration-200 relative bg-gradient-to-br border-l border-gray-900/20 ${
                              isHalfHour ? "border-b border-dashed border-gray-800/30" : "border-b border-solid border-gray-800/60"
                            } ${
                              isDraggedOver ? "bg-accent/15 border-accent/60 border z-10 scale-[0.99] shadow-[0_0_15px_rgba(6,182,212,0.35)]" : blockColor
                            }`}
                          >
                            {/* Dotted horizontal splitter line */}
                            {isDraggedOver && (
                              <div className="absolute top-1/2 left-0 right-0 border-t border-dotted border-accent/60 z-20 pointer-events-none" />
                            )}

                            {/* Hover highlights for active 15-minute sub-slot */}
                            {isDraggedOver && !hoveredIsBottomHalf && (
                              <div className="absolute top-0 left-0 right-0 bottom-1/2 bg-accent/20 pointer-events-none z-10" />
                            )}
                            {isDraggedOver && hoveredIsBottomHalf && (
                              <div className="absolute top-1/2 left-0 right-0 bottom-0 bg-accent/20 pointer-events-none z-10" />
                            )}

                            <span 
                              className={`select-none font-bold tracking-tighter leading-none transition-all duration-150 z-10 pointer-events-none ${
                                isCovered 
                                  ? `text-[18px] opacity-40 font-extrabold ${textColor}` 
                                  : `text-[32px] ${textColor}`
                              }`}
                              style={{ fontFamily: "'PT Sans', sans-serif" }}
                            >
                              {timeStr}
                            </span>
                          </div>
                        );
                      })}

                      {/* Live Drag Ghost Card Preview (renders full movie/tv show card on drag hover) */}
                      {draggedOverCell && draggedOverCell.dayIdx === dayIdx && (() => {
                        const draggedMediaId = draggedItemId || draggedMediaItemIdRef.current;
                        const draggedAsset = draggedMediaId ? itemsById.get(draggedMediaId) : undefined;
                        if (!draggedAsset) return null;

                        const isBottom = draggedOverCell.isBottomHalf;
                        const previewStartSlot = draggedOverCell.slotIdx + (isBottom ? 0.5 : 0);
                        const previewTopPx = previewStartSlot * 64;
                        const previewDurationSec = Math.max(draggedAsset.item.runtime || 0, 60);
                        const previewHeightPx = Math.min((previewDurationSec / 1800) * 64, (48 - previewStartSlot) * 64);
                        const previewStartTime = new Date(dayStart.getTime() + previewStartSlot * 30 * 60 * 1000);
                        const previewEndTime = new Date(previewStartTime.getTime() + previewDurationSec * 1000);

                        const formatTimeStr = (date: Date) => {
                          return date.toLocaleTimeString("en-US", { hour: "2-digit", minute: "2-digit", hour12: false });
                        };

                        return (
                          <div
                            style={{
                              position: "absolute",
                              top: `${previewTopPx}px`,
                              height: `${previewHeightPx}px`,
                              minHeight: "140px",
                              left: "4%",
                              right: "4%",
                              pointerEvents: "none"
                            }}
                            className="z-30 rounded-lg border-2 border-accent bg-cyan-950/85 backdrop-blur-md p-2 flex flex-col items-center justify-start text-center overflow-hidden shadow-[0_0_25px_rgba(6,182,212,0.5)] animate-pulse"
                          >
                            {/* Poster thumbnail */}
                            <div className="w-full max-w-[100px] aspect-[2/3] bg-black/60 rounded overflow-hidden mb-1.5 border border-cyan-400/40 flex items-center justify-center shrink min-h-0 shadow-lg">
                              <img
                                src={draggedAsset.item.poster_path ? getPosterUrl(draggedAsset.item.poster_path) : getFallbackPosterUrl(draggedAsset.item.id)}
                                alt={draggedAsset.item.title}
                                className="w-full h-full object-contain"
                              />
                            </div>

                            {/* Details text */}
                            <div className="w-full shrink-0 flex flex-col items-center space-y-1">
                              <span className="font-bold text-[10px] text-cyan-200 line-clamp-2 leading-tight">
                                {draggedAsset.item.title}
                              </span>
                              <span className="text-[8.5px] text-cyan-400 font-mono block leading-none font-bold">
                                {formatTimeStr(previewStartTime)} - {formatTimeStr(previewEndTime)}
                              </span>
                              <span className="text-[8.5px] text-gray-300 font-mono block leading-none font-bold">
                                {formatRuntime(draggedAsset.item.runtime)}
                              </span>
                              <span className="text-[7.5px] uppercase tracking-wider bg-accent/20 border border-accent/40 px-1.5 py-0.5 rounded font-bold text-accent font-mono">
                                {draggedAsset.item.media_type}
                              </span>
                            </div>
                          </div>
                        );
                      })()}

                      {/* Scheduled overlay cards (with overnight multi-day rollover clamping across 07:00 boundary) */}
                      {dayEntries.map((details) => {
                        const entryStart = new Date(details.start_time);
                        const entryEnd = new Date(
                          Math.max(
                            new Date(details.end_time).getTime(),
                            entryStart.getTime() + Math.max(details.duration, 60) * 1000
                          )
                        );
                        const isContinuedFromPrev = entryStart.getTime() < dayStart.getTime();
                        const continuesToNext = entryEnd.getTime() > dayEnd.getTime();

                        const clampedStartMs = Math.max(entryStart.getTime(), dayStart.getTime());
                        const clampedEndMs = Math.min(entryEnd.getTime(), dayEnd.getTime());

                        const startOffsetMs = clampedStartMs - dayStart.getTime();
                        const startSlot = startOffsetMs / (30 * 60 * 1000);
                        const topPx = startSlot * 64;
                        const visibleMinutes = Math.max((clampedEndMs - clampedStartMs) / (60 * 1000), 15);
                        const heightPx = (visibleMinutes / 30) * 64;
                        
                        const slotHour = (7 + Math.floor(startSlot / 2)) % 24;
                        let cardStyle = "";
                        let deleteBtnStyle = "";
                        if (slotHour >= 7 && slotHour < 12) {
                          cardStyle = "bg-emerald-950/75 border-emerald-500/40 text-emerald-100 hover:border-emerald-500/80 shadow-[0_0_15px_rgba(16,185,129,0.15)]";
                          deleteBtnStyle = "hover:bg-emerald-800/50 hover:text-red-400";
                        } else if (slotHour >= 12 && slotHour < 17) {
                          cardStyle = "bg-amber-950/75 border-amber-500/40 text-amber-100 hover:border-amber-500/80 shadow-[0_0_15px_rgba(245,158,11,0.15)]";
                          deleteBtnStyle = "hover:bg-amber-800/50 hover:text-red-400";
                        } else if (slotHour >= 17 && slotHour < 22) {
                          cardStyle = "bg-rose-950/75 border-rose-500/40 text-rose-100 hover:border-rose-500/80 shadow-[0_0_15px_rgba(244,63,94,0.15)]";
                          deleteBtnStyle = "hover:bg-rose-800/50 hover:text-red-400";
                        } else {
                          cardStyle = "bg-indigo-950/75 border-indigo-500/40 text-indigo-100 hover:border-indigo-500/80 shadow-[0_0_15px_rgba(99,102,241,0.15)]";
                          deleteBtnStyle = "hover:bg-indigo-800/50 hover:text-red-400";
                        }

                        const formatTimeStr = (date: Date) => {
                          return date.toLocaleTimeString("en-US", { hour: "2-digit", minute: "2-digit", hour12: false });
                        };

                        const layout = entryLayouts.get(details.id) || { leftPercent: 4, rightPercent: 4, hasConflict: false };
                        const { leftPercent, rightPercent, hasConflict } = layout;

                        return (
                          <div
                            key={`${details.id}_${dayIdx}`}
                            draggable={!isContinuedFromPrev}
                            style={{
                              position: "absolute",
                              top: `${topPx}px`,
                              height: `${heightPx}px`,
                              minHeight: "52px",
                              left: `${leftPercent}%`,
                              right: `${rightPercent}%`,
                              WebkitUserDrag: isContinuedFromPrev ? "none" : "element"
                            } as React.CSSProperties}
                            onDragStart={(e) => {
                              if (isContinuedFromPrev) return;
                              draggedMediaItemIdRef.current = details.media_item_id;
                              draggedOriginEntryIdRef.current = details.id;
                              setDraggedItemId(details.media_item_id);
                              setDraggedOriginEntryId(details.id);
                              e.dataTransfer.setData("text/plain", details.media_item_id);
                              e.dataTransfer.setData("originEntryId", details.id);
                              e.dataTransfer.effectAllowed = "move";
                            }}
                            onDragEnd={() => {
                              draggedMediaItemIdRef.current = null;
                              draggedOriginEntryIdRef.current = null;
                              setDraggedItemId(null);
                              setDraggedOriginEntryId(null);
                              setDraggedOverCell(null);
                            }}
                            className={`z-10 rounded border p-2 flex flex-col items-center justify-start transition-all duration-200 select-none group/card text-center overflow-hidden ${isContinuedFromPrev ? "cursor-default border-t-2 border-t-accent/70" : "cursor-grab active:cursor-grabbing"} ${cardStyle} ${
                              hasConflict ? "border-dashed border-red-500/80 shadow-[0_0_15px_rgba(239,68,68,0.25)]" : ""
                            }`}
                          >
                            {isContinuedFromPrev && (
                              <div className="w-full text-[7.5px] font-extrabold tracking-wider text-accent bg-accent/15 border border-accent/30 rounded px-1 py-0.5 mb-1 shrink-0">
                                ↳ CONT. FROM PREV DAY
                              </div>
                            )}
                            {/* Poster thumbnail - enlarged and top-aligned */}
                            {heightPx >= 110 && (
                              <div className="w-full max-w-[100px] aspect-[2/3] bg-black/40 rounded overflow-hidden mb-1.5 border border-white/5 flex items-center justify-center shrink min-h-0 shadow-inner group-hover/card:border-white/20 transition-colors">
                                <img
                                  src={(details.duration !== 0 && details.poster_path) ? getPosterUrl(details.poster_path) : getFallbackPosterUrl(details.media_item_id)}
                                  alt={details.item_title}
                                  className="w-full h-full object-contain"
                                />
                              </div>
                            )}

                            {/* Details text - underneath */}
                            <div className="w-full shrink-0 flex flex-col items-center space-y-0.5">
                              <span className="font-bold text-[10px] text-gray-100 line-clamp-2 leading-tight" title={details.item_title}>
                                {details.item_title}
                              </span>
                              <span className="text-[8.5px] text-gray-400 font-mono block leading-none">
                                {formatTimeStr(entryStart)} - {formatTimeStr(entryEnd)}
                              </span>
                              <span className="text-[8.5px] text-gray-300 font-mono block leading-none font-bold">
                                {formatRuntime(details.duration)}
                              </span>
                              {continuesToNext && (
                                <span className="text-[7.5px] font-extrabold tracking-wider text-amber-300 bg-amber-500/15 border border-amber-500/30 rounded px-1 py-0.5">
                                  CONT. NEXT DAY →
                                </span>
                              )}
                              {heightPx >= 90 && (
                                <span className="text-[7.5px] uppercase tracking-wider bg-black/40 px-1.5 py-0.5 rounded font-bold text-accent/80 font-mono">
                                  {details.media_type}
                                </span>
                              )}
                              {(details.preferred_audio_track != null ||
                                (details.preferred_subtitle_id != null && details.preferred_subtitle_id !== "")) && (
                                <span className="text-[7px] uppercase tracking-wider bg-emerald-500/20 border border-emerald-500/40 px-1.5 py-0.5 rounded font-bold text-emerald-300 font-mono">
                                  AUD/SUB SET
                                </span>
                              )}
                            </div>

                            {/* Audio & Subtitle pre-selector button */}
                            <button
                              type="button"
                              onClick={(e) => {
                                e.stopPropagation();
                                openTrackModal(details);
                              }}
                              title="Select Audio Language & Subtitles for this broadcast"
                              className="absolute top-1 left-1 p-1 rounded bg-black/50 text-gray-300 hover:text-accent hover:bg-black/80 opacity-0 group-hover/card:opacity-100 transition-all cursor-pointer z-20"
                            >
                              <Subtitles size={11} />
                            </button>

                            {/* Delete button */}
                            <button
                              onClick={(e) => {
                                e.stopPropagation();
                                handleDeleteEntry(details.id);
                              }}
                              className={`absolute top-1 right-1 p-0.5 rounded text-white/30 transition-colors ${deleteBtnStyle}`}
                              title="Delete entry"
                            >
                              <X size={12} />
                            </button>
                          </div>
                        );
                      })}
                    </div>
                  );
                })}
              </div>
            </div>
          </div>
        </div>
      </div>

      {/* RIGHT EDGE HOVER HOT-ZONE (Reopens library drawer on edge hover, but NOT during an active drag) */}
      {!isDrawerOpen && (
        <div 
          onMouseEnter={() => setIsDrawerOpen(true)}
          onDragOver={(e) => {
            e.preventDefault();
            // Only re-open the drawer when hovering with an external drag (not from library cards)
            // isDraggingRef is set true on library card dragStart and cleared on dragEnd
            if (!isDraggingRef.current) {
              setIsDrawerOpen(true);
            }
          }}
          className="absolute right-0 top-0 bottom-0 w-4 hover:w-8 z-30 cursor-pointer flex items-center justify-end group transition-all duration-150"
          title="Hover right edge to open Library drawer"
        >
          <div className="w-1.5 h-16 bg-accent/30 rounded-l group-hover:bg-accent group-hover:h-24 group-hover:w-2 transition-all shadow-[0_0_12px_rgba(6,182,212,0.6)] flex items-center justify-center">
            <ChevronLeft size={10} className="text-black opacity-0 group-hover:opacity-100 transition-opacity -ml-0.5" />
          </div>
        </div>
      )}

      {/* COLLAPSIBLE SIDEBAR DRAWER — only mount list DOM when open so drag-over never re-diffs hidden library cards */}
      <div 
        className={`absolute right-0 top-0 bottom-0 w-96 bg-panel/95 border-l border-gray-800 flex flex-col justify-between p-6 z-40 transition-all duration-300 shadow-2xl ${
          isDrawerOpen ? "translate-x-0 opacity-100" : "translate-x-full opacity-0 pointer-events-none"
        }`}
      >
        {isDrawerOpen && (
        <div className="flex flex-col h-full justify-between overflow-hidden">
          <div className="space-y-4 flex-1 flex flex-col overflow-hidden">
            <div className="flex justify-between items-center border-b border-gray-800 pb-3">
              <span className="text-xs font-bold tracking-widest text-accent flex items-center space-x-1.5">
                <Film size={14} />
                <span>COLLECTION ASSETS</span>
              </span>
              <button 
                onClick={() => setIsDrawerOpen(false)}
                className="text-gray-500 hover:text-gray-200 transition-colors"
                title="Close Drawer"
              >
                <X size={16} />
              </button>
            </div>

            <div className="relative flex items-center">
              <Search className="absolute left-2.5 text-gray-500" size={14} />
              <input
                type="text"
                placeholder="Search catalog..."
                value={searchQuery}
                onChange={(e) => {
                  setSearchQuery(e.target.value);
                  setActiveShowName(null);
                }}
                className="w-full bg-gray-950 border border-gray-800 rounded pl-8 pr-2.5 py-1.5 text-xs focus:outline-none focus:border-accent text-accent font-mono"
              />
            </div>

            {/* Scrollable Tag Filters */}
            <div className="flex space-x-1.5 overflow-x-auto w-full scrollbar-none py-1 border-b border-gray-900">
              {libraryTabs.map((tab) => {
                const isSelected = selectedTab === tab;
                const isNotFound = tab === "Not Found";
                let btnStyle = "";
                
                if (isSelected) {
                  if (isNotFound) {
                    btnStyle = "bg-amber-500/15 text-amber-500 border-amber-500/30 font-bold";
                  } else {
                    btnStyle = "bg-accent/15 text-accent border-accent/30 font-bold";
                  }
                } else {
                  if (isNotFound) {
                    btnStyle = "bg-amber-950/5 border border-amber-950/20 text-amber-500/60 hover:text-amber-400";
                  } else {
                    btnStyle = "bg-gray-950 border border-gray-900 text-gray-500 hover:text-gray-300";
                  }
                }

                return (
                  <button
                    key={tab}
                    onClick={() => {
                      setSelectedTab(tab);
                      setActiveShowName(null);
                    }}
                    className={`text-[9px] px-2.5 py-1 rounded transition-all whitespace-nowrap uppercase tracking-wider font-bold ${btnStyle}`}
                  >
                    {tab}
                  </button>
                );
              })}
            </div>

            <div className="flex-1 overflow-y-auto space-y-2 pr-1 scrollbar-thin">
              {(() => {
                if (activeShowName) {
                  const showEpisodes = drawerShowEpisodes;

                  return (
                    <div className="space-y-2">
                      <div className="flex items-center space-x-2 border-b border-gray-900 pb-2.5 mb-2.5">
                        <button
                          onClick={() => setActiveShowName(null)}
                          className="text-accent hover:text-accent/80 font-bold text-[10px] flex items-center space-x-1"
                        >
                          <span>←</span> <span>BACK</span>
                        </button>
                        <span className="text-gray-700">|</span>
                        <span className="text-[10px] font-bold text-gray-400 truncate max-w-[200px] uppercase tracking-wider" title={activeShowName}>
                          {activeShowName}
                        </span>
                      </div>

                      {showEpisodes.length === 0 ? (
                        <div className="text-center text-gray-600 text-xs py-10">
                          No episodes found.
                        </div>
                      ) : (
                        showEpisodes.map((details) => {
                          const parsed = parseEpisodeTitle(details.item.title);
                          return (
                            <div
                              key={details.item.id}
                              draggable={true}
                              style={{ WebkitUserDrag: "element" } as React.CSSProperties}
                              onDragStart={(e) => {
                                isDraggingRef.current = true;
                                draggedMediaItemIdRef.current = details.item.id;
                                setDraggedItemId(details.item.id);
                                e.dataTransfer.setData("text/plain", details.item.id);
                                e.dataTransfer.effectAllowed = "move";
                                setTimeout(() => {
                                  setIsDrawerOpen(false);
                                }, 100);
                              }}
                              onDragEnd={() => {
                                isDraggingRef.current = false;
                                draggedMediaItemIdRef.current = null;
                                draggedOriginEntryIdRef.current = null;
                                setDraggedItemId(null);
                                setDraggedOverCell(null);
                              }}
                              className="p-2 bg-gray-950/60 border border-gray-900 rounded transition-colors text-xs flex items-center space-x-3 hover:border-accent/40 cursor-grab active:cursor-grabbing"
                            >
                              <div className="w-16 h-24 bg-gray-950 rounded overflow-hidden shrink-0 flex items-center justify-center border border-gray-900 shadow pointer-events-none">
                                <img
                                  src={details.item.poster_path ? getPosterUrl(details.item.poster_path) : getFallbackPosterUrl(details.item.id)}
                                  alt={details.item.title}
                                  className="w-full h-full object-cover pointer-events-none"
                                  loading="lazy"
                                />
                              </div>
                              <div className="min-w-0 flex-1 flex flex-col justify-center space-y-0.5 pointer-events-none">
                                <div className="text-[10px] text-gray-400 font-bold truncate pointer-events-none">
                                  {parsed.showName} - S{parsed.season}/E{parsed.episode}
                                </div>
                                <div className="font-bold text-gray-200 text-xs truncate pointer-events-none" title={parsed.epName}>
                                  {parsed.epName}
                                </div>
                                <div className="text-[9px] text-gray-500 mt-0.5 uppercase tracking-wide font-mono pointer-events-none">
                                  EPISODE | {formatRuntime(details.item.runtime)}
                                </div>
                              </div>
                            </div>
                          );
                        })
                      )}
                    </div>
                  );
                }

                const renderList = drawerRenderList;

                if (renderList.length === 0) {
                  return (
                    <div className="h-full flex items-center justify-center text-gray-600 text-xs py-10">
                      No media items found.
                    </div>
                  );
                }

                return renderList.map((entry, idx) => {
                  if ("isShowFolder" in entry) {
                    const group = entry.episodes;
                    const firstItem = group[0];
                    const posterItem = group.find(item => item.item.poster_path);
                    const posterPath = posterItem ? posterItem.item.poster_path : firstItem.item.poster_path;

                    return (
                      <div
                        key={`show_${entry.showName}_${idx}`}
                        onClick={() => setActiveShowName(entry.showName)}
                        className="p-2 bg-gray-950/60 border border-gray-900 rounded transition-colors text-xs flex items-center space-x-3 hover:border-accent/40 cursor-pointer"
                      >
                        <div className="w-16 h-24 bg-gray-950 rounded overflow-hidden shrink-0 flex items-center justify-center border border-gray-900 shadow">
                          <img
                            src={posterPath ? getPosterUrl(posterPath) : getFallbackPosterUrl(entry.showName)}
                            alt={entry.showName}
                            className="w-full h-full object-cover"
                            loading="lazy"
                          />
                        </div>
                        <div className="truncate min-w-0 flex-1">
                          <div className="font-bold truncate text-gray-300">{entry.showName}</div>
                          <div className="text-[9px] text-accent mt-0.5 uppercase tracking-wider font-mono font-bold">
                            TV SHOW | {group.length} {group.length === 1 ? "EPISODE" : "EPISODES"}
                          </div>
                        </div>
                      </div>
                    );
                  }

                  const details = entry;
                  return (
                    <div
                      key={details.item.id}
                      draggable={true}
                      style={{ WebkitUserDrag: "element" } as React.CSSProperties}
                      onDragStart={(e) => {
                        isDraggingRef.current = true;
                        draggedMediaItemIdRef.current = details.item.id;
                        setDraggedItemId(details.item.id);
                        e.dataTransfer.setData("text/plain", details.item.id);
                        e.dataTransfer.effectAllowed = "move";
                        setTimeout(() => {
                          setIsDrawerOpen(false);
                        }, 100);
                      }}
                      onDragEnd={() => {
                        isDraggingRef.current = false;
                        draggedMediaItemIdRef.current = null;
                        draggedOriginEntryIdRef.current = null;
                        setDraggedItemId(null);
                        setDraggedOverCell(null);
                      }}
                      className="p-2 bg-gray-950/60 border border-gray-900 rounded transition-colors text-xs flex items-center space-x-3 hover:border-accent/40 cursor-grab active:cursor-grabbing"
                    >
                      <div className="w-16 h-24 bg-gray-950 rounded overflow-hidden shrink-0 flex items-center justify-center border border-gray-900 shadow pointer-events-none">
                        <img
                          src={details.item.poster_path ? getPosterUrl(details.item.poster_path) : getFallbackPosterUrl(details.item.id)}
                          alt={details.item.title}
                          className="w-full h-full object-cover pointer-events-none"
                          loading="lazy"
                        />
                      </div>
                      <div className="truncate min-w-0 flex-1 pointer-events-none">
                        <div className="font-bold truncate text-gray-300 pointer-events-none">{details.item.title}</div>
                        <div className="text-[9px] text-gray-500 mt-0.5 uppercase tracking-wide font-mono pointer-events-none">
                          {details.item.media_type} | {formatRuntime(details.item.runtime)}
                        </div>
                      </div>
                    </div>
                  );
                });
              })()}
            </div>
          </div>
        </div>
        )}
      </div>
      {/* TEMPLATES SIDE PANEL */}
      {showTemplates && (
        <TemplatesPanel
          channelId={channelId}
          selectedDayIso={startOfWeek.toISOString()}
          onApplied={() => {
            fetchSchedule();
          }}
        />
      )}

      {/* PER-ENTRY AUDIO & SUBTITLE PRE-SELECTION MODAL */}
      {trackModalEntry && (
        <div
          className="fixed inset-0 z-50 bg-black/70 backdrop-blur-sm flex items-center justify-center p-4"
          onClick={() => setTrackModalEntry(null)}
        >
          <div
            className="w-full max-w-md bg-gray-950 border border-accent/40 rounded-xl p-5 shadow-2xl space-y-4 font-mono"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-start justify-between gap-2 border-b border-gray-800 pb-3">
              <div className="min-w-0">
                <p className="text-[9px] font-bold uppercase tracking-widest text-accent flex items-center gap-1.5">
                  <Subtitles size={12} />
                  <span>BROADCAST AUDIO &amp; SUBTITLES</span>
                </p>
                <p className="text-xs font-bold text-gray-100 truncate mt-1">{trackModalEntry.item_title}</p>
                <p className="text-[10px] text-gray-500">
                  {new Date(trackModalEntry.start_time).toLocaleString([], { weekday: "short", hour: "2-digit", minute: "2-digit", hour12: false })}
                </p>
              </div>
              <button
                type="button"
                onClick={() => setTrackModalEntry(null)}
                className="text-gray-500 hover:text-gray-200 p-1 rounded hover:bg-gray-900 cursor-pointer"
              >
                <X size={14} />
              </button>
            </div>

            {modalLoadingTracks ? (
              <div className="py-6 text-center text-xs text-gray-500">Probing audio &amp; subtitle tracks…</div>
            ) : (
              <div className="space-y-3">
                <div>
                  <label className="text-[10px] font-bold text-gray-400 uppercase block mb-1">
                    Audio Language
                  </label>
                  <select
                    value={modalSelectedAudio}
                    onChange={(e) => setModalSelectedAudio(e.target.value)}
                    className="w-full bg-gray-900 border border-gray-800 focus:border-accent rounded px-2.5 py-2 text-xs text-gray-200 focus:outline-none cursor-pointer"
                  >
                    <option value="auto">Auto (Station Default)</option>
                    {modalAudioTracks.map((trk) => {
                      const lang = trk.language && trk.language !== "und" ? trk.language.toUpperCase() : "UND";
                      const layout = trk.channel_layout || (trk.channels === 1 ? "Mono" : trk.channels >= 6 ? "5.1" : "Stereo");
                      const label = `${lang} · ${layout} · ${trk.codec_name.toUpperCase()}${trk.title ? ` — ${trk.title}` : ""}`;
                      return (
                        <option key={trk.index} value={String(trk.index)}>
                          {label}
                        </option>
                      );
                    })}
                  </select>
                </div>

                <div>
                  <label className="text-[10px] font-bold text-gray-400 uppercase block mb-1">
                    Subtitles
                  </label>
                  <select
                    value={modalSelectedSub}
                    onChange={(e) => setModalSelectedSub(e.target.value)}
                    className="w-full bg-gray-900 border border-gray-800 focus:border-accent rounded px-2.5 py-2 text-xs text-gray-200 focus:outline-none cursor-pointer"
                  >
                    <option value="auto">Auto (Station Default)</option>
                    <option value="off">Off (Disabled)</option>
                    {modalSubtitles.map((sub) => (
                      <option key={sub.id} value={sub.id}>
                        {sub.label}
                      </option>
                    ))}
                  </select>
                </div>
              </div>
            )}

            <div className="flex items-center justify-end gap-2 pt-2 border-t border-gray-800">
              <button
                type="button"
                onClick={() => setTrackModalEntry(null)}
                className="px-3 py-1.5 text-[10px] font-bold text-gray-400 hover:text-gray-200 border border-gray-800 rounded cursor-pointer"
              >
                CANCEL
              </button>
              <button
                type="button"
                disabled={modalSavingTracks || modalLoadingTracks}
                onClick={async () => {
                  setModalSavingTracks(true);
                  try {
                    const audioVal = modalSelectedAudio === "auto" ? null : parseInt(modalSelectedAudio, 10);
                    const subVal = modalSelectedSub === "auto" ? null : modalSelectedSub;
                    await invoke("update_schedule_entry_tracks", {
                      entryId: trackModalEntry.id,
                      preferredAudioTrack: Number.isFinite(audioVal as number) ? audioVal : null,
                      preferredSubtitleId: subVal,
                    });
                    showToast(`Saved audio & subtitle pre-selection for "${trackModalEntry.item_title}"`, "success");
                    setTrackModalEntry(null);
                    fetchSchedule();
                  } catch (err) {
                    showToast(`Failed to save tracks: ${err}`, "error");
                  } finally {
                    setModalSavingTracks(false);
                  }
                }}
                className="px-3.5 py-1.5 text-[10px] font-bold bg-accent text-background hover:bg-accent/90 rounded transition-colors disabled:opacity-50 cursor-pointer"
              >
                {modalSavingTracks ? "SAVING…" : "SAVE SELECTION"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
