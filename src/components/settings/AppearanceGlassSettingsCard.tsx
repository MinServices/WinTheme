"use client";

import React, { useEffect, useState } from "react";
import { UseFormReturn } from "react-hook-form";
import { Icon } from "@iconify/react";
import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  Slider,
  Switch,
} from "@min98/ui";
import { toast } from "sonner";
import { detectWallpaperMediaType } from "@/components/themes/wallpaperMediaShared";
import { useWinTheme } from "@/lib/WinThemeProvider";
import { winThemeBridge } from "@/lib/tauriBridge";
import { AppSettingsFormValues } from "@/schemas/settings.schema";
import { useWinThemeStore } from "@/stores/useWinThemeStore";
import { UiSurfaceStyle } from "@/types/wintheme";
import { parseError } from "@/utils/systemUtil";

interface AppearanceGlassSettingsCardProps {
  form: UseFormReturn<AppSettingsFormValues>;
  wallpaperPath: string;
  accentColorHex: string;
}

const SURFACE_OPTIONS: Array<{
  id: UiSurfaceStyle;
  icon: string;
  titleKey: string;
  descKey: string;
}> = [
  {
    id: "solid",
    icon: "lucide:square",
    titleKey: "settings.surfaceSolidTitle",
    descKey: "settings.surfaceSolidDesc",
  },
  {
    id: "liquid_glass",
    icon: "lucide:sparkles",
    titleKey: "settings.surfaceLiquidGlassTitle",
    descKey: "settings.surfaceLiquidGlassDesc",
  },
  {
    id: "mica",
    icon: "lucide:layers",
    titleKey: "settings.surfaceMicaTitle",
    descKey: "settings.surfaceMicaDesc",
  },
];

const FROST_PRESETS: Array<{ value: number; labelKey: string }> = [
  { value: 20, labelKey: "settings.frostPresetClear" },
  { value: 52, labelKey: "settings.frostPresetBalanced" },
  { value: 85, labelKey: "settings.frostPresetFrosted" },
];

export const AppearanceGlassSettingsCard: React.FC<
  AppearanceGlassSettingsCardProps
