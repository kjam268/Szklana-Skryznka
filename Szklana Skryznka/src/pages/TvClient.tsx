import React, { useEffect, useRef, useState } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useChannelStore, SubtitleRecordInfo, AudioStreamInfo } from "../store";
import { Globe, Subtitles, ChevronDown, Check, RefreshCw } from "lucide-react";
import {
  DEFAULT_SUBTITLE_STYLE,
  loadSubtitleStyle,
  getSubtitleOverlayStyle,
  renderFormattedSubtitle,
  type SubtitleStyleConfig,
} from "../utils/subtitleStyle";
import { useAppLanguage, t } from "../utils/i18n";

interface SubtitleCue {
  start: number;
  end: number;
  text: string;
}

interface HlsStatus {
  is_streaming: boolean;
  current_file: string | null;
  hls_url: string;
  playout_start_sec: number;
}

function parseSrtToCues(srtText: string): SubtitleCue[] {
  const cues: SubtitleCue[] = [];
  const blocks = srtText.trim().split(/\n\r?\n/);
  for (const block of blocks) {
    const lines = block.split(/\r?\n/);
    if (lines.length >= 2) {
      const timeLine = lines.find((l) => l.includes("-->"));
      if (timeLine) {
        const [startStr, endStr] = timeLine.split("-->").map((s) => s.trim());
        const parseSec = (str: string) => {
          const parts = str.replace(",", ".").split(":");
          if (parts.length === 3) {
            return parseFloat(parts[0]) * 3600 + parseFloat(parts[1]) * 60 + parseFloat(parts[2]);
          }
          return 0;
        };
        const start = parseSec(startStr);
        const end = parseSec(endStr);
        const textLines = lines.slice(lines.indexOf(timeLine) + 1).filter(l => !/^\d+$/.test(l.trim())).join("\n");
        if (textLines) {
          cues.push({ start, end, text: textLines });
        }
      }
    }
  }
  return cues;
}


