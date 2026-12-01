"use client";

import React, { useState } from "react";
import { Icon } from "@iconify/react";
import { Badge, Button } from "@min98/ui";
import { toast } from "sonner";
import { AppTooltip } from "@/components/layout/AppTooltip";
import { UI_PALETTES, useWinTheme } from "@/lib/WinThemeProvider";
import { winThemeBridge } from "@/lib/tauriBridge";
import { useWinThemeStore } from "@/stores/useWinThemeStore";
import { UiSurfaceStyle } from "@/types/wintheme";
import { parseError } from "@/utils/systemUtil";

const SURFACE_CYCLE: Record<UiSurfaceStyle, UiSurfaceStyle> = {
  liquid_glass: "mica",
  mica: "solid",
  solid: "liquid_glass",
};

const SURFACE_META: Record<UiSurfaceStyle, { icon: string; labelKey: string }> = {
  liquid_glass: { icon: "lucide:sparkles", labelKey: "app.surfaceLiquidGlassShort" },
  mica: { icon: "lucide:layers", labelKey: "app.surfaceMicaShort" },
  solid: { icon: "lucide:square", labelKey: "app.surfaceSolidShort" },
};

export const TopTitleBar: React.FC = () => {
  const {
    locale,
    uiPalette,
    appThemeMode,
    uiSurfaceStyle,
    t,
    toggleLocale,
    changePalette,
    toggleAppThemeMode,
    changeSurfaceStyle,
  } = useWinTheme();
  const snapshot = useWinThemeStore((s) => s.snapshot);
  const busy = useWinThemeStore((s) => s.busy);
  const [isFullscreen, setIsFullscreen] = useState(false);

  const autoEnabled = snapshot?.scheduleConfig.enabled ?? false;
  const appVersion = snapshot?.appVersion ?? "0.2.2";
  const surfaceInfo = SURFACE_META[uiSurfaceStyle];

  const handleCycleSurface = async () => {
    const nextSurface = SURFACE_CYCLE[uiSurfaceStyle];
    try {
      await changeSurfaceStyle(nextSurface);
      toast.success(
        t("message.surfaceStyleChanged", {
          style: t(SURFACE_META[nextSurface].labelKey),
        })
      );
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleToggleAppTheme = async () => {
    try {
      const nextMode = await toggleAppThemeMode();
      toast.success(
        t("message.appThemeChanged", {
          mode: t(nextMode === "light" ? "app.modeLight" : "app.modeDark"),
        })
      );
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleToggleFullscreen = async () => {
    try {
      const next = await winThemeBridge.windowAction("toggle_fullscreen");
      setIsFullscreen(next);
    } catch {
      /* ignore */
    }
  };

  return (
    <header
      className="wintheme-glass-header z-[var(--z-sticky-nav)] flex h-14 shrink-0 items-center justify-between gap-2 border-b border-border/80 bg-card/90 px-4 shadow-[var(--shadow-soft-xs)] sm:px-5"
      onDoubleClick={(e) => {
        if ((e.target as HTMLElement).closest("button, a")) return;
        void handleToggleFullscreen();
      }}
      onMouseDown={(e) => {
        if ((e.target as HTMLElement).closest("button, a")) return;
        void winThemeBridge.windowAction("start_drag");
      }}
    >
      <div className="flex min-w-0 items-center gap-3">
        <div className="flex items-center gap-2.5 whitespace-nowrap">
          <img
            src="/icon.png"
            alt={t("app.name")}
            width={28}
            height={28}
            className="size-7 shrink-0 object-contain"
          />
          <span className="text-[15px] font-extrabold tracking-wide text-foreground">
            {t("app.name")}
          </span>
          <span className="hidden rounded-md border border-border/80 bg-background/70 px-1.5 py-0.5 font-mono text-[10.5px] font-medium text-muted-foreground sm:inline-block">
            v{appVersion}
          </span>
        </div>

        <Badge
          variant={autoEnabled ? "success" : "secondary"}
          className="hidden items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] md:inline-flex"
        >
          <span
            className={`size-1.5 rounded-full ${
              autoEnabled ? "bg-emerald-400" : "bg-slate-400"
            }`}
            aria-hidden="true"
          />
          <span>{t("app.trayReady")}</span>
        </Badge>
      </div>

      <div className="flex shrink-0 items-center gap-1.5 sm:gap-2">
        <div
          className="wintheme-glass-pill hidden items-center gap-1.5 rounded-full border border-border/80 bg-background/80 px-2.5 py-1.5 shadow-inner sm:inline-flex"
          role="group"
          aria-label={t("app.paletteLabel")}
        >
          {UI_PALETTES.map((opt) => (
            <AppTooltip
              key={opt.id}
              content={`${t("app.paletteLabel")}: ${t(opt.labelKey)}`}
            >
              <button
                type="button"
                className={`theme-swatch ${uiPalette === opt.id ? "is-active" : ""}`}
                style={{ ["--swatch-color" as string]: opt.swatch }}
                onClick={() => void changePalette(opt.id)}
                aria-label={`${t("app.paletteLabel")}: ${t(opt.labelKey)}`}
              />
            </AppTooltip>
          ))}
        </div>

        <Button
          type="button"
          variant="outline"
          size="xs"
          disabled={busy}
          tooltip={t("app.surfaceToggleTooltip")}
          onClick={() => void handleCycleSurface()}
          aria-label={t("app.surfaceToggleTooltip")}
          className="wintheme-glass-pill gap-1.5 whitespace-nowrap rounded-full text-xs font-semibold shadow-[var(--shadow-soft-xs)]"
        >
          <Icon icon={surfaceInfo.icon} className="size-3.5 text-primary" />
          <span className="hidden lg:inline">{t(surfaceInfo.labelKey)}</span>
        </Button>

        <Button
          type="button"
          variant="outline"
          size="xs"
          disabled={busy}
          tooltip={t("app.appThemeTooltip")}
          onClick={() => void handleToggleAppTheme()}
          aria-label={t("app.appThemeTooltip")}
          className="wintheme-glass-pill gap-1.5 whitespace-nowrap rounded-lg text-xs font-semibold shadow-[var(--shadow-soft-xs)]"
        >
          <Icon
            icon={appThemeMode === "light" ? "lucide:sun" : "lucide:moon"}
            className="size-3.5"
          />
          <span className="hidden sm:inline">
            {appThemeMode === "light" ? t("app.appThemeLight") : t("app.appThemeDark")}
          </span>
        </Button>

        <Button
          type="button"
          variant="outline"
          size="xs"
          tooltip={t("tooltip.languageToggle")}
          onClick={() => void toggleLocale()}
          aria-label={t("tooltip.languageToggle")}
          className="min-w-[38px] whitespace-nowrap rounded-lg font-mono text-[11px] font-semibold shadow-[var(--shadow-soft-xs)]"
        >
          {locale}
        </Button>

        <div className="mx-0.5 h-4 w-px bg-border/80" />

        <div className="flex items-center gap-0.5">
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            tooltip={t("app.minimizeToTray")}
            onClick={() => void winThemeBridge.windowAction("hide_to_tray")}
            aria-label={t("app.minimizeToTray")}
            className="rounded-lg text-muted-foreground hover:text-foreground"
          >
            <Icon icon="lucide:arrow-down-to-line" className="size-3.5" />
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            tooltip={t("app.fullscreen")}
            onClick={() => void handleToggleFullscreen()}
            aria-label={t("app.fullscreen")}
            className="rounded-lg text-muted-foreground hover:text-foreground"
          >
            <Icon
              icon={isFullscreen ? "lucide:minimize-2" : "lucide:maximize-2"}
              className="size-3.5"
            />
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            tooltip={t("app.minimize")}
            onClick={() => void winThemeBridge.windowAction("minimize")}
            aria-label={t("app.minimize")}
            className="rounded-lg text-muted-foreground hover:text-foreground"
          >
            <Icon icon="lucide:minus" className="size-3.5" />
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="icon-xs"
            tooltip={t("app.close")}
            onClick={() => void winThemeBridge.windowAction("close")}
            aria-label={t("app.close")}
            className="rounded-lg text-muted-foreground hover:bg-destructive/15 hover:text-destructive"
          >
            <Icon icon="lucide:x" className="size-3.5" />
          </Button>
        </div>
      </div>
    </header>
  );
};