> = ({ form, wallpaperPath, accentColorHex }) => {
  const {
    t,
    appThemeMode,
    uiSurfaceStyle,
    liquidGlassFrost,
    antiFreezeGuard,
    activeGlassSafeMode,
    changeSurfaceStyle,
    previewGlassFrost,
    commitGlassFrost,
    changeAntiFreezeGuard,
  } = useWinTheme();
  const busy = useWinThemeStore((s) => s.busy);
  const [wallpaperDataUrl, setWallpaperDataUrl] = useState<string | null>(null);

  useEffect(() => {
    const cleanPath = wallpaperPath.trim();
    if (!cleanPath || detectWallpaperMediaType(cleanPath) !== "image") {
      setWallpaperDataUrl(null);
      return;
    }
    let cancelled = false;
    void winThemeBridge
      .getWallpaperPreview(cleanPath)
      .then((url) => {
        if (!cancelled) {
          setWallpaperDataUrl(url);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setWallpaperDataUrl(null);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [wallpaperPath]);

  const handleSelectSurface = async (surface: UiSurfaceStyle) => {
    form.setValue("uiSurfaceStyle", surface, { shouldDirty: false });
    try {
      await changeSurfaceStyle(surface);
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleFrostChange = (values: number[]) => {
    const next = values[0];
    if (typeof next !== "number") return;
    form.setValue("liquidGlassFrost", next, { shouldDirty: false });
    previewGlassFrost(next);
  };

  const handleFrostCommit = async (values: number[]) => {
    const next = values[0];
    if (typeof next !== "number") return;
    try {
      await commitGlassFrost(next);
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleApplyPreset = async (frost: number) => {
    form.setValue("liquidGlassFrost", frost, { shouldDirty: false });
    previewGlassFrost(frost);
    try {
      if (uiSurfaceStyle === "solid") {
        form.setValue("uiSurfaceStyle", "liquid_glass", { shouldDirty: false });
        await changeSurfaceStyle("liquid_glass");
      }
      await commitGlassFrost(frost);
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleToggleAntiFreeze = async (checked: boolean) => {
    form.setValue("antiFreezeGuard", checked, { shouldDirty: false });
    try {
      await changeAntiFreezeGuard(checked);
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const isSolid = uiSurfaceStyle === "solid";
  const frostRatio = liquidGlassFrost / 100;
  const isLightMode = appThemeMode === "light";

  const previewSurfaceAlpha = isSolid
    ? 0.96
    : uiSurfaceStyle === "mica"
      ? (isLightMode ? 0.42 : 0.34) + frostRatio * 0.36
      : (isLightMode ? 0.24 : 0.14) + frostRatio * 0.56;
  const previewBlurPx = isSolid
    ? 0
    : uiSurfaceStyle === "mica"
      ? 10
      : Math.round(6 + frostRatio * 18);
  const previewTintRgb = isLightMode ? "248, 250, 255" : "14, 21, 36";
  const previewTextClass = isLightMode ? "text-slate-900" : "text-slate-50";
  const previewSubTextClass = isLightMode ? "text-slate-700" : "text-slate-300";

  const activeModeBadge =
    uiSurfaceStyle === "liquid_glass"
      ? `${t("app.surfaceLiquidGlassShort")} · ${liquidGlassFrost}%`
      : uiSurfaceStyle === "mica"
        ? t("app.surfaceMicaShort")
        : t("app.surfaceSolidShort");

  return (
    <Card className="border-border/80 bg-card/90">
      <CardHeader>
        <div className="flex flex-wrap items-start justify-between gap-2">
          <div>
            <CardTitle className="flex items-center gap-2 text-base">
              <Icon icon="lucide:sparkles" className="size-4 text-primary" />
              <span>{t("settings.appearanceGlassTitle")}</span>
            </CardTitle>
            <CardDescription className="mt-1 text-xs">
              {t("settings.appearanceGlassDesc")}
            </CardDescription>
          </div>
          <Badge variant="outline" className="font-mono text-[11px]">
            {activeModeBadge}
          </Badge>
        </div>
      </CardHeader>

      <CardContent className="grid grid-cols-1 gap-4 lg:grid-cols-12">
        <div className="space-y-4 lg:col-span-7">
          <div
            className="grid grid-cols-1 gap-2 sm:grid-cols-3"
            role="radiogroup"
            aria-label={t("settings.surfaceStyleLabel")}
          >
            {SURFACE_OPTIONS.map((opt) => {
              const selected = uiSurfaceStyle === opt.id;
              return (
                <button
                  key={opt.id}
                  type="button"
                  disabled={busy}
                  onClick={() => void handleSelectSurface(opt.id)}
                  className={`flex flex-col items-start gap-1.5 rounded-xl border p-3 text-left transition-all ${
                    selected
                      ? "border-primary/60 bg-primary/12 text-foreground shadow-[var(--shadow-soft-xs)]"
                      : "border-border/75 bg-background/50 text-muted-foreground hover:border-border hover:bg-background/75 hover:text-foreground"
                  }`}
                >
                  <div className="flex w-full items-center justify-between gap-2">
                    <Icon
                      icon={opt.icon}
                      className={`size-4 ${selected ? "text-primary" : "text-muted-foreground"}`}
                    />
                    {selected && (
                      <Icon icon="lucide:check" className="size-3.5 text-primary" />
                    )}
                  </div>
                  <div className="text-xs font-semibold text-foreground">
                    {t(opt.titleKey)}
                  </div>
                  <div className="text-[11px] leading-snug text-muted-foreground">
                    {t(opt.descKey)}
                  </div>
                </button>
              );
            })}
          </div>

          <div
            className={`wintheme-glass-subcard space-y-3 rounded-xl border border-border/70 bg-background/55 p-3.5 transition-opacity ${
              isSolid ? "opacity-60" : "opacity-100"
            }`}
          >
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5 text-xs font-semibold text-foreground">
                <Icon icon="lucide:sliders-horizontal" className="size-3.5 text-primary" />
                <span>{t("settings.glassDensityLabel")}</span>
              </div>
              <span className="font-mono text-xs font-semibold text-primary">
                {liquidGlassFrost}%
              </span>
            </div>

            <div className="flex items-center gap-3">
              <div className="flex shrink-0 items-center gap-1 text-[11px] text-muted-foreground">
                <Icon icon="lucide:droplets" className="size-3.5" />
                <span>{t("settings.glassClearEnd")}</span>
              </div>
              <Slider
                value={[liquidGlassFrost]}
                min={0}
                max={100}
                step={1}
                disabled={busy || isSolid}
                aria-label={t("settings.glassDensityLabel")}
                onValueChange={handleFrostChange}
                onValueCommit={(vals) => void handleFrostCommit(vals)}
                className="flex-1"
              />
              <div className="flex shrink-0 items-center gap-1 text-[11px] text-muted-foreground">
                <span>{t("settings.glassFrostedEnd")}</span>
                <Icon icon="lucide:blend" className="size-3.5" />
              </div>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
              <span className="text-[11px] text-muted-foreground">
                {t("settings.glassDensityHint")}
              </span>
              <div className="flex items-center gap-1.5">
                {FROST_PRESETS.map((preset) => (
                  <Button
                    key={preset.value}
                    type="button"
                    size="xs"
                    variant={
                      !isSolid && Math.abs(liquidGlassFrost - preset.value) <= 3
                        ? "default"
                        : "outline"
                    }
                    disabled={busy}
                    onClick={() => void handleApplyPreset(preset.value)}
                    className="h-6 rounded-full px-2.5 text-[11px]"
                  >
                    {t(preset.labelKey)}
                  </Button>
                ))}
              </div>
            </div>
          </div>

          <div className="wintheme-glass-subcard flex items-start justify-between gap-3 rounded-xl border border-border/70 bg-background/55 p-3.5">
            <div className="space-y-1">
              <div className="flex flex-wrap items-center gap-2">
                <Icon icon="lucide:shield-check" className="size-3.5 text-emerald-700 dark:text-emerald-400" />
                <span className="text-xs font-semibold text-foreground">
                  {t("settings.antiFreezeLabel")}
                </span>
                {activeGlassSafeMode && (
                  <Badge variant="success" className="px-2 py-0 text-[10px]">
                    {t("settings.antiFreezeLiteActive")}
                  </Badge>
                )}
              </div>
              <p className="text-[11px] leading-snug text-muted-foreground">
                {t("settings.antiFreezeDesc")}
              </p>
            </div>
            <Switch
              checked={antiFreezeGuard}
              disabled={busy}
              aria-label={t("settings.antiFreezeLabel")}
              onCheckedChange={(checked) => void handleToggleAntiFreeze(checked)}
            />
          </div>
        </div>

        {/* Live Wallpaper Liquid Glass Preview */}
        <div className="lg:col-span-5">
          <div className="relative flex h-full min-h-[190px] flex-col justify-between overflow-hidden rounded-2xl border border-border/80 p-3.5 shadow-inner">
            {wallpaperDataUrl ? (
              <img
                src={wallpaperDataUrl}
                alt={t("settings.glassPreviewLabel")}
                className="pointer-events-none absolute inset-0 size-full object-cover"
              />
            ) : (
              <div
                aria-hidden="true"
                className="pointer-events-none absolute inset-0"
                style={{
                  backgroundImage: `radial-gradient(circle at 20% 20%, ${accentColorHex}99, transparent 58%), radial-gradient(circle at 82% 78%, rgba(56, 189, 248, 0.58), transparent 56%), linear-gradient(135deg, ${
                    isLightMode ? "#dbeafe, #e0e7ff, #fae8ff" : "#0f172a, #1e293b, #0c4a6e"
                  })`,
                }}
              />
            )}

            {/* Top miniature floating glass pill toolbar */}
            <div
              className={`relative z-10 flex items-center justify-between gap-2 rounded-full border px-3 py-1.5 shadow-sm transition-all ${previewTextClass}`}
              style={{
                backgroundColor: `rgba(${previewTintRgb}, ${Math.min(0.95, previewSurfaceAlpha + 0.06)})`,
                borderColor: isLightMode
                  ? "rgba(255, 255, 255, 0.78)"
                  : "rgba(255, 255, 255, 0.24)",
                backdropFilter: `blur(${previewBlurPx}px) saturate(155%)`,
                WebkitBackdropFilter: `blur(${previewBlurPx}px) saturate(155%)`,
                boxShadow: isLightMode
                  ? "inset 0 1px 0 rgba(255,255,255,0.9)"
                  : "inset 0 1px 0 rgba(255,255,255,0.22)",
              }}
            >
              <span className="flex items-center gap-1.5 text-[11px] font-semibold">
                <Icon icon="lucide:eye" className="size-3.5 text-primary" />
                <span>{t("settings.glassPreviewLabel")}</span>
              </span>
              <span className="rounded-full bg-primary/20 px-2 py-0.5 font-mono text-[10px] font-semibold text-foreground">
                {activeModeBadge}
              </span>
            </div>

            {/* Bottom miniature glass window card */}
            <div
              className={`relative z-10 mt-4 space-y-2 rounded-2xl border p-3.5 transition-all ${previewTextClass}`}
              style={{
                backgroundColor: `rgba(${previewTintRgb}, ${previewSurfaceAlpha})`,
                borderColor: isLightMode
                  ? "rgba(255, 255, 255, 0.75)"
                  : "rgba(255, 255, 255, 0.2)",
                backdropFilter: `blur(${previewBlurPx}px) saturate(155%)`,
                WebkitBackdropFilter: `blur(${previewBlurPx}px) saturate(155%)`,
                boxShadow: isLightMode
                  ? "inset 0 1px 0 rgba(255,255,255,0.9), 0 10px 24px -10px rgba(15,23,42,0.25)"
                  : "inset 0 1px 0 rgba(255,255,255,0.24), 0 12px 28px -10px rgba(2,6,23,0.65)",
              }}
            >
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2">
                  <span
                    className="size-3 rounded-full border border-white/40"
                    style={{ backgroundColor: accentColorHex }}
                  />
                  <span className="text-xs font-bold">{t("app.name")}</span>
                </div>
                <span className={`font-mono text-[10px] ${previewSubTextClass}`}>
                  DWM · {isLightMode ? t("app.modeLight") : t("app.modeDark")}
                </span>
              </div>
              <p className={`text-[11px] leading-relaxed ${previewSubTextClass}`}>
                {t("settings.glassPreviewCaption")}
              </p>
            </div>
          </div>
        </div>
      </CardContent>
    </Card>
  );
};
