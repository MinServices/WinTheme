"use client";

import React, { useEffect, useRef, useState } from "react";
import { Icon } from "@iconify/react";
import { Badge, Button, Modal } from "@min98/ui";
import {
  DesktopWallpaperFallback,
  detectWallpaperMediaType,
  extractFileName,
} from "@/components/themes/wallpaperMediaShared";
import { useWinTheme } from "@/lib/WinThemeProvider";
import { ThemeMode } from "@/types/wintheme";

export type PreviewSlot = "day" | "night";

const MIN_ZOOM = 0.5;
const MAX_ZOOM = 4.0;
const BUTTON_ZOOM_STEP = 0.25;
const WHEEL_ZOOM_STEP = 0.15;

interface WallpaperMediaPreviewModalProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  themeName?: string;
  primaryPath: string;
  primaryUrl: string | null;
  nightPath?: string;
  nightUrl?: string | null;
  hasDistinctNight: boolean;
  initialSlot: PreviewSlot;
  mode: ThemeMode;
  accentColorHex: string;
}

function clampZoom(value: number): number {
  return Math.round(Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, value)) * 100) / 100;
}

function clampPanOffset(value: number, zoom: number): number {
  const maxOffset = Math.max(240, (zoom - 1) * 520);
  return Math.min(maxOffset, Math.max(-maxOffset, value));
}

