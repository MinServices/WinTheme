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
  ThemeMode,
  UiPaletteId,
  UpdateCheckResultDto,
  WinThemeNavTab,
} from "@/types/wintheme";

interface WinThemeStoreState {
  activeTab: WinThemeNavTab;
  locale: SupportedLocale;
  uiPalette: UiPaletteId;
  appThemeMode: ThemeMode;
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
}

function applyDomAttributes(palette: UiPaletteId, appMode: ThemeMode): void {
  if (typeof document !== "undefined") {
    document.documentElement.setAttribute("data-theme", palette);
    document.documentElement.setAttribute("data-app-mode", appMode);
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
        applyDomAttributes(uiPalette, get().appThemeMode);
        set({ uiPalette });
      },

      setAppThemeModeLocal: (appThemeMode) => {
        applyDomAttributes(get().uiPalette, appThemeMode);
        set({ appThemeMode });
      },

      hydrateFromSnapshot: (snap) => {
        const nextPalette = snap.appSettings.uiPalette || get().uiPalette;
        const nextAppMode = snap.appSettings.appThemeMode || get().appThemeMode;
        const nextLocale = snap.appSettings.language === "EN" ? "EN" : "VI";
        applyDomAttributes(nextPalette, nextAppMode);
        set({
          snapshot: snap,
          uiPalette: nextPalette,
          appThemeMode: nextAppMode,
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
    }),
    {
      name: "wintheme.ui.store.v1",
      storage: createJSONStorage(() => localStorage),
      skipHydration: true,
      partialize: (state) => ({
        locale: state.locale,
        uiPalette: state.uiPalette,
        appThemeMode: state.appThemeMode,
        activeTab: state.activeTab,
      }),
    }
  )
);
