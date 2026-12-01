"use client";

import React, { createContext, useCallback, useContext, useEffect, useMemo } from "react";
import { addCollection } from "@iconify/react";
import lucideIcons from "@iconify-json/lucide/icons.json";
import { SupportedLocale, translateKey } from "@/lib/i18n";
import { winThemeBridge } from "@/lib/tauriBridge";
import { useWinThemeStore } from "@/stores/useWinThemeStore";
import { ThemeMode, UiPaletteId, UiSurfaceStyle } from "@/types/wintheme";
import { toast } from "sonner";

addCollection(lucideIcons);

export const UI_PALETTES: Array<{ id: UiPaletteId; swatch: string; labelKey: string }> = [
  { id: "default", swatch: "#94a3b8", labelKey: "app.paletteDefault" },
  { id: "ocean", swatch: "#38bdf8", labelKey: "app.paletteOcean" },
  { id: "emerald", swatch: "#34d399", labelKey: "app.paletteEmerald" },
  { id: "amber", swatch: "#fbbf24", labelKey: "app.paletteAmber" },
  { id: "violet", swatch: "#a78bfa", labelKey: "app.paletteViolet" },
];

interface WinThemeContextValue {
  locale: SupportedLocale;
  uiPalette: UiPaletteId;
  appThemeMode: ThemeMode;
  uiSurfaceStyle: UiSurfaceStyle;
  liquidGlassFrost: number;
  antiFreezeGuard: boolean;
  activeGlassSafeMode: boolean;
  t: (key: string, vars?: Record<string, string | number>) => string;
  toggleLocale: () => Promise<void>;
  changePalette: (palette: UiPaletteId) => Promise<void>;
  toggleAppThemeMode: () => Promise<ThemeMode>;
  changeSurfaceStyle: (surface: UiSurfaceStyle) => Promise<void>;
  previewGlassFrost: (frost: number) => void;
  commitGlassFrost: (frost: number) => Promise<void>;
  changeAntiFreezeGuard: (enabled: boolean) => Promise<void>;
}

const WinThemeContext = createContext<WinThemeContextValue | null>(null);