export const WallpaperMediaPreviewModal: React.FC<WallpaperMediaPreviewModalProps> = ({
  open,
  onOpenChange,
  themeName,
  primaryPath,
  primaryUrl,
  nightPath = "",
  nightUrl = null,
  hasDistinctNight,
  initialSlot,
  mode,
  accentColorHex,
}) => {
  const { t } = useWinTheme();
  const [slot, setSlot] = useState<PreviewSlot>(initialSlot);
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const [isDragging, setIsDragging] = useState(false);
  const [isPlaying, setIsPlaying] = useState(true);

  const videoRef = useRef<HTMLVideoElement | null>(null);
  const dragOriginRef = useRef({ clientX: 0, clientY: 0, startX: 0, startY: 0 });

  useEffect(() => {
    if (!open) return;
    setSlot(hasDistinctNight ? initialSlot : "day");
    setZoom(1);
    setPan({ x: 0, y: 0 });
    setIsDragging(false);
    setIsPlaying(true);
  }, [open, initialSlot, hasDistinctNight]);

  const activeSlot: PreviewSlot = hasDistinctNight ? slot : "day";
  const activePath = activeSlot === "night" ? nightPath : primaryPath;
  const activeUrl = activeSlot === "night" ? nightUrl : primaryUrl;
  const activeType = detectWallpaperMediaType(activePath);
  const activeFileName = extractFileName(activePath);
  const effectiveMode: ThemeMode = hasDistinctNight
    ? activeSlot === "night"
      ? "dark"
      : "light"
    : mode;

  const applyZoom = (nextRaw: number) => {
    const nextZoom = clampZoom(nextRaw);
    setZoom(nextZoom);
    if (nextZoom <= 1) {
      setPan({ x: 0, y: 0 });
    } else {
      setPan((prev) => ({
        x: clampPanOffset(prev.x, nextZoom),
        y: clampPanOffset(prev.y, nextZoom),
      }));
    }
  };

  const handleResetView = () => {
    setZoom(1);
    setPan({ x: 0, y: 0 });
  };

  const handleSwitchSlot = (nextSlot: PreviewSlot) => {
    if (nextSlot === slot) return;
    setSlot(nextSlot);
    setZoom(1);
    setPan({ x: 0, y: 0 });
    setIsPlaying(true);
  };

  const handleToggleVideoPlay = () => {
    const videoEl = videoRef.current;
    if (!videoEl) return;
    if (videoEl.paused) {
      void videoEl.play();
    } else {
      videoEl.pause();
    }
  };

  const handleWheelZoom = (e: React.WheelEvent<HTMLDivElement>) => {
    e.preventDefault();
    e.stopPropagation();
    const step = e.deltaY < 0 ? WHEEL_ZOOM_STEP : -WHEEL_ZOOM_STEP;
    applyZoom(zoom + step);
  };

  const handleDoubleClickZoom = () => {
    if (zoom > 1.05) {
      handleResetView();
    } else {
      applyZoom(2);
    }
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (zoom <= 1 || e.button !== 0) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    dragOriginRef.current = {
      clientX: e.clientX,
      clientY: e.clientY,
      startX: pan.x,
      startY: pan.y,
    };
    setIsDragging(true);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!isDragging || zoom <= 1) return;
    const dx = e.clientX - dragOriginRef.current.clientX;
    const dy = e.clientY - dragOriginRef.current.clientY;
    setPan({
      x: clampPanOffset(dragOriginRef.current.startX + dx, zoom),
      y: clampPanOffset(dragOriginRef.current.startY + dy, zoom),
    });
  };

  const handlePointerEnd = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!isDragging) return;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    setIsDragging(false);
  };

  const mediaTypeBadge =
    activeType === "video"
      ? t("customThemes.videoBadge")
      : activeType === "gif"
        ? t("customThemes.gifBadge")
        : t("customThemes.imageBadge");

  const zoomPercent = Math.round(zoom * 100);
  const canReset = zoom !== 1 || pan.x !== 0 || pan.y !== 0;

  return (
    <Modal
      open={open}
      onOpenChange={onOpenChange}
      size="3xl"
      className="max-w-[760px] max-h-[calc(100vh-88px)] overflow-y-auto"
      title={themeName || activeFileName || t("previewModal.title")}
    >
      <div className="space-y-2.5">
        {/* Preview Toolbar */}
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-border/75 bg-background/70 px-3 py-2">
          <div className="flex flex-wrap items-center gap-1.5">
            <Badge variant="secondary" className="gap-1 font-mono text-[10px]">
              <Icon
                icon={
                  activeType === "video"
                    ? "lucide:play"
                    : activeType === "gif"
                      ? "lucide:sparkles"
                      : "lucide:image"
                }
                className="size-3"
              />
              <span>{mediaTypeBadge}</span>
            </Badge>

            {hasDistinctNight && (
              <div className="flex items-center gap-1 pl-1">
                <Button
                  type="button"
                  size="xs"
                  variant={activeSlot === "day" ? "default" : "outline"}
                  onClick={() => handleSwitchSlot("day")}
                  className="gap-1 rounded-lg text-[11px]"
                >
                  <Icon icon="lucide:sun" className="size-3" />
                  <span>{t("customThemes.dayBadge")}</span>
                </Button>
                <Button
                  type="button"
                  size="xs"
                  variant={activeSlot === "night" ? "default" : "outline"}
                  onClick={() => handleSwitchSlot("night")}
                  className="gap-1 rounded-lg text-[11px]"
                >
                  <Icon icon="lucide:moon" className="size-3" />
                  <span>{t("customThemes.nightBadge")}</span>
                </Button>
              </div>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            {activeType === "video" && activeUrl && (
              <Button
                type="button"
                size="xs"
                variant="outline"
                onClick={handleToggleVideoPlay}
                className="gap-1 rounded-lg text-[11px]"
              >
                <Icon
                  icon={isPlaying ? "lucide:pause" : "lucide:play"}
                  className="size-3"
                />
                <span>
                  {isPlaying ? t("previewModal.pauseVideo") : t("previewModal.playVideo")}
                </span>
              </Button>
            )}

            <Button
              type="button"
              size="xs"
              variant="outline"
              disabled={zoom <= MIN_ZOOM}
              tooltip={t("previewModal.zoomOut")}
              onClick={() => applyZoom(zoom - BUTTON_ZOOM_STEP)}
              className="rounded-lg px-2"
            >
              <Icon icon="lucide:zoom-out" className="size-3.5" />
            </Button>

            <Button
              type="button"
              size="xs"
              variant="ghost"
              disabled={!canReset}
              tooltip={t("previewModal.resetZoom")}
              onClick={handleResetView}
              className="min-w-14 rounded-lg font-mono text-[11px]"
            >
              {zoomPercent}%
            </Button>

            <Button
              type="button"
              size="xs"
              variant="outline"
              disabled={zoom >= MAX_ZOOM}
              tooltip={t("previewModal.zoomIn")}
              onClick={() => applyZoom(zoom + BUTTON_ZOOM_STEP)}
              className="rounded-lg px-2"
            >
              <Icon icon="lucide:zoom-in" className="size-3.5" />
            </Button>

            <Button
              type="button"
              size="xs"
              variant="outline"
              disabled={!canReset}
              tooltip={t("previewModal.resetZoom")}
              onClick={handleResetView}
              className="gap-1 rounded-lg text-[11px]"
            >
              <Icon icon="lucide:rotate-ccw" className="size-3" />
              <span>100%</span>
            </Button>
          </div>
        </div>

        {/* Zoomable & Pannable Viewport */}
        <div
          onWheel={handleWheelZoom}
          onDoubleClick={handleDoubleClickZoom}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerEnd}
          onPointerCancel={handlePointerEnd}
          className={`relative flex h-[42vh] min-h-[240px] max-h-[360px] w-full select-none items-center justify-center overflow-hidden rounded-xl border border-border/80 bg-slate-950 ${
            zoom > 1 ? (isDragging ? "cursor-grabbing" : "cursor-grab") : "cursor-zoom-in"
          }`}
        >
          <div
            className={`flex h-full w-full items-center justify-center ${
              isDragging ? "" : "transition-transform duration-150 ease-out"
            }`}
            style={{
              transform: `translate3d(${pan.x}px, ${pan.y}px, 0) scale(${zoom})`,
              transformOrigin: "center center",
            }}
          >
            {!activeUrl ? (
              <div className="h-full w-full">
                <DesktopWallpaperFallback
                  mode={effectiveMode}
                  accentColorHex={accentColorHex}
                />
              </div>
            ) : activeType === "video" ? (
              <video
                ref={videoRef}
                key={activeUrl}
                src={activeUrl}
                autoPlay
                loop
                muted
                playsInline
                draggable={false}
                onPlay={() => setIsPlaying(true)}
                onPause={() => setIsPlaying(false)}
                className="pointer-events-none max-h-full max-w-full object-contain"
              />
            ) : (
              <img
                src={activeUrl}
                alt={activeFileName || themeName || t("previewModal.title")}
                draggable={false}
                className="pointer-events-none max-h-full max-w-full object-contain"
              />
            )}
          </div>
        </div>

        {/* Footer Info & Hint */}
        <div className="flex flex-col gap-1 text-[11px] text-muted-foreground sm:flex-row sm:items-center sm:justify-between">
          <span className="truncate font-mono" title={activePath}>
            {activePath || t("overview.noWallpaper")}
          </span>
          <span className="shrink-0">{t("previewModal.zoomHint")}</span>
        </div>
      </div>
    </Modal>
  );
};
