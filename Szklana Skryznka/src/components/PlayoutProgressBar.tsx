import React, { useEffect, useState } from "react";

interface PlayoutProgressBarProps {
  startTime: string;
  duration: number;
}

const formatRuntime = (seconds: number): string => {
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = Math.floor(seconds % 60);
  return `${String(h).padStart(2, "0")}h ${String(m).padStart(2, "0")}m ${String(s).padStart(2, "0")}s`;
};

const formatRemaining = (seconds: number): string => {
  const rem = Math.max(0, seconds);
  const remH = Math.floor(rem / 3600).toString().padStart(2, "0");
  const remM = Math.floor((rem % 3600) / 60).toString().padStart(2, "0");
  const remS = Math.floor(rem % 60).toString().padStart(2, "0");
  return `${remH}:${remM}:${remS}`;
};

export const PlayoutProgressBar: React.FC<PlayoutProgressBarProps> = React.memo(
  ({ startTime, duration }) => {
    const [elapsedSec, setElapsedSec] = useState<number>(() => {
      const startMs = new Date(startTime).getTime();
      return Number.isFinite(startMs) ? Math.max(0, (Date.now() - startMs) / 1000) : 0;
    });

    useEffect(() => {
      const startMs = new Date(startTime).getTime();
      const tick = () => {
        if (!Number.isFinite(startMs)) {
          setElapsedSec(0);
          return;
        }
        setElapsedSec(Math.max(0, (Date.now() - startMs) / 1000));
      };
      tick();
      const id = setInterval(tick, 1000);
      return () => clearInterval(id);
    }, [startTime]);

    const progressPercent =
      duration > 0 ? Math.min(100, Math.max(0, (elapsedSec / duration) * 100)) : 0;
    const remainingTimeStr = formatRemaining(duration - elapsedSec);

    return (
      <div className="space-y-1">
        <div className="flex justify-between text-[10px] text-gray-400 font-mono font-bold">
          <span>{formatRuntime(elapsedSec)}</span>
          <span>{progressPercent.toFixed(1)}%</span>
          <span>-{remainingTimeStr}</span>
        </div>
        <div className="w-full h-1.5 bg-gray-900 rounded-full overflow-hidden border border-gray-800">
          <div
            className="h-full bg-gradient-to-r from-accent to-onair transition-all duration-300"
            style={{ width: `${progressPercent}%` }}
          />
        </div>
      </div>
    );
  }
);
