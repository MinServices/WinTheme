"use client";

import { create } from "zustand";
import { createJSONStorage, persist } from "zustand/middleware";
import { SupportedLocale } from "@/lib/i18n";
import { winThemeBridge } from "@/lib/tauriBridge";
import {
  AppFullSnapshotDto,
  AppSettingsDto,
  AutoSwitchConfigDto,
  CustomThemeUpsertInput,
  HookExclusionUpsertInput,
  ShellSettingsDto,
  ThemeMode,
  UiPaletteId,
  UiSurfaceStyle,
  UpdateCheckResultDto,
  WinThemeNavTab,
} from "@/types/wintheme";

interface WinThemeStoreState {
  activeTab: WinThemeNavTab;
  locale: SupportedLocale;
  uiPalette: UiPaletteId;
  appThemeMode: ThemeMode;
  uiSurfaceStyle: UiSurfaceStyle;
  liquidGlassFrost: number;
  antiFreezeGuard: boolean;
  activeGlassSafeMode: boolean;
  snapshot: AppFullSnapshotDto | null;
  lastUpdateCheck: UpdateCheckResultDto | null;
  checkingUpdate: boolean;
  installingUpdate: boolean;
  busy: boolean;
  initialized: boolean;
  setActiveTab: (tab: WinThemeNavTab) => void;
  setLocaleLocal: (locale: SupportedLocale) => void;
  setUiPaletteLocal: (palette: UiPaletteId) => void;
  setAppThemeModeLocal: (mode: ThemeMode) => void;
  setUiSurfaceStyleLocal: (surface: UiSurfaceStyle) => void;
  setLiquidGlassFrostLocal: (frost: number) => void;
  setAntiFreezeGuardLocal: (enabled: boolean) => void;
  setLastUpdateCheck: (result: UpdateCheckResultDto | null) => void;
  hydrateFromSnapshot: (snap: AppFullSnapshotDto) => void;
  initialize: () => Promise<void>;
  rescanSystemThemes: () => Promise<void>;
  applyBuiltinTheme: (themeId: string, method: "fast" | "native") => Promise<void>;
  switchQuickMode: (mode: ThemeMode) => Promise<void>;
  upsertCustomTheme: (input: CustomThemeUpsertInput) => Promise<void>;
  deleteCustomThemes: (ids: string[]) => Promise<void>;
  applyCustomTheme: (id: string, phase: ThemeMode | null) => Promise<void>;
  exportCustomThemeFile: (id: string) => Promise<string>;
  importThemeFile: (filePath: string) => Promise<void>;
  updateSchedule: (config: AutoSwitchConfigDto) => Promise<void>;
  pauseAutoSwitch: (hours: number) => Promise<void>;
  evaluateAutoSwitchNow: () => Promise<void>;
  updateSettings: (settings: AppSettingsDto) => Promise<void>;
  captureSnapshotNow: (reason: string) => Promise<void>;
  rollbackLastSnapshot: () => Promise<void>;
  checkAppUpdate: (customUrl?: string, isManual?: boolean) => Promise<UpdateCheckResultDto>;
  installAppUpdate: (result: UpdateCheckResultDto) => Promise<string>;
  updateShellSettings: (settings: ShellSettingsDto) => Promise<void>;
  upsertHookExclusion: (input: HookExclusionUpsertInput) => Promise<void>;
  toggleHookExclusion: (id: string, enabled: boolean) => Promise<void>;
  deleteHookExclusion: (id: string) => Promise<void>;
  emergencyRestoreShell: () => Promise<void>;
}

function applyDomAttributes(
  palette: UiPaletteId,
  appMode: ThemeMode,
  surface: UiSurfaceStyle,
  frost: number,
  glassSafeMode: boolean
): void {
  if (typeof document !== "undefined") {
    const clampedFrost = Math.max(0, Math.min(100, Math.round(frost)));
    document.documentElement.setAttribute("data-theme", palette);
    document.documentElement.setAttribute("data-app-mode", appMode);
    document.documentElement.setAttribute("data-surface", surface);
    document.documentElement.setAttribute(
      "data-glass-safe",
      glassSafeMode ? "lite" : "normal"
    );
    document.documentElement.style.setProperty("--glass-frost", String(clampedFrost / 100));
    document.documentElement.classList.toggle("dark", appMode === "dark");
    document.documentElement.style.colorScheme = appMode;
  }
}

