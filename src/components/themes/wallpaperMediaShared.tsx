"use client";

import React from "react";
import { ThemeMode } from "@/types/wintheme";

const VIDEO_EXT_RE = /\.(mp4|webm|mov|mkv)$/i;
const GIF_EXT_RE = /\.(gif|webp)$/i;

export type PreviewMediaType = "video" | "gif" | "image";

export function detectWallpaperMediaType(filePath: string): PreviewMediaType {
  const clean = filePath.trim();
  if (VIDEO_EXT_RE.test(clean)) return "video";
  if (GIF_EXT_RE.test(clean)) return "gif";
  return "image";
}

export function extractFileName(filePath: string): string {
  const trimmed = filePath.trim();
  if (!trimmed) return "";
  const parts = trimmed.split(/[\\/]+/);
  return parts[parts.length - 1] || trimmed;
}

export const DesktopWallpaperFallback: React.FC<{
  mode: ThemeMode;
  accentColorHex: string;
}> = ({ mode, accentColorHex }) => {
  const isLight = mode === "light";
  const bgStyle: React.CSSProperties = {
    background: isLight
      ? `radial-gradient(circle at 28% 28%, ${accentColorHex}55, transparent 60%), linear-gradient(135deg, #e0f2fe 0%, #f1f5f9 52%, ${accentColorHex}38 100%)`
      : `radial-gradient(circle at 72% 28%, ${accentColorHex}55, transparent 62%), linear-gradient(135deg, #0b1120 0%, #172554 54%, ${accentColorHex}35 100%)`,
  };

  return (
    <div
      className="relative flex h-full w-full items-center justify-center overflow-hidden p-3"
      style={bgStyle}
    >
      <div
        className={`flex h-[64%] w-[62%] flex-col justify-between rounded-md border p-1.5 shadow-sm ${
          isLight
            ? "border-slate-900/15 bg-white/80"
            : "border-white/15 bg-slate-900/75"
        }`}
      >
        <div className="flex items-center gap-1">
          <span
            className="size-1.5 rounded-full"
            style={{ backgroundColor: accentColorHex }}
          />
          <span
            className={`h-1.5 w-10 rounded-full ${
              isLight ? "bg-slate-900/20" : "bg-white/25"
            }`}
          />
        </div>
        <div className="space-y-1">
          <div
            className={`h-1.5 w-full rounded ${
              isLight ? "bg-slate-900/10" : "bg-white/15"
            }`}
          />
          <div
            className={`h-1.5 w-3/4 rounded ${
              isLight ? "bg-slate-900/10" : "bg-white/10"
            }`}
          />
        </div>
      </div>

      <div
        className={`absolute inset-x-0 bottom-0 flex h-3.5 items-center justify-center gap-1.5 border-t px-2 ${
          isLight
            ? "border-slate-900/10 bg-white/75"
            : "border-white/10 bg-slate-950/75"
        }`}
      >
        <span
          className="size-1.5 rounded-xs"
          style={{ backgroundColor: accentColorHex }}
        />
        <span
          className={`h-1 w-4 rounded-full ${
            isLight ? "bg-slate-900/25" : "bg-white/30"
          }`}
        />
      </div>
    </div>
  );
};