export const WinThemeProvider: React.FC<{ children: React.ReactNode }> = ({
  children,
}) => {
  const locale = useWinThemeStore((s) => s.locale);
  const uiPalette = useWinThemeStore((s) => s.uiPalette);
  const appThemeMode = useWinThemeStore((s) => s.appThemeMode);
  const uiSurfaceStyle = useWinThemeStore((s) => s.uiSurfaceStyle);
  const liquidGlassFrost = useWinThemeStore((s) => s.liquidGlassFrost);
  const antiFreezeGuard = useWinThemeStore((s) => s.antiFreezeGuard);
  const activeGlassSafeMode = useWinThemeStore((s) => s.activeGlassSafeMode);
  const snapshot = useWinThemeStore((s) => s.snapshot);
  const setLocaleLocal = useWinThemeStore((s) => s.setLocaleLocal);
  const setUiPaletteLocal = useWinThemeStore((s) => s.setUiPaletteLocal);
  const setAppThemeModeLocal = useWinThemeStore((s) => s.setAppThemeModeLocal);
  const setUiSurfaceStyleLocal = useWinThemeStore((s) => s.setUiSurfaceStyleLocal);
  const setLiquidGlassFrostLocal = useWinThemeStore((s) => s.setLiquidGlassFrostLocal);
  const setAntiFreezeGuardLocal = useWinThemeStore((s) => s.setAntiFreezeGuardLocal);
  const setLastUpdateCheck = useWinThemeStore((s) => s.setLastUpdateCheck);
  const hydrateFromSnapshot = useWinThemeStore((s) => s.hydrateFromSnapshot);
  const initialize = useWinThemeStore((s) => s.initialize);
  const updateSettings = useWinThemeStore((s) => s.updateSettings);

  useEffect(() => {
    void useWinThemeStore.persist.rehydrate();
    void initialize();

    let unlistenState: (() => void) | undefined;
    let unlistenUpdate: (() => void) | undefined;

    void winThemeBridge
      .subscribeStateUpdates((nextSnap) => {
        hydrateFromSnapshot(nextSnap);
      })
      .then((fn) => {
        unlistenState = fn;
      });

    void winThemeBridge
      .subscribeUpdateEvents({
        onUpdateAvailable: (res) => {
          setLastUpdateCheck(res);
          const curLocale = useWinThemeStore.getState().locale;
          toast.info(
            translateKey(curLocale, "message.updateAvailableToast", {
              version: res.latestVersion,
            })
          );
        },
        onUpdateCheckResult: (res) => {
          setLastUpdateCheck(res);
          const curLocale = useWinThemeStore.getState().locale;
          if (res.hasUpdate) {
            toast.info(
              translateKey(curLocale, "message.updateAvailableToast", {
                version: res.latestVersion,
              })
            );
          } else {
            toast.success(
              translateKey(curLocale, "message.updateUpToDate", {
                version: res.currentVersion,
              })
            );
          }
        },
        onUpdateCheckError: (msg) => {
          const curLocale = useWinThemeStore.getState().locale;
          toast.error(
            translateKey(curLocale, "error.operationFailed", { detail: msg })
          );
        },
      })
      .then((fn) => {
        unlistenUpdate = fn;
      });

    return () => {
      if (unlistenState) unlistenState();
      if (unlistenUpdate) unlistenUpdate();
    };
  }, [hydrateFromSnapshot, initialize, setLastUpdateCheck]);

  useEffect(() => {
    const clampedFrost = Math.max(0, Math.min(100, Math.round(liquidGlassFrost)));
    const ratio = clampedFrost / 100;
    document.documentElement.setAttribute("data-theme", uiPalette);
    document.documentElement.setAttribute("data-app-mode", appThemeMode);
    document.documentElement.setAttribute("data-surface", uiSurfaceStyle);
    document.documentElement.setAttribute(
      "data-glass-safe",
      activeGlassSafeMode ? "lite" : "normal"
    );
    document.documentElement.style.setProperty("--glass-frost", ratio.toFixed(3));
    document.documentElement.style.setProperty(
      "--lg-panel-blur",
      `${Math.round(14 + ratio * 22)}px`
    );
    document.documentElement.classList.toggle("dark", appThemeMode === "dark");
    document.documentElement.style.colorScheme = appThemeMode;
  }, [uiPalette, appThemeMode, uiSurfaceStyle, liquidGlassFrost, activeGlassSafeMode]);

  const t = useCallback(
    (key: string, vars?: Record<string, string | number>) =>
      translateKey(locale, key, vars),
    [locale]
  );

  const toggleLocale = useCallback(async () => {
    const next: SupportedLocale = locale === "VI" ? "EN" : "VI";
    setLocaleLocal(next);
    if (snapshot) {
      await updateSettings({
        ...snapshot.appSettings,
        language: next,
      });
    }
  }, [locale, setLocaleLocal, snapshot, updateSettings]);

  const changePalette = useCallback(
    async (palette: UiPaletteId) => {
      setUiPaletteLocal(palette);
      if (snapshot) {
        await updateSettings({
          ...snapshot.appSettings,
          uiPalette: palette,
        });
      }
    },
    [setUiPaletteLocal, snapshot, updateSettings]
  );

  const toggleAppThemeMode = useCallback(async (): Promise<ThemeMode> => {
    const nextMode: ThemeMode = appThemeMode === "dark" ? "light" : "dark";
    setAppThemeModeLocal(nextMode);
    if (snapshot) {
      await updateSettings({
        ...snapshot.appSettings,
        appThemeMode: nextMode,
      });
    }
    return nextMode;
  }, [appThemeMode, setAppThemeModeLocal, snapshot, updateSettings]);

  const changeSurfaceStyle = useCallback(
    async (surface: UiSurfaceStyle) => {
      setUiSurfaceStyleLocal(surface);
      if (snapshot) {
        await updateSettings({
          ...snapshot.appSettings,
          uiSurfaceStyle: surface,
        });
      }
    },
    [setUiSurfaceStyleLocal, snapshot, updateSettings]
  );

  const previewGlassFrost = useCallback(
    (frost: number) => {
      setLiquidGlassFrostLocal(frost);
    },
    [setLiquidGlassFrostLocal]
  );

  const commitGlassFrost = useCallback(
    async (frost: number) => {
      const clamped = Math.max(0, Math.min(100, Math.round(frost)));
      setLiquidGlassFrostLocal(clamped);
      if (snapshot) {
        await updateSettings({
          ...snapshot.appSettings,
          liquidGlassFrost: clamped,
        });
      }
    },
    [setLiquidGlassFrostLocal, snapshot, updateSettings]
  );

  const changeAntiFreezeGuard = useCallback(
    async (enabled: boolean) => {
      setAntiFreezeGuardLocal(enabled);
      if (snapshot) {
        await updateSettings({
          ...snapshot.appSettings,
          antiFreezeGuard: enabled,
        });
      }
    },
    [setAntiFreezeGuardLocal, snapshot, updateSettings]
  );

  const value = useMemo<WinThemeContextValue>(
    () => ({
      locale,
      uiPalette,
      appThemeMode,
      uiSurfaceStyle,
      liquidGlassFrost,
      antiFreezeGuard,
      activeGlassSafeMode,
      t,
      toggleLocale,
      changePalette,
      toggleAppThemeMode,
      changeSurfaceStyle,
      previewGlassFrost,
      commitGlassFrost,
      changeAntiFreezeGuard,
    }),
    [
      locale,
      uiPalette,
      appThemeMode,
      uiSurfaceStyle,
      liquidGlassFrost,
      antiFreezeGuard,
      activeGlassSafeMode,
      t,
      toggleLocale,
      changePalette,
      toggleAppThemeMode,
      changeSurfaceStyle,
      previewGlassFrost,
      commitGlassFrost,
      changeAntiFreezeGuard,
    ]
  );

  return (
    <WinThemeContext.Provider value={value}>{children}</WinThemeContext.Provider>
  );
};

export function useWinTheme(): WinThemeContextValue {
  const ctx = useContext(WinThemeContext);
  if (!ctx) {
    throw new Error("useWinTheme must be used within WinThemeProvider");
  }
  return ctx;
}
