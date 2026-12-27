import React, { useEffect, useMemo, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AgGridReact } from "ag-grid-react";
import {
  ClientSideRowModelModule,
  ModuleRegistry,
  TextEditorModule,
  SelectEditorModule,
  NumberEditorModule,
  TextFilterModule,
  NumberFilterModule,
  ValidationModule,
} from "ag-grid-community";
import { useLibraryStore, useNotificationStore, MediaItemDetails } from "../store";
import { Database, Download, Upload } from "lucide-react";

// Register only the AG Grid modules actually used (~50% smaller bundle than AllCommunityModule)
// ValidationModule is only needed in dev mode for console warnings
ModuleRegistry.registerModules([
  ClientSideRowModelModule,
  TextEditorModule,
  SelectEditorModule,
  NumberEditorModule,
  TextFilterModule,
  NumberFilterModule,
  ...(import.meta.env.DEV ? [ValidationModule] : []),
]);

// CSS imports for AG Grid themes (bundled internally or loaded)
import "ag-grid-community/styles/ag-grid.css";
import "ag-grid-community/styles/ag-theme-alpine.css";

export const DatabaseViewer: React.FC = () => {
  const items = useLibraryStore((s) => s.items);
  const fetchItems = useLibraryStore((s) => s.fetchItems);
  const saveMetadata = useLibraryStore((s) => s.saveMetadata);
  const gridRef = useRef<AgGridReact>(null);

  useEffect(() => {
    if (useLibraryStore.getState().items.length === 0) {
      fetchItems();
    }
  }, [fetchItems]);

  const rowData = useMemo(() => {
    // Map MediaItemDetails to flat rows for AG Grid
    return items.map((details) => {
      const firstFile = details.files[0] || {};
      const filename = firstFile.file_path ? firstFile.file_path.split(/[/\\]/).pop() : "N/A";
      return {
        id: details.item.id,
        title: filename || "N/A", // Represents Filename
        original_title: details.item.title || "", // Represents Library Catalog Title
        media_type: details.item.media_type,
        year: details.item.year || 2026,
        runtime: details.item.runtime,
        rating: details.item.rating ?? 0,
        imdb_score: details.item.imdb_score || "N/A",
        rt_score: details.item.rt_score || "N/A",
        poster_path: details.item.poster_path || "N/A",
        genres: details.genres.join(", "),
        tags: details.tags.join(", "),
        checksum: firstFile.checksum || "N/A",
        video_codec: firstFile.video_codec || "N/A",
        audio_codec: firstFile.audio_codec || "N/A",
        resolution: firstFile.resolution || "N/A",
        duration: firstFile.duration || 0,
        video_bitrate: firstFile.video_bitrate || 0,
        frame_rate: firstFile.frame_rate || 0.0,
        audio_channels: firstFile.audio_channels || 0,
        audio_language: firstFile.audio_language || "N/A",
        audio_tracks: firstFile.audio_tracks || "N/A",
        embedded_subtitles: firstFile.embedded_subtitles || "N/A",
        color_space: firstFile.color_space || "N/A",
        color_transfer: firstFile.color_transfer || "N/A",
        color_primaries: firstFile.color_primaries || "N/A",
        video_profile: firstFile.video_profile || "N/A",
        video_level: firstFile.video_level || 0,
        audio_sample_rate: firstFile.audio_sample_rate || "N/A",
        ebur128_loudness: firstFile.ebur128_loudness !== undefined && firstFile.ebur128_loudness !== null
          ? `${firstFile.ebur128_loudness.toFixed(2)} LUFS`
          : "N/A",
        vmaf_score: firstFile.vmaf_score !== undefined && firstFile.vmaf_score !== null
          ? firstFile.vmaf_score.toFixed(1)
          : "N/A",
        quality_score: firstFile.quality_score !== undefined && firstFile.quality_score !== null
          ? `${firstFile.quality_score.toFixed(1)} / 100`
          : "N/A",
        play_count: details.item.play_count || 0,
      };
    });
  }, [items]);

  const columnDefs = useMemo(() => [
    { field: "id", headerName: "ID", width: 100, editable: false },
    { field: "title", headerName: "FILENAME", width: 180, editable: false }, // Filename represents title, read-only
    { field: "original_title", headerName: "LIBRARY TITLE", width: 160, editable: true }, // Library title, editable
    { field: "play_count", headerName: "TIMES PLAYED", width: 125, editable: false },
    { field: "media_type", headerName: "TYPE", width: 90, editable: true, cellEditor: 'agSelectCellEditor', cellEditorParams: {
        values: ["Movie", "TVShow", "Episode", "Anime", "Documentary", "Educational", "Bumper", "StationID", "Trailer", "Commercial"]
      } 
    },
    { field: "year", headerName: "YEAR", width: 70, editable: true },
    { field: "runtime", headerName: "RUNTIME (SEC)", width: 130, editable: true },
    { field: "imdb_score", headerName: "IMDb SCORE", width: 100, editable: true },
    { field: "rt_score", headerName: "RT SCORE", width: 100, editable: true },
    { field: "genres", headerName: "GENRES", width: 130, editable: true },
    { field: "tags", headerName: "TAGS", width: 130, editable: true },
    { field: "poster_path", headerName: "POSTER PATH/URL", width: 180, editable: true },
    { field: "checksum", headerName: "FILE CHECKSUM", width: 140, editable: false },
    { field: "video_codec", headerName: "VIDEO CODEC", width: 110, editable: false },
    { field: "audio_codec", headerName: "AUDIO CODEC", width: 110, editable: false },
    { field: "resolution", headerName: "RESOLUTION", width: 110, editable: false },
    { field: "duration", headerName: "DURATION (SEC)", width: 120, editable: false },
    { field: "video_bitrate", headerName: "BITRATE", width: 95, editable: false },
    { field: "frame_rate", headerName: "FRAME RATE", width: 100, editable: false },
    { field: "audio_channels", headerName: "AUDIO CH", width: 90, editable: false },
    { field: "audio_language", headerName: "AUDIO LANG", width: 110, editable: false },
    { field: "audio_tracks", headerName: "AUDIO TRACKS", width: 130, editable: false },
    { field: "embedded_subtitles", headerName: "EMBEDDED SUBS", width: 135, editable: false },
    { field: "color_space", headerName: "COLOR SPACE", width: 115, editable: false },
    { field: "color_transfer", headerName: "COLOR TRNS", width: 110, editable: false },
    { field: "color_primaries", headerName: "COLOR PRIM", width: 110, editable: false },
    { field: "video_profile", headerName: "VIDEO PROF", width: 110, editable: false },
    { field: "video_level", headerName: "VIDEO LVL", width: 95, editable: false },
    { field: "audio_sample_rate", headerName: "SAMPLE RATE", width: 115, editable: false },
    { field: "ebur128_loudness", headerName: "LOUDNESS", width: 110, editable: false },
    { field: "vmaf_score", headerName: "VMAF", width: 80, editable: false },
    { field: "quality_score", headerName: "QUALITY", width: 100, editable: false },
  ], []);

  // Auto-save edited cell
  const onCellValueChanged = async (event: any) => {
    const data = event.data;
    // Find original detail structure
    const original = items.find((details) => details.item.id === data.id);
    if (!original) return;

    const updated: MediaItemDetails = {
      ...original,
      item: {
        ...original.item,
        title: data.original_title, // Save the edited Library Title into item.title
        original_title: original.item.original_title, // Keep original unmodified database name
        media_type: data.media_type,
        year: Number.isFinite(parseInt(data.year, 10)) ? parseInt(data.year, 10) : original.item.year,
        runtime: Number.isFinite(parseInt(data.runtime, 10)) ? parseInt(data.runtime, 10) : original.item.runtime,
        imdb_score: data.imdb_score === "N/A" ? "" : data.imdb_score,
        rt_score: data.rt_score === "N/A" ? "" : data.rt_score,
        poster_path: data.poster_path === "N/A" ? "" : data.poster_path,
      },
      genres: data.genres.split(",").map((g: string) => g.trim()).filter((g: string) => g !== ""),
      tags: data.tags.split(",").map((t: string) => t.trim()).filter((t: string) => t !== ""),
    };

    try {
      await saveMetadata(updated);
      console.log(`Auto-saved metadata change for item ID: ${data.id}`);
    } catch (err) {
      console.error("Auto-save failed: ", err);
      useNotificationStore.getState().showToast(`Auto-save failed: ${err}`, "error");
      fetchItems(); // revert view
    }
  };

  const handleExportCSV = () => {
    if (gridRef.current) {
      // Safe CSV cell serializer: neutralizes Excel/LibreOffice formula injection (=, +, -, @, \t, \r)
      const safeCsvCell = (raw: string | number | null | undefined) => {
        const s = String(raw ?? "");
        const neutralized = /^[=+\-@\t\r]/.test(s) ? `'${s}` : s;
        return `"${neutralized.replace(/"/g, '""')}"`;
      };

      const lines = ["ID,Title,Original Title,Media Type,Year,Runtime,Rating,Genres"];
      rowData.forEach((r) => {
        lines.push([
          safeCsvCell(r.id),
          safeCsvCell(r.title),
          safeCsvCell(r.original_title),
          safeCsvCell(r.media_type),
          r.year,
          r.runtime,
          r.rating,
          safeCsvCell(r.genres),
        ].join(","));
      });

      const blob = new Blob([lines.join("\n") + "\n"], { type: "text/csv;charset=utf-8;" });
      const url = URL.createObjectURL(blob);
      const link = document.createElement("a");
      link.setAttribute("href", url);
      link.setAttribute("download", `szklana_skryznka_metadata_${Date.now()}.csv`);
      document.body.appendChild(link);
      link.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      document.body.removeChild(link);
    }
  };

  const parseCsvLine = (line: string): string[] => {
    const result: string[] = [];
    let current = "";
    let inQuotes = false;
    for (let i = 0; i < line.length; i++) {
      const ch = line[i];
      if (ch === '"') {
        if (inQuotes && line[i + 1] === '"') {
          current += '"';
          i++;
        } else {
          inQuotes = !inQuotes;
        }
      } else if (ch === ',' && !inQuotes) {
        result.push(current.trim());
        current = "";
      } else {
        current += ch;
      }
    }
    result.push(current.trim());
    return result;
  };

  const handleImportCSV = (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    if (file.size > 5 * 1024 * 1024) {
      useNotificationStore.getState().showToast("CSV file exceeds 5 MB safety limit.", "error");
      return;
    }

    const existingById = new Map(items.map((m) => [m.item.id, m]));
    const reader = new FileReader();
    reader.onerror = () => {
      useNotificationStore.getState().showToast("Failed to read CSV file.", "error");
    };
    reader.onload = async (evt) => {
      const text = (evt.target?.result as string) || "";
      const lines = text.split(/\r?\n/).filter((l) => l.trim() !== "");
      const maxRows = Math.min(lines.length, 10001);
      let importedCount = 0;
      for (let i = 1; i < maxRows; i++) {
        const parts = parseCsvLine(lines[i]);
        if (parts.length >= 7) {
          const rawId = parts[0]?.replace(/^'/, "") || "";
          const existingId = rawId.startsWith("item_") ? rawId : `item_${Math.random().toString(36).slice(2, 11)}`;
          const existing = existingById.get(existingId);
          const title = (parts[1] || parts[2] || "").replace(/^'/, "");
          const origTitle = (parts[2] || title).replace(/^'/, "");
          const mediaType = (parts[3] || existing?.item.media_type || "Movie").replace(/^'/, "");
          const year = parseInt(parts[4], 10) || existing?.item.year || 2026;
          const runtime = parseInt(parts[5], 10) || existing?.item.runtime || 300;
          const rating = parseFloat(parts[6]) || existing?.item.rating || 5.0;
          const genres = parts[7]
            ? parts[7].replace(/^'/, "").split(/[,;]/).map(g => g.trim()).filter(Boolean)
            : (existing?.genres ?? []);

          // Preserve all non-CSV metadata (poster, synopsis, tags, cast, directors, files, subtitles) on existing items
          const details: MediaItemDetails = existing
            ? {
                ...existing,
                item: {
                  ...existing.item,
                  title,
                  original_title: origTitle,
                  media_type: mediaType,
                  year,
                  runtime,
                  rating,
                  updated_at: new Date().toISOString(),
                },
                genres,
              }
            : {
                item: {
                  id: existingId,
                  title,
                  original_title: origTitle,
                  media_type: mediaType,
                  year,
                  runtime,
                  rating,
                  created_at: new Date().toISOString(),
                  updated_at: new Date().toISOString(),
                },
                files: [],
                subtitles: [],
                genres,
                tags: [],
                actors: [],
                directors: [],
              };
          try {
            await invoke("save_media", { details });
            importedCount++;
          } catch (err) {
            console.error(err);
          }
        }
      }
      useNotificationStore.getState().showToast(`Bulk Import completed! Imported ${importedCount} items.`, "success");
      await fetchItems();
    };
    reader.readAsText(file);
  };

  return (
    <div className="flex-1 h-screen flex flex-col justify-between p-6 bg-background text-gray-200 font-mono overflow-hidden">
      {/* TOP HEADER */}
      <div className="space-y-4">
        <div className="flex justify-between items-center border-b border-gray-800 pb-3">
          <span className="text-sm font-bold tracking-widest text-accent flex items-center space-x-2">
            <Database size={16} />
            <span>METADATA BULK SPREADSHEET EDITOR</span>
          </span>
          
          <div className="flex items-center space-x-4">
            {/* Import file link */}
            <label className="bg-panel border border-gray-800 text-gray-400 hover:text-gray-200 text-xs font-bold rounded px-3 py-1.5 cursor-pointer flex items-center space-x-1.5 transition-colors">
              <Upload size={14} />
              <span>IMPORT METADATA</span>
              <input
                type="file"
                accept=".csv"
                onChange={handleImportCSV}
                className="hidden"
              />
            </label>

            <button
              onClick={handleExportCSV}
              className="bg-accent text-background font-bold text-xs rounded px-4 py-1.5 hover:bg-cyan-400 flex items-center space-x-1.5 transition-colors"
            >
              <Download size={14} />
              <span>EXPORT TO CSV</span>
            </button>
          </div>
        </div>
        
        <p className="text-[10px] text-gray-500">
          Double-click on any row cell to edit values (Title, Year, Runtime, Genres). Changes will automatically synchronize back to SQLite in real time.
        </p>
      </div>

      {/* SPREADSHEET AG-GRID CONTAINER */}
      <div className="flex-1 mt-4 relative bg-panel rounded-lg border border-gray-800 overflow-hidden shadow-2xl">
        <div className="ag-theme-alpine ag-theme-quartz-dark w-full h-full text-xs">
          <AgGridReact
            ref={gridRef}
            rowData={rowData}
            columnDefs={columnDefs}
            onCellValueChanged={onCellValueChanged}
            theme="legacy"
          />
        </div>
      </div>

      {/* FOOTER ACTIONS */}
      <div className="mt-4 pt-4 border-t border-gray-800 flex justify-between items-center text-[10px] text-gray-500">
        <span>TOTAL COLLECTION ENTRIES: {rowData.length} ROW RECORDS</span>
        <span className="text-accent">EDIT MODE: MULTI-CELL AUTOSAVE ACTIVE</span>
      </div>
    </div>
  );
};