export const useWinThemeStore = create<WinThemeStoreState>()(
  persist(
    (set, get) => ({
      activeTab: "overview",
      locale: "VI",
      uiPalette: "default",
      appThemeMode: "dark",
      uiSurfaceStyle: "solid",
      liquidGlassFrost: 52,
      antiFreezeGuard: true,
      activeGlassSafeMode: false,
      snapshot: null,
      lastUpdateCheck: null,
      checkingUpdate: false,
      installingUpdate: false,
      busy: false,
      initialized: false,

      setActiveTab: (activeTab) => set({ activeTab }),

      setLocaleLocal: (locale) => set({ locale }),

      setLastUpdateCheck: (lastUpdateCheck) => set({ lastUpdateCheck }),

      setUiPaletteLocal: (uiPalette) => {
        applyDomAttributes(
          uiPalette,
          get().appThemeMode,
          get().uiSurfaceStyle,
          get().liquidGlassFrost,
          get().activeGlassSafeMode
        );
        set({ uiPalette });
      },

      setAppThemeModeLocal: (appThemeMode) => {
        applyDomAttributes(
          get().uiPalette,
          appThemeMode,
          get().uiSurfaceStyle,
          get().liquidGlassFrost,
          get().activeGlassSafeMode
        );
        set({ appThemeMode });
      },

      setUiSurfaceStyleLocal: (uiSurfaceStyle) => {
        applyDomAttributes(
          get().uiPalette,
          get().appThemeMode,
          uiSurfaceStyle,
          get().liquidGlassFrost,
          get().activeGlassSafeMode
        );
        set({ uiSurfaceStyle });
      },

      setLiquidGlassFrostLocal: (rawFrost) => {
        const liquidGlassFrost = Math.max(0, Math.min(100, Math.round(rawFrost)));
        applyDomAttributes(
          get().uiPalette,
          get().appThemeMode,
          get().uiSurfaceStyle,
          liquidGlassFrost,
          get().activeGlassSafeMode
        );
        set({ liquidGlassFrost });
      },

      setAntiFreezeGuardLocal: (antiFreezeGuard) => {
        set({ antiFreezeGuard });
      },

      hydrateFromSnapshot: (snap) => {
        const nextPalette = snap.appSettings.uiPalette || get().uiPalette;
        const nextAppMode = snap.appSettings.appThemeMode || get().appThemeMode;
        const nextSurface = snap.appSettings.uiSurfaceStyle || get().uiSurfaceStyle;
        const nextFrost =
          typeof snap.appSettings.liquidGlassFrost === "number"
            ? snap.appSettings.liquidGlassFrost
            : get().liquidGlassFrost;
        const nextGuard =
          typeof snap.appSettings.antiFreezeGuard === "boolean"
            ? snap.appSettings.antiFreezeGuard
            : get().antiFreezeGuard;
        const nextSafeMode = Boolean(snap.activeGlassSafeMode);
        const nextLocale = snap.appSettings.language === "EN" ? "EN" : "VI";
        applyDomAttributes(nextPalette, nextAppMode, nextSurface, nextFrost, nextSafeMode);
        set({
          snapshot: snap,
          uiPalette: nextPalette,
          appThemeMode: nextAppMode,
          uiSurfaceStyle: nextSurface,
          liquidGlassFrost: nextFrost,
          antiFreezeGuard: nextGuard,
          activeGlassSafeMode: nextSafeMode,
          locale: nextLocale,
          initialized: true,
        });
      },

      initialize: async () => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.getFullSnapshot();
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      rescanSystemThemes: async () => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.rescanSystemThemes();
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      applyBuiltinTheme: async (themeId, method) => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.applyBuiltinTheme(themeId, method);
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      switchQuickMode: async (mode) => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.switchQuickMode(mode);
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      upsertCustomTheme: async (input) => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.upsertCustomTheme(input);
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      deleteCustomThemes: async (ids) => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.deleteCustomThemes(ids);
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      applyCustomTheme: async (id, phase) => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.applyCustomTheme(id, phase);
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      exportCustomThemeFile: async (id) => {
        set({ busy: true });
        try {
          const updated = await winThemeBridge.exportCustomThemeFile(id);
          const snap = await winThemeBridge.getFullSnapshot();
          get().hydrateFromSnapshot(snap);
          return updated.exportedThemePath;
        } finally {
          set({ busy: false });
        }
      },

      importThemeFile: async (filePath) => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.importThemeFile(filePath);
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      updateSchedule: async (config) => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.updateAutoSwitchConfig(config);
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      pauseAutoSwitch: async (hours) => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.pauseAutoSwitch(hours);
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      evaluateAutoSwitchNow: async () => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.evaluateAutoSwitchNow();
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      updateSettings: async (settings) => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.updateAppSettings(settings);
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      captureSnapshotNow: async (reason) => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.captureSnapshotNow(reason);
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      rollbackLastSnapshot: async () => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.rollbackLastSnapshot();
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      checkAppUpdate: async (customUrl, isManual = true) => {
        set({ checkingUpdate: true });
        try {
          const result = await winThemeBridge.checkAppUpdate(customUrl, isManual);
          set({ lastUpdateCheck: result });
          return result;
        } finally {
          set({ checkingUpdate: false });
        }
      },

      installAppUpdate: async (result) => {
        set({ installingUpdate: true });
        try {
          return await winThemeBridge.installAppUpdate(
            result.downloadUrl,
            result.assetFileName,
            result.latestVersion
          );
        } finally {
          set({ installingUpdate: false });
        }
      },

      updateShellSettings: async (shellSettings) => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.updateShellSettings(shellSettings);
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      upsertHookExclusion: async (input) => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.upsertHookExclusion(input);
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      toggleHookExclusion: async (id, enabled) => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.toggleHookExclusion(id, enabled);
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      deleteHookExclusion: async (id) => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.deleteHookExclusion(id);
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },

      emergencyRestoreShell: async () => {
        set({ busy: true });
        try {
          const snap = await winThemeBridge.emergencyRestoreShell();
          get().hydrateFromSnapshot(snap);
        } finally {
          set({ busy: false });
        }
      },
    }),
    {
      name: "wintheme.ui.store.v1",
      storage: createJSONStorage(() => localStorage),
      skipHydration: true,
      partialize: (state) => ({
        locale: state.locale,
        uiPalette: state.uiPalette,
        appThemeMode: state.appThemeMode,
        uiSurfaceStyle: state.uiSurfaceStyle,
        liquidGlassFrost: state.liquidGlassFrost,
        antiFreezeGuard: state.antiFreezeGuard,
        activeTab: state.activeTab,
      }),
    }
  )
);
