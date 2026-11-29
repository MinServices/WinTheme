"use client";

import React, { useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import { useWinTheme } from "@/lib/WinThemeProvider";
import { winThemeBridge } from "@/lib/tauriBridge";
import { ThemeMode, WallpaperFitStyle } from "@/types/wintheme";

const previewCache = new Map<string, string | null>();
const VIDEO_EXT_RE = /\.(mp4|webm|mov|mkv)$/i;
const GIF_EXT_RE = /\.(gif|webp)$/i;

export type PreviewMediaType = "video" | "gif" | "image";

interface WallpaperPreviewThumbProps {
  wallpaperPath: string;
  nightWallpaperPath?: string;
  accentColorHex: string;
  mode: ThemeMode;
  fitStyle?: WallpaperFitStyle;
  isSlideshow?: boolean;
  heightClass?: string;
  children?: React.ReactNode;
}

export function detectWallpaperMediaType(filePath: string): PreviewMediaType {
  const clean = filePath.trim();
  if (VIDEO_EXT_RE.test(clean)) return "video";
  if (GIF_EXT_RE.test(clean)) return "gif";
  return "image";
}

function extractFileName(filePath: string): string {
  const trimmed = filePath.trim();
  if (!trimmed) return "";
  const parts = trimmed.split(/[\\/]+/);
  return parts[parts.length - 1] || trimmed;
}

function useWallpaperDataUrl(rawPath: string): string | null {
  const key = rawPath.trim();
  const [dataUrl, setDataUrl] = useState<string | null>(() => {
    if (!key) return null;
    return previewCache.get(key) ?? null;
  });

  useEffect(() => {
    if (!key) {
      setDataUrl(null);
      return;
    }
    if (previewCache.has(key)) {
      setDataUrl(previewCache.get(key) ?? null);
      return;
    }

    let cancelled = false;
    void winThemeBridge
      .getWallpaperPreview(key)
      .then((res) => {
        if (winThemeBridge.isTauriRuntime()) {
          previewCache.set(key, res);
        }
        if (!cancelled) {
          setDataUrl(res);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setDataUrl(null);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [key]);

  return dataUrl;
}

const DesktopWallpaperFallback: React.FC<{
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

function resolveObjectFitClass(fitStyle?: WallpaperFitStyle): string {
  if (fitStyle === "fit") return "object-contain bg-slate-950/90";
  if (fitStyle === "stretch") return "object-fill";
  if (fitStyle === "center") return "object-none bg-slate-950/90";
  return "object-cover";
}

const MediaPreviewStage: React.FC<{
  url: string | null;
  filePath: string;
  altText: string;
  fallbackMode: ThemeMode;
  accentColorHex: string;
  fitStyle?: WallpaperFitStyle;
}> = ({ url, filePath, altText, fallbackMode, accentColorHex, fitStyle }) => {
  if (!url) {
    return (
      <DesktopWallpaperFallback
        mode={fallbackMode}
        accentColorHex={accentColorHex}
      />
    );
  }
  const fitClass = resolveObjectFitClass(fitStyle);
  if (detectWallpaperMediaType(filePath) === "video") {
    return (
      <video
        src={url}
        autoPlay
        loop
        muted
        playsInline
        className={`h-full w-full transition-transform duration-300 group-hover:scale-[1.03] ${fitClass}`}
      />
    );
  }
  return (
    <img
      src={url}
      alt={altText}
      loading="lazy"
      decoding="async"
      className={`h-full w-full transition-transform duration-300 group-hover:scale-[1.03] ${fitClass}`}
    />
  );
};

export const WallpaperPreviewThumb: React.FC<WallpaperPreviewThumbProps> = ({
  wallpaperPath,
  nightWallpaperPath = "",
  accentColorHex,
  mode,
  fitStyle = "fill",
  isSlideshow = false,
  heightClass = "h-36",
  children,
}) => {
  const { t } = useWinTheme();
  const primaryTrimmed = wallpaperPath.trim();
  const nightTrimmed = nightWallpaperPath.trim();
  const hasDistinctNight =
    nightTrimmed.length > 0 &&
    nightTrimmed.toLowerCase() !== primaryTrimmed.toLowerCase();

  const primaryUrl = useWallpaperDataUrl(primaryTrimmed);
  const nightUrl = useWallpaperDataUrl(hasDistinctNight ? nightTrimmed : "");

  const primaryType = detectWallpaperMediaType(primaryTrimmed);
  const nightType = detectWallpaperMediaType(nightTrimmed);
  const hasVideo = primaryType === "video" || (hasDistinctNight && nightType === "video");
  const hasGif = !hasVideo && (primaryType === "gif" || (hasDistinctNight && nightType === "gif"));

  const primaryFile = extractFileName(primaryTrimmed);
  const nightFile = extractFileName(nightTrimmed);
  const footerTitle = hasDistinctNight
    ? `${primaryFile || t("overview.noWallpaper")} / ${nightFile}`
    : primaryFile;

  return (
    <div
      className={`group relative w-full overflow-hidden border-b border-border/70 bg-background/60 ${heightClass}`}
      title={hasDistinctNight ? `${primaryTrimmed} | ${nightTrimmed}` : primaryTrimmed}
    >
      {hasDistinctNight ? (
        <div className="grid h-full w-full grid-cols-2">
          <div className="relative h-full w-full overflow-hidden border-r border-white/20">
            <MediaPreviewStage
              url={primaryUrl}
              filePath={primaryTrimmed}
              altText={primaryFile || t("customThemes.dayBadge")}
              fallbackMode="light"
              accentColorHex={accentColorHex}
              fitStyle={fitStyle}
            />
            <span className="absolute left-2 top-2 inline-flex items-center gap-1 rounded-full bg-slate-950/70 px-2 py-0.5 text-[10px] font-semibold text-amber-300">
              <Icon icon="lucide:sun" className="size-2.5" />
              <span>{t("customThemes.dayBadge")}</span>
            </span>
          </div>

          <div className="relative h-full w-full overflow-hidden">
            <MediaPreviewStage
              url={nightUrl}
              filePath={nightTrimmed}
              altText={nightFile || t("customThemes.nightBadge")}
              fallbackMode="dark"
              accentColorHex={accentColorHex}
              fitStyle={fitStyle}
            />
            <span className="absolute right-2 top-2 inline-flex items-center gap-1 rounded-full bg-slate-950/70 px-2 py-0.5 text-[10px] font-semibold text-indigo-300">
              <Icon icon="lucide:moon" className="size-2.5" />
              <span>{t("customThemes.nightBadge")}</span>
            </span>
          </div>
        </div>
      ) : (
        <MediaPreviewStage
          url={primaryUrl}
          filePath={primaryTrimmed}
          altText={primaryFile || "Wallpaper"}
          fallbackMode={mode}
          accentColorHex={accentColorHex}
          fitStyle={fitStyle}
        />
      )}

      <div className="pointer-events-none absolute inset-x-0 top-0 h-12 bg-gradient-to-b from-black/45 to-transparent" />

      {children}

      {footerTitle && (
        <div className="pointer-events-none absolute inset-x-0 bottom-0 flex items-center justify-between gap-2 bg-gradient-to-t from-black/80 via-black/45 to-transparent px-3 pb-1.5 pt-4 text-[10.5px] font-medium text-white/95">
          <div className="flex min-w-0 items-center gap-1.5">
            <Icon
              icon={
                hasVideo
                  ? "lucide:play"
                  : isSlideshow
                    ? "lucide:layers"
                    : hasGif
                      ? "lucide:sparkles"
                      : "lucide:image"
              }
              className="size-3 shrink-0 text-white/85"
            />
            <span className="truncate font-mono">{footerTitle}</span>
          </div>

          <span className="inline-flex shrink-0 items-center gap-1 rounded bg-white/15 px-1.5 py-0.5 font-mono text-[9.5px] font-bold tracking-wider text-white">
            <Icon
              icon={
                hasVideo
                  ? "lucide:play"
                  : hasGif
                    ? "lucide:sparkles"
                    : "lucide:image"
              }
              className="size-2.5"
            />
            <span>
              {hasVideo
                ? t("customThemes.videoBadge")
                : hasGif
                  ? t("customThemes.gifBadge")
                  : t("customThemes.imageBadge")}
            </span>
          </span>
        </div>
      )}
    </div>
  );
};
