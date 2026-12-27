import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { Download, RefreshCw, Sparkles, X, CheckCircle2 } from "lucide-react";

export const UpdateBanner: React.FC = () => {
  const [update, setUpdate] = useState<Update | null>(null);
  const [dismissed, setDismissed] = useState(false);
  const [status, setStatus] = useState<"idle" | "downloading" | "installing" | "error">("idle");
  const [progress, setProgress] = useState<number>(0);
  const [errorMsg, setErrorMsg] = useState<string>("");

  useEffect(() => {
    let cancelled = false;
    const timer = setTimeout(async () => {
      try {
        const offline = await invoke<string | null>("get_setting", { key: "offline_mode" }).catch(() => null);
        if (cancelled || offline === "true") return;
        const result = await check();
        if (!cancelled && result) {
          setUpdate(result);
        }
      } catch {
        // Silent when offline, in dev mode, or before first signed release is published
      }
    }, 3000);

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, []);

  if (!update || dismissed) return null;

  const handleInstall = async () => {
    setStatus("downloading");
    setErrorMsg("");
    let totalBytes = 0;
    let downloadedBytes = 0;

    try {
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") {
          totalBytes = event.data.contentLength ?? 0;
          downloadedBytes = 0;
          setProgress(0);
        } else if (event.event === "Progress") {
          downloadedBytes += event.data.chunkLength;
          if (totalBytes > 0) {
            setProgress(Math.min(100, Math.round((downloadedBytes / totalBytes) * 100)));
          }
        } else if (event.event === "Finished") {
          setProgress(100);
          setStatus("installing");
        }
      });
      await relaunch();
    } catch (err) {
      setStatus("error");
      setErrorMsg(String(err));
    }
  };

  return (
    <div className="shrink-0 bg-cyan-950/90 border-b border-accent/40 px-4 py-2 flex items-center justify-between gap-4 text-xs font-mono z-50 backdrop-blur-md">
      <div className="flex items-center space-x-3 min-w-0">
        <Sparkles size={14} className="text-accent shrink-0 animate-pulse" />
        <div className="min-w-0">
          <span className="font-bold text-accent tracking-wider">
            UPDATE AVAILABLE: v{update.version}
          </span>
          {update.body && (
            <span className="ml-2 text-[10px] text-gray-300 truncate hidden md:inline">
              — {update.body.split("\n")[0]}
            </span>
          )}
          {status === "error" && (
            <span className="ml-2 text-[10px] text-rose-400">
              Update failed: {errorMsg}
            </span>
          )}
        </div>
      </div>

      <div className="flex items-center space-x-2 shrink-0">
        {status === "downloading" || status === "installing" ? (
          <div className="flex items-center space-x-2">
            <div className="w-28 h-1.5 bg-gray-900 rounded-full overflow-hidden border border-accent/30">
              <div
                className="h-full bg-accent transition-all duration-200"
                style={{ width: `${progress}%` }}
              />
            </div>
            <span className="text-[10px] font-bold text-accent flex items-center space-x-1">
              {status === "installing" ? (
                <>
                  <CheckCircle2 size={11} />
                  <span>RESTARTING…</span>
                </>
              ) : (
                <>
                  <RefreshCw size={11} className="animate-spin" />
                  <span>{progress}%</span>
                </>
              )}
            </span>
          </div>
        ) : (
          <>
            <button
              type="button"
              onClick={handleInstall}
              className="flex items-center space-x-1.5 bg-accent hover:bg-cyan-400 text-background font-extrabold text-[10px] px-3 py-1 rounded transition-colors cursor-pointer"
            >
              <Download size={11} />
              <span>UPDATE &amp; RELAUNCH</span>
            </button>
            <button
              type="button"
              onClick={() => setDismissed(true)}
              className="text-gray-400 hover:text-gray-200 p-1 rounded transition-colors"
              title="Remind me later"
            >
              <X size={13} />
            </button>
          </>
        )}
      </div>
    </div>
  );
};
