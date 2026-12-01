"use client";

import React, { useEffect, useState } from "react";
import { Icon } from "@iconify/react";
import {
  PreviewSlot,
  WallpaperMediaPreviewModal,
} from "@/components/themes/WallpaperMediaPreviewModal";
import {
  DesktopWallpaperFallback,
  PreviewMediaType,
  detectWallpaperMediaType,
  extractFileName,
} from "@/components/themes/wallpaperMediaShared";
import { useWinTheme } from "@/lib/WinThemeProvider";
import { winThemeBridge } from "@/lib/tauriBridge";
import { ThemeMode, WallpaperFitStyle } from "@/types/wintheme";

export {
  DesktopWallpaperFallback,
  detectWallpaperMediaType,
  extractFileName,
  type PreviewMediaType,
};

const previewCache = new Map<string, string | null>();

interface WallpaperPreviewThumbProps {
  themeName?: string;
  wallpaperPath: string;
  nightWallpaperPath?: string;
  accentColorHex: string;
  mode: ThemeMode;
  fitStyle?: WallpaperFitStyle;
  isSlideshow?: boolean;
  heightClass?: string;
  enablePreviewModal?: boolean;
  children?: React.ReactNode;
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
  themeName,
  wallpaperPath,
  nightWallpaperPath = "",
  accentColorHex,
  mode,
  fitStyle = "fill",
  isSlideshow = false,
  heightClass = "h-36",
  enablePreviewModal = true,
  children,
}) => {
  const { t } = useWinTheme();
  const [previewOpen, setPreviewOpen] = useState(false);
  const [previewSlot, setPreviewSlot] = useState<PreviewSlot>("day");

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
  const canPreview =
    enablePreviewModal && (primaryTrimmed.length > 0 || nightTrimmed.length > 0);

  const openPreview = (slot: PreviewSlot) => {
    if (!canPreview) return;
    setPreviewSlot(slot);
    setPreviewOpen(true);
  };

  const handleThumbKeyDown = (e: React.KeyboardEvent, slot: PreviewSlot) => {
    if (!canPreview) return;
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      openPreview(slot);
    }
  };

  return (
    <>
      <div
        className={`group relative w-full overflow-hidden border-b border-border/70 bg-background/60 ${heightClass}`}
        title={canPreview ? t("tooltip.previewMedia") : undefined}
      >
        {hasDistinctNight ? (
          <div className="grid h-full w-full grid-cols-2">
            <div
              role={canPreview ? "button" : undefined}
              tabIndex={canPreview ? 0 : undefined}
              onClick={canPreview ? () => openPreview("day") : undefined}
              onKeyDown={canPreview ? (e) => handleThumbKeyDown(e, "day") : undefined}
              className={`relative h-full w-full overflow-hidden border-r border-white/20 ${
                canPreview ? "cursor-zoom-in" : ""
              }`}
            >
              <MediaPreviewStage
                url={primaryUrl}
                filePath={primaryTrimmed}
                altText={primaryFile || t("customThemes.dayBadge")}
                fallbackMode="light"
                accentColorHex={accentColorHex}
                fitStyle={fitStyle}
              />
              <span className="pointer-events-none absolute left-2 top-2 inline-flex items-center gap-1 rounded-full border border-white/25 bg-slate-950/60 px-2 py-0.5 text-[10px] font-semibold text-amber-300 shadow-[inset_0_1px_0_rgba(255,255,255,0.28)] backdrop-blur-md">
                <Icon icon="lucide:sun" className="size-2.5" />
                <span>{t("customThemes.dayBadge")}</span>
              </span>
            </div>

            <div
              role={canPreview ? "button" : undefined}
              tabIndex={canPreview ? 0 : undefined}
              onClick={canPreview ? () => openPreview("night") : undefined}
              onKeyDown={canPreview ? (e) => handleThumbKeyDown(e, "night") : undefined}
              className={`relative h-full w-full overflow-hidden ${
                canPreview ? "cursor-zoom-in" : ""
              }`}
            >
              <MediaPreviewStage
                url={nightUrl}
                filePath={nightTrimmed}
                altText={nightFile || t("customThemes.nightBadge")}
                fallbackMode="dark"
                accentColorHex={accentColorHex}
                fitStyle={fitStyle}
              />
              <span className="pointer-events-none absolute right-2 top-2 inline-flex items-center gap-1 rounded-full border border-white/25 bg-slate-950/60 px-2 py-0.5 text-[10px] font-semibold text-indigo-300 shadow-[inset_0_1px_0_rgba(255,255,255,0.28)] backdrop-blur-md">
                <Icon icon="lucide:moon" className="size-2.5" />
                <span>{t("customThemes.nightBadge")}</span>
              </span>
            </div>
          </div>
        ) : (
          <div
            role={canPreview ? "button" : undefined}
            tabIndex={canPreview ? 0 : undefined}
            onClick={canPreview ? () => openPreview("day") : undefined}
            onKeyDown={canPreview ? (e) => handleThumbKeyDown(e, "day") : undefined}
            className={`h-full w-full ${canPreview ? "cursor-zoom-in" : ""}`}
          >
            <MediaPreviewStage
              url={primaryUrl}
              filePath={primaryTrimmed}
              altText={primaryFile || "Wallpaper"}
              fallbackMode={mode}
              accentColorHex={accentColorHex}
              fitStyle={fitStyle}
            />
          </div>
        )}

        <div className="pointer-events-none absolute inset-x-0 top-0 h-12 bg-gradient-to-b from-black/45 to-transparent" />

        {canPreview && (
          <div className="pointer-events-none absolute inset-0 flex items-center justify-center opacity-0 transition-opacity duration-200 group-hover:opacity-100">
            <span className="inline-flex items-center gap-1.5 rounded-full border border-white/30 bg-slate-950/65 px-3 py-1 text-[11px] font-semibold text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.3)] backdrop-blur-md">
              <Icon icon="lucide:zoom-in" className="size-3.5" />
              <span>{t("previewModal.title")}</span>
            </span>
          </div>
        )}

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

      {canPreview && (
        <WallpaperMediaPreviewModal
          open={previewOpen}
          onOpenChange={setPreviewOpen}
          themeName={themeName}
          primaryPath={primaryTrimmed}
          primaryUrl={primaryUrl}
          nightPath={nightTrimmed}
          nightUrl={nightUrl}
          hasDistinctNight={hasDistinctNight}
          initialSlot={previewSlot}
          mode={mode}
          accentColorHex={accentColorHex}
        />
      )}
    </>
  );
};
