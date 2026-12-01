"use client";

import React from "react";
import { Icon } from "@iconify/react";
import { Badge, Button, Card, CardContent, CardDescription, CardHeader, CardTitle } from "@min98/ui";
import { toast } from "sonner";
import { WallpaperPreviewThumb } from "@/components/themes/WallpaperPreviewThumb";
import { useWinTheme } from "@/lib/WinThemeProvider";
import { useWinThemeStore } from "@/stores/useWinThemeStore";
import { ThemeMode } from "@/types/wintheme";
import { formatMinutesCountdown, formatTime, parseError } from "@/utils/systemUtil";

export const OverviewDashboardView: React.FC = () => {
  const { locale, t } = useWinTheme();
  const snapshot = useWinThemeStore((s) => s.snapshot);
  const busy = useWinThemeStore((s) => s.busy);
  const switchQuickMode = useWinThemeStore((s) => s.switchQuickMode);
  const updateSchedule = useWinThemeStore((s) => s.updateSchedule);
  const rollbackLastSnapshot = useWinThemeStore((s) => s.rollbackLastSnapshot);
  const setActiveTab = useWinThemeStore((s) => s.setActiveTab);

  if (!snapshot) {
    return null;
  }

  const { currentAppearance, scheduleConfig, solarComputation, lastSnapshot, lastAutoEventMessage } =
    snapshot;

  const handleQuickMode = async (mode: ThemeMode) => {
    try {
      await switchQuickMode(mode);
      toast.success(
        t("message.quickModeApplied", {
          mode: t(mode === "light" ? "app.modeLight" : "app.modeDark"),
        })
      );
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleEnableSunsetAuto = async () => {
    try {
      await updateSchedule({
        ...scheduleConfig,
        enabled: true,
        mode: "sunset_sunrise",
        pausedUntilEpochMs: 0,
      });
      toast.success(t("message.scheduleSaved"));
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleRollback = async () => {
    try {
      await rollbackLastSnapshot();
      toast.success(t("message.snapshotRolledBack"));
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const isPaused = scheduleConfig.pausedUntilEpochMs > Date.now();
  const isCustomTime = scheduleConfig.mode === "custom_time";

  return (
    <div className="mx-auto flex w-full max-w-5xl flex-col gap-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-xl font-bold tracking-tight text-foreground">
          {t("overview.title")}
        </h1>

        <div className="flex flex-wrap items-center gap-2">
          <Badge
            variant={currentAppearance.onBattery ? "warning" : "success"}
            className="gap-1.5 px-2.5 py-1 text-xs"
          >
            <Icon
              icon={
                currentAppearance.onBattery
                  ? "lucide:battery"
                  : "lucide:battery-charging"
              }
              className="size-3.5"
            />
            <span>
              {currentAppearance.onBattery
                ? t("overview.onBattery")
                : t("overview.onAcPower")}
            </span>
          </Badge>

          <Badge
            variant={currentAppearance.isFullscreenBusy ? "warning" : "outline"}
            className="gap-1.5 px-2.5 py-1 text-xs"
          >
            <Icon icon="lucide:gamepad-2" className="size-3.5" />
            <span>
              {currentAppearance.isFullscreenBusy
                ? t("overview.fullscreenBusy")
                : t("overview.desktopIdle")}
            </span>
          </Badge>
        </div>
      </div>

      {/* Live Windows Appearance State Grid */}
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
        <Card className="border-border/80 bg-card/85">
          <CardHeader className="pb-2">
            <CardDescription className="text-[11px] uppercase tracking-wider">
              {t("overview.systemModeLabel")}
            </CardDescription>
            <CardTitle className="flex items-center gap-2 text-base">
              <Icon
                icon={currentAppearance.systemUsesLight ? "lucide:sun" : "lucide:moon"}
                className="size-4 text-primary"
              />
              <span>
                {currentAppearance.systemUsesLight
                  ? t("app.modeLight")
                  : t("app.modeDark")}
              </span>
            </CardTitle>
          </CardHeader>
        </Card>

        <Card className="border-border/80 bg-card/85">
          <CardHeader className="pb-2">
            <CardDescription className="text-[11px] uppercase tracking-wider">
              {t("overview.appModeLabel")}
            </CardDescription>
            <CardTitle className="flex items-center gap-2 text-base">
              <Icon
                icon={currentAppearance.appsUseLight ? "lucide:sun" : "lucide:moon"}
                className="size-4 text-primary"
              />
              <span>
                {currentAppearance.appsUseLight
                  ? t("app.modeLight")
                  : t("app.modeDark")}
              </span>
            </CardTitle>
          </CardHeader>
        </Card>

        <Card className="border-border/80 bg-card/85">
          <CardHeader className="pb-2">
            <CardDescription className="text-[11px] uppercase tracking-wider">
              {t("overview.accentColorLabel")}
            </CardDescription>
            <CardTitle className="flex items-center gap-2 font-mono text-base">
              <span
                className="size-4 shrink-0 rounded-md border border-border"
                style={{ backgroundColor: currentAppearance.accentColorHex }}
              />
              <span>{currentAppearance.accentColorHex}</span>
            </CardTitle>
          </CardHeader>
        </Card>

        <Card className="border-border/80 bg-card/85">
          <CardHeader className="pb-2">
            <CardDescription className="text-[11px] uppercase tracking-wider">
              {t("overview.transparencyLabel")}
            </CardDescription>
            <CardTitle className="flex items-center gap-2 text-base">
              <Icon icon="lucide:sparkles" className="size-4 text-primary" />
              <span>
                {currentAppearance.enableTransparency
                  ? t("label.enable")
                  : t("label.disable")}
              </span>
            </CardTitle>
          </CardHeader>
        </Card>
      </div>

      {/* Auto-Switch Quick Switcher + Solar Horizon */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <Card className="border-border/80 bg-card/90">
          <CardHeader>
            <CardTitle className="flex items-center gap-2 text-base">
              <Icon icon="lucide:sliders-horizontal" className="size-4 text-primary" />
              <span>{t("overview.quickSwitcherTitle")}</span>
            </CardTitle>
          </CardHeader>
          <CardContent className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            <Button
              type="button"
              variant={currentAppearance.systemUsesLight ? "default" : "outline"}
              disabled={busy}
              tooltip={t("tooltip.quickSwitchLight")}
              onClick={() => void handleQuickMode("light")}
              className="h-11 justify-start gap-2.5 rounded-xl px-4 text-xs font-semibold"
            >
              <Icon icon="lucide:sun" className="size-4 text-amber-600 dark:text-amber-400" />
              <span>{t("overview.switchToLightBtn")}</span>
            </Button>

            <Button
              type="button"
              variant={!currentAppearance.systemUsesLight ? "default" : "outline"}
              disabled={busy}
              tooltip={t("tooltip.quickSwitchDark")}
              onClick={() => void handleQuickMode("dark")}
              className="h-11 justify-start gap-2.5 rounded-xl px-4 text-xs font-semibold"
            >
              <Icon icon="lucide:moon" className="size-4 text-indigo-600 dark:text-indigo-400" />
              <span>{t("overview.switchToDarkBtn")}</span>
            </Button>

            <Button
              type="button"
              variant="outline"
              disabled={busy}
              tooltip={t("tooltip.enableAutoSunset")}
              onClick={() => void handleEnableSunsetAuto()}
              className="h-10 justify-start gap-2 rounded-xl px-4 text-xs font-medium"
            >
              <Icon icon="lucide:sunrise" className="size-4 text-primary" />
              <span className="truncate">{t("overview.enableAutoSunsetBtn")}</span>
            </Button>

            <Button
              type="button"
              variant="outline"
              disabled={busy || !lastSnapshot}
              tooltip={t("tooltip.rollbackSnapshot")}
              onClick={() => void handleRollback()}
              className="h-10 justify-start gap-2 rounded-xl px-4 text-xs font-medium"
            >
              <Icon icon="lucide:rotate-ccw" className="size-4 text-primary" />
              <span className="truncate">{t("overview.rollbackBtn")}</span>
            </Button>
          </CardContent>
        </Card>

        <Card className="border-border/80 bg-card/90">
          <CardHeader>
            <div className="flex items-center justify-between gap-2">
              <CardTitle className="flex items-center gap-2 text-base">
                <Icon icon="lucide:calendar-clock" className="size-4 text-primary" />
                <span>{t("overview.solarTimelineTitle")}</span>
              </CardTitle>
              <Badge variant={scheduleConfig.enabled ? "success" : "secondary"}>
                {isPaused
                  ? t("status.paused")
                  : scheduleConfig.enabled
                    ? t("status.enabled")
                    : t("status.disabled")}
              </Badge>
            </div>
            <CardDescription className="text-xs">
              {scheduleConfig.enabled
                ? `${isCustomTime ? t("autoSwitch.modeCustomTime") : scheduleConfig.locationLabel} · ${solarComputation.nextTransitionHhmm} (${formatMinutesCountdown(
                    solarComputation.nextTransitionInMinutes,
                    locale
                  )})`
                : isPaused
                  ? t("overview.autoPausedHint")
                  : t("overview.autoOffHint")}
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            <div className="grid grid-cols-2 gap-3">
              <div className="rounded-xl border border-border/70 bg-background/60 p-3">
                <div className="flex items-center gap-1.5 text-xs text-muted-foreground">
                  <Icon
                    icon={isCustomTime ? "lucide:sun" : "lucide:sunrise"}
                    className="size-4 text-amber-600 dark:text-amber-400"
                  />
                  <span>
                    {isCustomTime
                      ? t("overview.customLightTimeLabel")
                      : t("overview.sunriseLabel")}
                  </span>
                </div>
                <div className="mt-1 font-mono text-lg font-bold text-foreground">
                  {solarComputation.sunriseHhmm}
                </div>
              </div>
              <div className="rounded-xl border border-border/70 bg-background/60 p-3">
                <div className="flex items-center gap-1.5 text-xs text-muted-foreground">
                  <Icon
                    icon={isCustomTime ? "lucide:moon" : "lucide:sunset"}
                    className="size-4 text-indigo-600 dark:text-indigo-400"
                  />
                  <span>
                    {isCustomTime
                      ? t("overview.customDarkTimeLabel")
                      : t("overview.sunsetLabel")}
                  </span>
                </div>
                <div className="mt-1 font-mono text-lg font-bold text-foreground">
                  {solarComputation.sunsetHhmm}
                </div>
              </div>
            </div>

            <div className="flex items-center justify-between gap-2">
              <Button
                type="button"
                variant="outline"
                size="sm"
                tooltip={t("tooltip.openAutoSwitchTab")}
                onClick={() => setActiveTab("auto-switch")}
                className="gap-1.5 rounded-xl text-xs"
              >
                <Icon icon="lucide:sliders-horizontal" className="size-3.5" />
                <span>{t("nav.autoSwitch")}</span>
              </Button>
              {lastSnapshot && (
                <span className="font-mono text-[11px] text-muted-foreground">
                  {formatTime(lastSnapshot.createdAt, locale)}
                </span>
              )}
            </div>
          </CardContent>
        </Card>
      </div>

      {/* Active Theme & Wallpaper Detail Card */}
      <Card className="border-border/80 bg-card/85">
        <CardContent className="grid grid-cols-1 items-center gap-4 pt-5 md:grid-cols-[220px_1fr]">
          <div className="overflow-hidden rounded-xl border border-border/70">
            <WallpaperPreviewThumb
              wallpaperPath={currentAppearance.currentWallpaper}
              accentColorHex={currentAppearance.accentColorHex}
              mode={currentAppearance.systemUsesLight ? "light" : "dark"}
              heightClass="h-28 border-b-0"
            />
          </div>

          <div className="grid min-w-0 grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="min-w-0">
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
                {t("overview.activeWallpaperLabel")}
              </div>
              <div
                className="mt-1 truncate font-mono text-xs text-foreground"
                title={currentAppearance.currentWallpaper}
              >
                {currentAppearance.currentWallpaper || t("overview.noWallpaper")}
              </div>
            </div>
            <div className="min-w-0">
              <div className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
                {t("overview.activeThemeLabel")}
              </div>
              <div
                className="mt-1 truncate font-mono text-xs text-foreground"
                title={currentAppearance.currentThemePath}
              >
                {currentAppearance.currentThemePath || t("overview.noThemePath")}
              </div>
            </div>
            {lastAutoEventMessage && (
              <div className="min-w-0 sm:col-span-2">
                <div className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
                  {t("overview.lastAutoEvent")}
                </div>
                <div className="mt-1 font-mono text-xs text-primary">
                  {lastAutoEventMessage}
                </div>
              </div>
            )}
          </div>
        </CardContent>
      </Card>
    </div>
  );
};