export const TvClient: React.FC = () => {
  const { playoutState, fetchPlayoutState, channels, fetchChannels, activeChannelId, setActiveChannelId } = useChannelStore();
  const [defaultSubLang, setDefaultSubLang] = useState<string>("en");
  const [defaultAudioLang, setDefaultAudioLang] = useState<string>("en");

  // Initialize channel from URL (?channel=...) and listen for tv-channel-changed events
  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const chParam = params.get("channel");
    if (chParam) {
      setActiveChannelId(chParam);
    }
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    listen<string>("tv-channel-changed", (event) => {
      if (event.payload) setActiveChannelId(event.payload);
    }).then((fn) => {
      if (cancelled) { fn(); return; }
      unlisten = fn;
    }).catch(() => {});

    invoke<Record<string, string>>("get_all_settings")
      .then((all) => {
        if (cancelled) return;
        if (all["default_subtitle_lang"]) setDefaultSubLang(all["default_subtitle_lang"].toLowerCase());
        if (all["default_audio_lang"]) setDefaultAudioLang(all["default_audio_lang"].toLowerCase());
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      if (unlisten) unlisten();
    };
  }, [setActiveChannelId]);

  const videoRef = useRef<HTMLVideoElement>(null);
  const [hlsSrc, setHlsSrc] = useState<string>("");
  const hlsSrcRef = useRef<string>("");
  useEffect(() => { hlsSrcRef.current = hlsSrc; }, [hlsSrc]);
  // Track which file is currently playing to avoid redundant src resets
  const hlsFileRef = useRef<string | null>(null);
  // Store the playout_start_sec from ffmpeg so we can sync position on connect
  const hlsPlayoutStartRef = useRef<number>(0);
  const hlsRetryCountRef = useRef<number>(0);
  const hlsRetryTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(() => {
    return () => {
      if (hlsRetryTimerRef.current) clearTimeout(hlsRetryTimerRef.current);
    };
  }, []);

  // Subtitles & Audio Track state
  const [subtitles, setSubtitles] = useState<SubtitleRecordInfo[]>([]);
  const [selectedSubtitleId, setSelectedSubtitleId] = useState<string>("off");
  const [currentCues, setCurrentCues] = useState<SubtitleCue[]>([]);
  const [activeCueText, setActiveCueText] = useState<string>("");
  const [vttTrackUrl, setVttTrackUrl] = useState<string>("");
  const uiLang = useAppLanguage();
  const [showControls, setShowControls] = useState(false);
  const [cursorHidden, setCursorHidden] = useState(false);
  const [isMuted, setIsMuted] = useState(false);
  const [volume, setVolume] = useState(1);
  const hideControlsTimerRef = useRef<number | null>(null);
  const [subStyle, setSubStyle] = useState<SubtitleStyleConfig>(DEFAULT_SUBTITLE_STYLE);
  const [showIntroCard, setShowIntroCard] = useState(false);

  const revealControls = (persist = false) => {
    setShowControls(true);
    setCursorHidden(false);
    if (hideControlsTimerRef.current) window.clearTimeout(hideControlsTimerRef.current);
    if (!persist && !isPaused && !showAudioMenu && !showSubMenu) {
      hideControlsTimerRef.current = window.setTimeout(() => {
        setShowControls(false);
        setCursorHidden(true);
      }, 5000);
    }
  };

  useEffect(() => {
    return () => {
      if (hideControlsTimerRef.current) window.clearTimeout(hideControlsTimerRef.current);
    };
  }, []);

  useEffect(() => {
    loadSubtitleStyle().then(setSubStyle);
    const onSubStyle = (e: Event) => {
      const custom = e as CustomEvent<SubtitleStyleConfig>;
      if (custom.detail) setSubStyle(custom.detail);
    };
    window.addEventListener("subtitle-style-changed", onSubStyle);
    return () => window.removeEventListener("subtitle-style-changed", onSubStyle);
  }, []);
  const [showSubMenu, setShowSubMenu] = useState(false);

  const [availableAudioTracks, setAvailableAudioTracks] = useState<AudioStreamInfo[]>([]);
  const [selectedAudioTrackIdx, setSelectedAudioTrackIdx] = useState<number>(0);
  const [showAudioMenu, setShowAudioMenu] = useState(false);
  const [isPaused, setIsPaused] = useState(false);

  // Sync EPG State periodically
  useEffect(() => {
    fetchChannels();
  }, [fetchChannels]);

  useEffect(() => {
    const channelId = activeChannelId || channels[0]?.id || "chan_default";
    fetchPlayoutState(channelId, new Date().toISOString());

    const slowInterval = setInterval(() => {
      fetchPlayoutState(channelId, new Date().toISOString());
    }, 6000);

    return () => clearInterval(slowInterval);
  }, [activeChannelId, channels, fetchPlayoutState]);

  const activeEntry = playoutState?.active_entry;

  useEffect(() => {
    const checkIntro = () => {
      if (!activeEntry) { setShowIntroCard(false); return; }
      const elapsedSec = (Date.now() - new Date(activeEntry.start_time).getTime()) / 1000;
      setShowIntroCard(elapsedSec >= 0 && elapsedSec < 120);
    };
    checkIntro();
    const t = setInterval(checkIntro, 2000);
    return () => clearInterval(t);
  }, [activeEntry]);
  const isAudioOnly = activeEntry?.file_path
    ? (activeEntry.file_path.toLowerCase().endsWith(".mp3") ||
       activeEntry.file_path.toLowerCase().endsWith(".aac") ||
       activeEntry.file_path.toLowerCase().endsWith(".wav") ||
       activeEntry.file_path.toLowerCase().endsWith(".flac"))
    : false;

  // ── Play Count: 60-second confirmed-viewing threshold (mirrors OnAir.tsx) ───
  const tvPlayCountTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const tvLastRecordedEntryRef = useRef<string | null>(null);

  useEffect(() => {
    if (tvPlayCountTimerRef.current) {
      clearTimeout(tvPlayCountTimerRef.current);
      tvPlayCountTimerRef.current = null;
    }

    const entryId = activeEntry?.media_item_id;
    if (!entryId) return;
    // Avoid double-counting the same session
    if (tvLastRecordedEntryRef.current === entryId) return;

    const entryStartMs = activeEntry?.start_time
      ? new Date(activeEntry.start_time).getTime()
      : Date.now();

    tvPlayCountTimerRef.current = setTimeout(() => {
      const elapsed = Math.round((Date.now() - entryStartMs) / 1000);
      invoke("record_movie_played", {
        mediaItemId: entryId,
        channelId: activeChannelId || channels[0]?.id || "chan_default",
        durationAired: Math.max(elapsed, 60),
      }).catch(err => console.warn("TV: Failed to record play count:", err));
      tvLastRecordedEntryRef.current = entryId;
    }, 60_000);

    return () => {
      if (tvPlayCountTimerRef.current) {
        clearTimeout(tvPlayCountTimerRef.current);
        tvPlayCountTimerRef.current = null;
      }
    };
  }, [activeEntry?.media_item_id, activeChannelId, channels]);
  // ──────────────────────────────────────────────────────

  const isWebCompatible = isAudioOnly;

  const getPosterUrl = (path?: string) => {
    if (!path) return "";
    if (path.startsWith("http://") || path.startsWith("https://")) {
      return path;
    }
    return convertFileSrc(path);
  };

  const getFallbackPosterUrl = (_itemId: string) => "/no_poster_black.svg";

  // Helper: build human-readable label for an audio stream
  const buildAudioLabel = (track: AudioStreamInfo): string => {
    const lang = track.language && track.language !== "und" ? track.language.toUpperCase() : "UND";
    const layout = track.channel_layout || (track.channels >= 6 ? "5.1" : "Stereo");
    const codec = track.codec_name.toUpperCase();
    const title = track.title ? ` — ${track.title}` : "";
    const defTag = track.is_default ? " ✓" : "";
    return `${lang} — ${layout} (${codec}${title})${defTag}`;
  };

  const [subOffsetMs, setSubOffsetMs] = useState<number>(0);

  // Fetch subtitles (universal: external + embedded) and audio tracks
  // Immediately clears previous channel/entry cues & guards async replies with `cancelled` so subtitles never mix across channels
  useEffect(() => {
    setSubtitles([]);
    setSelectedSubtitleId("off");
    setCurrentCues([]);
    setActiveCueText("");
    setVttTrackUrl("");
    setSubOffsetMs(0);
    setAvailableAudioTracks([]);
    setSelectedAudioTrackIdx(0);

    if (!activeEntry?.media_item_id) {
      return;
    }

    let cancelled = false;

    invoke<SubtitleRecordInfo[]>("get_media_subtitles", {
      mediaItemId: activeEntry.media_item_id,
      filePath: activeEntry.file_path || null,
    })
      .then((res) => {
        if (cancelled) return;
        setSubtitles(res || []);
        const prefSub = res?.find(s => s.language?.toLowerCase().startsWith(defaultSubLang));
        const defaultSub = prefSub || res?.find(s => s.is_default === 1) || res?.[0];
        if (defaultSub) {
          setSelectedSubtitleId(defaultSub.id);
        } else {
          setSelectedSubtitleId("off");
        }
      })
      .catch((err) => {
        if (cancelled) return;
        console.error("Failed to fetch subtitles in TV client:", err);
        setSubtitles([]);
      });

    // Probe real audio streams
    if (activeEntry.file_path) {
      invoke<{ audio: AudioStreamInfo[] }>("list_media_streams", { path: activeEntry.file_path })
        .then((streams) => {
          if (cancelled) return;
          const audioTracks = streams.audio || [];
          setAvailableAudioTracks(audioTracks);
          const prefIdx = audioTracks.findIndex(t => t.language?.toLowerCase().startsWith(defaultAudioLang));
          const defaultIdx = prefIdx >= 0 ? prefIdx : audioTracks.findIndex(t => t.is_default);
          setSelectedAudioTrackIdx(defaultIdx >= 0 ? defaultIdx : 0);
        })
        .catch(() => {
          if (cancelled) return;
          const fallback: AudioStreamInfo[] = [{
            index: 0, codec_name: "aac", codec_long_name: "AAC",
            sample_rate: 48000, channels: 2, channel_layout: "Stereo",
            language: activeEntry.audio_language || "und", bitrate: 0,
            title: undefined, is_default: true
          }];
          setAvailableAudioTracks(fallback);
          setSelectedAudioTrackIdx(0);
        });
    }

    return () => {
      cancelled = true;
    };
  }, [activeChannelId, activeEntry?.id, activeEntry?.media_item_id, activeEntry?.file_path]);

  // Load and parse selected subtitle track via Tauri IPC
  useEffect(() => {
    if (selectedSubtitleId === "off" || !selectedSubtitleId) {
      setCurrentCues([]);
      setActiveCueText("");
      setVttTrackUrl("");
      setSubOffsetMs(0);
      return;
    }

    const sub = subtitles.find(s => s.id === selectedSubtitleId);
    if (!sub) {
      setCurrentCues([]);
      setActiveCueText("");
      setVttTrackUrl("");
      setSubOffsetMs(0);
      return;
    }

    let cancelled = false;
    let createdUrl: string | null = null;
    const trackIndex = (sub as SubtitleRecordInfo).track_index;
    invoke<string>("read_subtitle_content", {
      filePath: sub.file_path || activeEntry?.file_path || null,
      subtitleId: sub.id,
      trackIndex: trackIndex !== undefined ? trackIndex : null,
    })
      .then(text => {
        if (cancelled) return;
        const cues = parseSrtToCues(text);
        setCurrentCues(cues);
        const vttText = "WEBVTT\n\n" + text.replace(/(\d{2}:\d{2}:\d{2}),(\d{3})/g, "$1.$2");
        const blob = new Blob([vttText], { type: "text/vtt" });
        createdUrl = URL.createObjectURL(blob);
        setVttTrackUrl(createdUrl);

        // Confidence-gated Auto-Sync (embedded = 0ms, cached DB offset, Tier 1 ref track, or Tier 2 audio VAD)
        if (activeEntry?.file_path) {
          invoke<{ offset_ms: number; confidence: number; method: string; applied: boolean }>(
            "auto_sync_subtitle",
            {
              subtitleId: sub.id,
              filePath: activeEntry.file_path,
              forceRecompute: false,
            }
          )
            .then((syncRes) => {
              if (cancelled) return;
              setSubOffsetMs(syncRes.offset_ms || 0);
            })
            .catch(() => {});
        }
      })
      .catch(err => {
        if (cancelled) return;
        console.error("Failed to load subtitle content in TV Client:", err);
        setCurrentCues([]);
        setVttTrackUrl("");
      });

    return () => {
      cancelled = true;
      if (createdUrl) URL.revokeObjectURL(createdUrl);
    };
  }, [selectedSubtitleId, subtitles, activeEntry?.file_path]);

  const playoutPosMsRef = useRef<number>(0);
  useEffect(() => {
    playoutPosMsRef.current = playoutState?.playout_position_ms ?? 0;
  }, [playoutState?.playout_position_ms]);

  // Update active subtitle cue text on playback tick with high frequency
  useEffect(() => {
    if (currentCues.length === 0) {
      setActiveCueText("");
      return;
    }

    const updateCue = () => {
      let currentSec = 0;
      if (videoRef.current && !videoRef.current.paused) {
        currentSec = videoRef.current.currentTime;
      } else if (tvHlsVideoRef.current && !tvHlsVideoRef.current.paused) {
        currentSec = hlsPlayoutStartRef.current + tvHlsVideoRef.current.currentTime;
      } else if (activeEntry?.start_time) {
        const startMs = new Date(activeEntry.start_time).getTime();
        const nowMs = Date.now();
        currentSec = Math.max(0, (nowMs - startMs) / 1000);
      } else if (playoutPosMsRef.current) {
        currentSec = playoutPosMsRef.current / 1000;
      }

      const adjustedSec = currentSec + subOffsetMs / 1000;

      // Binary search sorted cues (O(log N)) and avoid redundant React state writes when unchanged
      let lo = 0, hi = currentCues.length - 1, found = "";
      while (lo <= hi) {
        const mid = (lo + hi) >>> 1;
        const c = currentCues[mid];
        if (adjustedSec < c.start) {
          hi = mid - 1;
        } else if (adjustedSec > c.end) {
          lo = mid + 1;
        } else {
          found = c.text;
          break;
        }
      }
      setActiveCueText((prev) => (prev === found ? prev : found));
    };

    updateCue();
    const hlsEl = tvHlsVideoRef.current;
    const vidEl = videoRef.current;
    hlsEl?.addEventListener("timeupdate", updateCue);
    vidEl?.addEventListener("timeupdate", updateCue);
    const interval = setInterval(updateCue, 100);
    return () => {
      clearInterval(interval);
      hlsEl?.removeEventListener("timeupdate", updateCue);
      vidEl?.removeEventListener("timeupdate", updateCue);
    };
  }, [currentCues, activeEntry?.start_time, subOffsetMs]);

  // Poll get_hls_status — pick up stream started by OnAir Monitor.
  // If no stream is running but we have an active EPG entry, auto-start the transcoder
  // so TvClient works independently without requiring OnAir to be open.
  const autoStartFileRef = useRef<string | null>(null);
  useEffect(() => {
    let cancelled = false;
    const poll = async () => {
      try {
        const status = await invoke<HlsStatus>("get_hls_status");
        if (cancelled) return;
        if (status.is_streaming && status.current_file) {
          // Stream already running (by OnAir or a previous auto-start) — detect file OR restart changes
          const streamSig = `${status.current_file}|${status.playout_start_sec.toFixed(1)}`;
          if (streamSig !== hlsFileRef.current) {
            hlsFileRef.current = streamSig;
            hlsPlayoutStartRef.current = status.playout_start_sec;
            setHlsSrc(`${status.hls_url}?t=${Date.now()}`);
          }
        } else {
          // No stream running — auto-start if we have an active non-audio file
          const filePath = playoutState?.active_entry?.file_path;
          const posMs = playoutPosMsRef.current;
          if (filePath && filePath !== autoStartFileRef.current && !isAudioOnly) {
            autoStartFileRef.current = filePath;
            hlsFileRef.current = null; // will be set after transcode starts
            try {
              await invoke<string>("start_transcode", {
                filePath,
                startTimeSec: posMs / 1000,
                audioTrackIndex: null,
                channelId: activeChannelId || channels[0]?.id || "chan_default",
              });
              if (cancelled) return;
              // Fetch updated status to get the real hls_url
              const newStatus = await invoke<HlsStatus>("get_hls_status");
              if (cancelled) return;
              hlsFileRef.current = `${newStatus.current_file}|${newStatus.playout_start_sec.toFixed(1)}`;
              hlsPlayoutStartRef.current = newStatus.playout_start_sec;
              setHlsSrc(`${newStatus.hls_url}?t=${Date.now()}`);
            } catch (err) {
              console.error("TvClient auto-start transcode failed:", err);
              autoStartFileRef.current = null;
            }
          } else if (!filePath) {
            // Nothing scheduled — clear
            if (hlsFileRef.current !== null) {
              hlsFileRef.current = null;
              autoStartFileRef.current = null;
              setHlsSrc("");
            }
          }
        }
      } catch {
        // Silently ignore — stream may just be starting
      }
    };

    poll();
    const id = setInterval(poll, 5000);
    return () => {
      cancelled = true;
      clearInterval(id);
    };
  }, [playoutState?.active_entry?.file_path, isAudioOnly]);

  // HLS playout effect: on src change, ensure video plays immediately
  const tvHlsVideoRef = useRef<HTMLVideoElement>(null);
  useEffect(() => {
    if (!hlsSrc || isWebCompatible) return;
    const video = tvHlsVideoRef.current;
    if (!video) return;
    // The video element already has autoPlay, but we also call play() here in case
    // the browser deferred it. No seek needed — HLS live naturally seeks to the live edge,
    // which is the same content frame OnAir Monitor is showing.
    video.play().catch(err => console.warn("TV Client HLS play error:", err));
  }, [hlsSrc, isWebCompatible]);

  // Synchronize playout offset for direct playout files
  useEffect(() => {
    if (activeEntry && isWebCompatible && videoRef.current) {
      const targetSec = playoutState?.playout_position_ms ? playoutState.playout_position_ms / 1000 : 0;
      const currentVideoTime = videoRef.current.currentTime;
      if (Math.abs(currentVideoTime - targetSec) > 2.0) {
        videoRef.current.currentTime = targetSec;
      }
      videoRef.current.play().catch((err) => console.warn("TV client auto-play error:", err));
    }
  }, [activeEntry?.id, isWebCompatible, playoutState?.playout_position_ms]);

  const handleAudioTrackSelect = (_track: AudioStreamInfo, newIdx: number) => {
    const prevIdx = selectedAudioTrackIdx;
    setSelectedAudioTrackIdx(newIdx);
    setShowAudioMenu(false);
    // For direct playout (audio-only), try HTMLMediaElement.audioTracks
    if (videoRef.current && (videoRef.current as any).audioTracks) {
      const at = (videoRef.current as any).audioTracks;
      for (let i = 0; i < at.length; i++) {
        at[i].enabled = (i === newIdx);
      }
    }
    // For HLS: restart transcoder with the 0-based audio stream index (for -map 0:a:<idx>)
    if (hlsSrc && activeEntry?.file_path && newIdx !== prevIdx) {
      const targetSec = playoutState?.playout_position_ms ? playoutState.playout_position_ms / 1000 : 0;
      setHlsSrc("");
      invoke<string>("start_transcode", {
        filePath: activeEntry.file_path,
        startTimeSec: targetSec,
        audioTrackIndex: newIdx,
        channelId: activeChannelId || channels[0]?.id || "chan_default",
        forceRestart: true,
      })
        .then(() => setHlsSrc(`http://127.0.0.1:8098/hls/stream.m3u8?t=${Date.now()}&a=${newIdx}`))
        .catch((err) => console.error("TV audio track switch failed:", err));
    }
  };

  return (
    <div 
      className={`w-screen h-screen bg-black overflow-hidden flex items-center justify-center relative select-none group ${cursorHidden ? "cursor-none" : ""}`}
      onMouseMove={() => revealControls(false)}
      onClick={(e) => {
        if ((e.target as HTMLElement).closest("[data-tv-controls]")) return;
        if (showControls || showAudioMenu || showSubMenu) {
          if (hideControlsTimerRef.current) window.clearTimeout(hideControlsTimerRef.current);
          setShowControls(false);
          setShowAudioMenu(false);
          setShowSubMenu(false);
        } else {
          revealControls(false);
        }
      }}
    >
      {activeEntry?.file_path ? (
        <div className="w-full h-full relative flex items-center justify-center">
          {isWebCompatible ? (
            <video
              key={`${activeEntry.id}|${activeEntry.file_path}`}
              ref={videoRef}
              src={convertFileSrc(activeEntry.file_path)}
              className="w-full h-full object-contain"
              autoPlay
              muted={false}
              loop={false}
              onError={() => {
                console.warn("Direct video playout failed for file.");
              }}
            >
              {vttTrackUrl && (
                <track src={vttTrackUrl} kind="subtitles" srcLang="en" label="Subtitles" default />
              )}
            </video>
          ) : hlsSrc ? (
            <video
              key={hlsSrc}
              ref={tvHlsVideoRef}
              src={hlsSrc}
              className="w-full h-full object-contain"
              autoPlay
              muted={false}
              loop={false}
              playsInline
              crossOrigin="anonymous"
              onCanPlay={(e) => {
                hlsRetryCountRef.current = 0;
                const v = e.target as HTMLVideoElement;
                // Seek to live edge: seekable.end(0) gives the most recently transcoded position.
                // This ensures TvClient is in sync with OnAir which is also at the live edge.
                if (v.seekable.length > 0) {
                  v.currentTime = v.seekable.end(0);
                }
                v.play().catch(err => console.warn("TV Client HLS canplay error:", err));
              }}
              onError={(e) => {
                console.warn("TV Client HLS video error — reattaching:", (e.target as HTMLVideoElement).error);
                const attempt = hlsRetryCountRef.current;
                if (attempt >= 5) return;
                hlsRetryCountRef.current = attempt + 1;
                if (hlsRetryTimerRef.current) clearTimeout(hlsRetryTimerRef.current);
                const delayMs = Math.min(1500 * Math.pow(2, attempt), 12000);
                hlsRetryTimerRef.current = setTimeout(() => {
                  hlsFileRef.current = null;
                  setHlsSrc(`http://127.0.0.1:8098/hls/stream.m3u8?t=${Date.now()}`);
                }, delayMs);
              }}
            />
          ) : (
            <div className="w-full h-full flex flex-col items-center justify-center bg-black space-y-4 p-8 text-center">
              <RefreshCw size={36} className="text-onair animate-spin" />
              <div className="text-onair text-sm font-bold tracking-widest uppercase font-mono">
                CONNECTING TO UNIVERSAL LIVE TV BROADCAST...
              </div>
              <div className="text-xs text-gray-500 max-w-sm leading-relaxed font-mono">
                Launching background stream encoder and syncing live position...
              </div>
            </div>
          )}

          {/* ON-SCREEN SUBTITLE OVERLAY (Respects user size, position, color, background & SRT tags) */}
          {activeCueText && (
            <div
              style={getSubtitleOverlayStyle(subStyle, { liftBottom: showControls && !!activeEntry })}
              className="absolute left-1/2 -translate-x-1/2 font-sans font-extrabold rounded-lg backdrop-blur-md pointer-events-none z-30 max-w-[85%] text-center leading-relaxed transition-all duration-300"
            >
              {renderFormattedSubtitle(activeCueText)}
            </div>
          )}

          {/* FIRST 2 MINUTES MOVIE INTRO CARD — Top-left broadcast strip (clear of subtitles & controls) */}
          {activeEntry && showIntroCard && !showControls && (
            <div className="absolute top-7 left-8 z-20 max-w-md bg-gradient-to-r from-black/80 via-black/65 to-black/35 backdrop-blur-md border border-white/10 border-l-[3px] border-l-cyan-400 rounded-r-xl px-4 py-3 shadow-2xl pointer-events-none transition-all duration-500">
              <div className="text-[9.5px] font-mono font-bold uppercase tracking-[0.16em] text-cyan-400/95 mb-0.5 truncate">
                {t("now_playing", uiLang)}{activeEntry.year ? ` · ${activeEntry.year}` : ""}{activeEntry.director ? ` · ${uiLang === "fr" ? "Réal." : "Dir."} ${activeEntry.director}` : ""}
              </div>
              <div className="text-white font-bold text-lg leading-snug tracking-tight drop-shadow">
                {activeEntry.item_title}
              </div>
              {activeEntry.synopsis && activeEntry.synopsis !== "Scanned local content" && (
                <p className="text-gray-200/85 text-xs leading-relaxed line-clamp-2 font-sans mt-1">
                  {activeEntry.synopsis}
                </p>
              )}
            </div>
          )}

          {/* UNIFIED BOTTOM CINEMATIC OVERLAY (matches Web Player: metadata above, frosted control bar below, no remaining-time bar) */}
          <div
            data-tv-controls="true"
            className={`absolute bottom-0 left-0 right-0 z-30 flex flex-col transition-all duration-300 ${
              showControls || showAudioMenu || showSubMenu
                ? "opacity-100 translate-y-0 pointer-events-auto"
                : "opacity-0 translate-y-2 pointer-events-none"
            }`}
          >
            <div className="absolute inset-0 bg-gradient-to-t from-black/95 via-black/75 to-transparent pointer-events-none" />

            {activeEntry && (
              <div className="relative z-10 flex items-end gap-5 px-7 pt-14 pb-3">
                <div className="w-16 h-24 rounded-lg overflow-hidden shadow-2xl border border-white/15 shrink-0 hidden sm:flex items-center justify-center bg-zinc-950">
                  <img
                    src={activeEntry.poster_path ? getPosterUrl(activeEntry.poster_path) : getFallbackPosterUrl(activeEntry.media_item_id || activeEntry.id)}
                    alt={activeEntry.item_title}
                    onError={(e) => {
                      (e.target as HTMLImageElement).src = getFallbackPosterUrl(activeEntry.media_item_id || activeEntry.id);
                    }}
                    className="w-full h-full object-cover"
                  />
                </div>
                <div className="flex-1 min-w-0 space-y-1">
                  <div className="flex items-baseline gap-3 flex-wrap">
                    <h2 className="text-white font-extrabold text-xl leading-tight tracking-tight drop-shadow-lg">
                      {activeEntry.item_title}
                    </h2>
                    {activeEntry.year && (
                      <span className="text-gray-400 text-xs font-mono shrink-0">{activeEntry.year}</span>
                    )}
                  </div>
                  {activeEntry.director && (
                    <div className="text-cyan-400 text-xs font-semibold tracking-wide">
                      {uiLang === "fr" ? "Réal." : "Dir."} {activeEntry.director}
                    </div>
                  )}
                  {activeEntry.synopsis && activeEntry.synopsis !== "Scanned local content" && (
                    <p className="text-gray-300 text-xs leading-relaxed line-clamp-2 max-w-2xl font-sans">
                      {activeEntry.synopsis}
                    </p>
                  )}
                  <div className="flex items-center gap-2 pt-0.5 flex-wrap">
                    <span className="text-[9px] font-bold tracking-widest uppercase px-2 py-0.5 rounded bg-cyan-500/20 text-cyan-300 border border-cyan-500/30">
                      {activeEntry.media_type}
                    </span>
                  </div>
                </div>
              </div>
            )}

            {/* DEDICATED FROSTED CONTROL BAR */}
            <div className="relative z-20 flex items-center gap-2.5 flex-wrap px-7 py-3 bg-[#090b12]/80 backdrop-blur-md border-t border-white/10 font-sans">
              <button
                onClick={() => {
                  const vid = isWebCompatible ? videoRef.current : tvHlsVideoRef.current;
                  if (!vid) return;
                  if (isPaused) { vid.play().catch(() => {}); setIsPaused(false); revealControls(false); }
                  else          { vid.pause(); setIsPaused(true); revealControls(true); }
                }}
                className="inline-flex items-center gap-1.5 px-3.5 py-2 bg-white/15 hover:bg-white/25 text-xs text-white border border-white/20 rounded-lg font-semibold transition-all"
              >
                <span>{isPaused ? "▶" : "⏸"}</span>
                <span>{isPaused ? t("play", uiLang) : t("pause", uiLang)}</span>
              </button>

              <div className="inline-flex items-center gap-2">
                <button
                  onClick={() => {
                    const vid = isWebCompatible ? videoRef.current : tvHlsVideoRef.current;
                    const nextMuted = !isMuted;
                    setIsMuted(nextMuted);
                    if (vid) vid.muted = nextMuted;
                  }}
                  className="inline-flex items-center px-3 py-2 bg-white/15 hover:bg-white/25 text-xs text-white border border-white/20 rounded-lg font-semibold transition-all"
                >
                  {isMuted || volume === 0 ? "🔇" : "🔊"}
                </button>
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.02}
                  value={isMuted ? 0 : volume}
                  onChange={(e) => {
                    const v = parseFloat(e.target.value);
                    setVolume(v);
                    setIsMuted(v === 0);
                    const vid = isWebCompatible ? videoRef.current : tvHlsVideoRef.current;
                    if (vid) { vid.volume = v; vid.muted = v === 0; }
                  }}
                  className="w-24 accent-cyan-400 cursor-pointer"
                />
              </div>

              <div className="flex-1 min-w-[8px]" />

              {/* Audio Language Upward Popup */}
              <div className="relative">
                <button
                  onClick={() => { setShowAudioMenu(!showAudioMenu); setShowSubMenu(false); revealControls(true); }}
                  className={`inline-flex items-center gap-1.5 px-3.5 py-2 text-xs border rounded-lg font-semibold transition-all ${
                    showAudioMenu
                      ? "bg-cyan-500/25 border-cyan-400/70 text-cyan-200"
                      : "bg-white/15 hover:bg-white/25 text-white border-white/20"
                  }`}
                >
                  <Globe size={13} className="text-cyan-400" />
                  <span className="max-w-[130px] truncate">
                    {availableAudioTracks[selectedAudioTrackIdx]
                      ? buildAudioLabel(availableAudioTracks[selectedAudioTrackIdx])
                      : t("audio", uiLang)}
                  </span>
                  <ChevronDown size={12} />
                </button>

                {showAudioMenu && (
                  <div className="absolute bottom-full right-0 mb-2 w-60 bg-[#0f121c]/95 backdrop-blur-xl border border-white/20 rounded-xl shadow-2xl z-40 p-1.5 text-xs">
                    <div className="px-2.5 py-1.5 text-[10px] font-bold text-cyan-400 border-b border-white/10 uppercase tracking-wider mb-1">
                      {t("audio", uiLang)}
                    </div>
                    {availableAudioTracks.map((trk, i) => (
                      <button
                        key={trk.index}
                        onClick={() => handleAudioTrackSelect(trk, i)}
                        className={`w-full text-left px-2.5 py-2 rounded-lg flex items-center justify-between hover:bg-white/10 transition-colors ${
                          selectedAudioTrackIdx === i ? "bg-cyan-500/20 text-cyan-300 font-bold" : "text-gray-200"
                        }`}
                      >
                        <span className="truncate">{buildAudioLabel(trk)}</span>
                        {selectedAudioTrackIdx === i && <Check size={14} className="text-cyan-400 shrink-0 ml-1" />}
                      </button>
                    ))}
                  </div>
                )}
              </div>

              {/* Subtitles Upward Popup */}
              <div className="relative">
                <button
                  onClick={() => { setShowSubMenu(!showSubMenu); setShowAudioMenu(false); revealControls(true); }}
                  className={`inline-flex items-center gap-1.5 px-3.5 py-2 text-xs border rounded-lg font-semibold transition-all ${
                    selectedSubtitleId !== "off" || showSubMenu
                      ? "bg-cyan-500/25 border-cyan-400/70 text-cyan-200"
                      : "bg-white/15 hover:bg-white/25 text-white border-white/20"
                  }`}
                >
                  <Subtitles size={13} className="text-cyan-400" />
                  <span className="max-w-[130px] truncate">
                    {selectedSubtitleId === "off"
                      ? t("subtitles", uiLang)
                      : subtitles.find(s => s.id === selectedSubtitleId)?.label || t("subtitles", uiLang)}
                  </span>
                  <ChevronDown size={12} />
                </button>

                {showSubMenu && (
                  <div className="absolute bottom-full right-0 mb-2 w-56 bg-[#0f121c]/95 backdrop-blur-xl border border-white/20 rounded-xl shadow-2xl z-40 p-1.5 text-xs">
                    <div className="px-2.5 py-1.5 text-[10px] font-bold text-cyan-400 border-b border-white/10 uppercase tracking-wider mb-1">
                      {t("subtitles", uiLang)}
                    </div>
                    <button
                      onClick={() => { setSelectedSubtitleId("off"); setShowSubMenu(false); revealControls(false); }}
                      className={`w-full text-left px-2.5 py-2 rounded-lg flex items-center justify-between hover:bg-white/10 transition-colors ${
                        selectedSubtitleId === "off" ? "bg-cyan-500/20 text-cyan-300 font-bold" : "text-gray-200"
                      }`}
                    >
                      <span>{t("subtitles_off", uiLang)}</span>
                      {selectedSubtitleId === "off" && <Check size={14} className="text-cyan-400" />}
                    </button>
                    {subtitles.map((sub) => (
                      <button
                        key={sub.id}
                        onClick={() => { setSelectedSubtitleId(sub.id); setShowSubMenu(false); revealControls(false); }}
                        className={`w-full text-left px-2.5 py-2 rounded-lg flex items-center justify-between hover:bg-white/10 transition-colors ${
                          selectedSubtitleId === sub.id ? "bg-cyan-500/20 text-cyan-300 font-bold" : "text-gray-200"
                        }`}
                      >
                        <span className="truncate">{sub.label}</span>
                        {selectedSubtitleId === sub.id && <Check size={14} className="text-cyan-400 shrink-0 ml-1" />}
                      </button>
                    ))}
                  </div>
                )}
              </div>

              <button
                onClick={() => {
                  if (!document.fullscreenElement) document.documentElement.requestFullscreen?.().catch(() => {});
                  else document.exitFullscreen?.().catch(() => {});
                }}
                className="inline-flex items-center gap-1.5 px-3.5 py-2 bg-white/15 hover:bg-white/25 text-xs text-white border border-white/20 rounded-lg font-semibold transition-all"
              >
                <span>⛶</span>
                <span>{t("fullscreen", uiLang)}</span>
              </button>
            </div>
          </div>

        </div>
      ) : hlsSrc ? (
        // HLS stream is running but no active_entry yet (EPG polling lag) — show the stream
        <div className="w-full h-full relative">
          <video
            key={hlsSrc}
            ref={tvHlsVideoRef}
            src={hlsSrc}
            className="w-full h-full object-contain"
            autoPlay
            muted={false}
            loop={false}
            playsInline
            crossOrigin="anonymous"
            onCanPlay={(e) => {
              const v = e.target as HTMLVideoElement;
              if (v.seekable.length > 0) v.currentTime = v.seekable.end(0);
              v.play().catch(err => console.warn("TV Client HLS fallback canplay error:", err));
            }}
          />
        </div>
      ) : (
        // Station Standby - Color Bars
        <div className="w-full h-full relative flex flex-col justify-between overflow-hidden pointer-events-none">
          <div className="absolute inset-0 flex flex-col opacity-80">
            <div className="h-2/3 flex">
              <div className="flex-1 bg-gray-200" />
              <div className="flex-1 bg-yellow-400" />
              <div className="flex-1 bg-cyan-400" />
              <div className="flex-1 bg-green-500" />
              <div className="flex-1 bg-magenta-500" style={{ backgroundColor: '#ec4899' }} />
              <div className="flex-1 bg-red-600" />
              <div className="flex-1 bg-blue-700" />
            </div>
            <div className="h-1/6 flex">
              <div className="flex-1 bg-blue-700" />
              <div className="flex-1 bg-zinc-900" />
              <div className="flex-1 bg-magenta-500" style={{ backgroundColor: '#ec4899' }} />
              <div className="flex-1 bg-zinc-900" />
              <div className="flex-1 bg-cyan-400" />
              <div className="flex-1 bg-zinc-900" />
              <div className="flex-1 bg-gray-200" />
            </div>
            <div className="h-1/6 flex">
              <div className="flex-[2.5] bg-zinc-950" />
              <div className="flex-[1.5] bg-white" />
              <div className="flex-[3] bg-zinc-950" />
            </div>
          </div>
          <div className="z-10 bg-black/90 px-6 py-4 border border-gray-800 rounded shadow-2xl m-auto text-center font-mono">
            <div className="text-rose-500 font-bold tracking-widest text-sm animate-pulse uppercase">NO ACTIVE STATION PLAYOUT</div>
            <div className="text-[10px] text-gray-500 mt-1 uppercase">STATION STANDBY PATTERN</div>
          </div>
        </div>
      )}
    </div>
  );
};
