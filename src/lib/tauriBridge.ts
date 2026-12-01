import {
  AppFullSnapshotDto,
  AppSettingsDto,
  AutoSwitchConfigDto,
  CustomThemeRecordDto,
  CustomThemeUpsertInput,
  HookExclusionUpsertInput,
  RunningAppCandidateDto,
  ShellSettingsDto,
  ThemeMode,
  UpdateCheckResultDto,
} from "@/types/wintheme";

export const DEFAULT_GITHUB_RELEASE_URL =
  "https://api.github.com/repos/MinServices/WinTheme/releases/latest";

const PREVIEW_SNAPSHOT: AppFullSnapshotDto = {
  appVersion: "0.2.0",
  isWindows: false,
  systemThemes: [
    {
      id: "win-aero",
      name: "Windows (Light)",
      filePath: "C:\\Windows\\Resources\\Themes\\aero.theme",
      category: "system",
      systemMode: "light",
      appMode: "light",
      accentColorHex: "#0078D4",
      wallpaperPath: "C:\\Windows\\Web\\Wallpaper\\Windows\\img0.jpg",
      wallpaperStyle: "fill",
      isSlideshow: false,
      enableTransparency: true,
      colorPrevalence: false,
      cursorScheme: "Windows Default",
      soundScheme: "Windows Default",
      isActive: false,
    },
    {
      id: "win-dark",
      name: "Windows (Dark)",
      filePath: "C:\\Windows\\Resources\\Themes\\dark.theme",
      category: "system",
      systemMode: "dark",
      appMode: "dark",
      accentColorHex: "#0078D4",
      wallpaperPath: "C:\\Windows\\Web\\Wallpaper\\Windows\\img19.jpg",
      wallpaperStyle: "fill",
      isSlideshow: false,
      enableTransparency: true,
      colorPrevalence: false,
      cursorScheme: "Windows Default",
      soundScheme: "Windows Default",
      isActive: true,
    },
  ],
  customThemes: [],
  currentAppearance: {
    systemUsesLight: false,
    appsUseLight: false,
    accentColorHex: "#0078D4",
    colorPrevalence: false,
    enableTransparency: true,
    currentWallpaper: "",
    currentThemePath: "",
    taskbarCentered: true,
    onBattery: false,
    isFullscreenBusy: false,
  },
  lastSnapshot: null,
  scheduleConfig: {
    enabled: false,
    mode: "sunset_sunrise",
    latitude: 21.0285,
    longitude: 105.8542,
    locationLabel: "Ha Noi, VN",
    sunriseOffsetMin: 0,
    sunsetOffsetMin: 0,
    lightTimeHhmm: "06:30",
    darkTimeHhmm: "18:30",
    preferredLightThemeId: "",
    preferredDarkThemeId: "",
    pauseOnFullscreen: true,
    darkOnBatterySaver: false,
    pausedUntilEpochMs: 0,
    updatedAt: new Date().toISOString(),
  },
  solarComputation: {
    sunriseHhmm: "06:14",
    sunsetHhmm: "17:19",
    sunriseMinutes: 374,
    sunsetMinutes: 1039,
    targetPhase: "dark",
    nextTransitionHhmm: "06:14",
    nextTransitionInMinutes: 420,
  },
  appSettings: {
    schemaVersion: 1,
    startWithWindows: false,
    startMinimizedToTray: true,
    closeToTray: true,
    language: "VI",
    uiPalette: "default",
    appThemeMode: "dark",
    autoCheckUpdates: true,
    updateFeedUrl: DEFAULT_GITHUB_RELEASE_URL,
    uiSurfaceStyle: "solid",
    liquidGlassFrost: 52,
    antiFreezeGuard: true,
    updatedAt: new Date().toISOString(),
  },
  cursorSchemes: ["Windows Default", "Windows Black", "Windows Inverted"],
  soundSchemes: ["Windows Default", "No Sounds"],
  lastAutoEventMessage: "",
  activeGlassSafeMode: false,
  shellSettings: {
    glassShellEnabled: false,
    windowChromeHookEnabled: false,
    topMenubarEnabled: true,
    dockPosition: "bottom",
    dockIconSize: 48,
    dockMagnification: false,
    dockAutoHide: false,
    dockSmartHide: true,
    glassRefractionStrength: 60,
    chromeRoundedCorners: true,
    dialogThemingEnabled: true,
    gameModeAutoPause: true,
    updatedAt: new Date().toISOString(),
  },
  hookExclusions: [
    {
      id: "preset-browser-chrome",
      matchKind: "process_name",
      pattern: "chrome.exe",
      displayName: "Google Chrome",
      reason: "Keep Chrome native tab bar and GPU surface untouched",
      enabled: false,
      isPreset: true,
      presetGroup: "browsers",
      createdAt: new Date().toISOString(),
      updatedAt: new Date().toISOString(),
    },
  ],
  shellRuntimeStatus: {
    shellRunning: false,
    watchdogRunning: false,
    shellBinaryReady: false,
    hookDllsReady: false,
    activeHooksCount: 0,
    exclusionRulesActive: 0,
    hotkeyHint: "Ctrl+Alt+Shift+F11",
  },
};

type TauriCoreApi = {
  invoke: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
};

type TauriEventApi = {
  listen: <T>(event: string, handler: (evt: { payload: T }) => void) => Promise<() => void>;
};

function hasTauriInternals(): boolean {
  if (typeof window === "undefined") {
    return false;
  }
  const win = window as unknown as Record<string, unknown>;
  return typeof win.__TAURI_INTERNALS__ !== "undefined";
}

async function getCoreApi(): Promise<TauriCoreApi | null> {
  if (!hasTauriInternals()) {
    return null;
  }
  return await import("@tauri-apps/api/core");
}

async function getEventApi(): Promise<TauriEventApi | null> {
  if (!hasTauriInternals()) {
    return null;
  }
  return await import("@tauri-apps/api/event");
}

export class WinThemeBridge {
  isTauriRuntime(): boolean {
    return hasTauriInternals();
  }

  private async invokeCmd<T>(
    cmd: string,
    args?: Record<string, unknown>,
    fallback?: () => T
  ): Promise<T> {
    const core = await getCoreApi();
    if (!core) {
      if (fallback) {
        return fallback();
      }
      throw new Error("Tauri desktop runtime is not attached");
    }
    return await core.invoke<T>(cmd, args);
  }

  async subscribeStateUpdates(
    onUpdate: (snapshot: AppFullSnapshotDto) => void
  ): Promise<() => void> {
    const eventApi = await getEventApi();
    if (!eventApi) {
      return () => {};
    }
    return await eventApi.listen<AppFullSnapshotDto>(
      "wintheme://state-updated",
      (evt) => onUpdate(evt.payload)
    );
  }

  async getFullSnapshot(): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("get_full_snapshot", undefined, () => PREVIEW_SNAPSHOT);
  }

  async rescanSystemThemes(): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("rescan_system_themes", undefined, () => PREVIEW_SNAPSHOT);
  }

  async applyBuiltinTheme(
    themeId: string,
    method: "fast" | "native"
  ): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("apply_builtin_theme", { themeId, method }, () => PREVIEW_SNAPSHOT);
  }

  async switchQuickMode(mode: ThemeMode): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("switch_quick_mode", { mode }, () => ({
      ...PREVIEW_SNAPSHOT,
      currentAppearance: {
        ...PREVIEW_SNAPSHOT.currentAppearance,
        systemUsesLight: mode === "light",
        appsUseLight: mode === "light",
      },
    }));
  }

  async upsertCustomTheme(input: CustomThemeUpsertInput): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("upsert_custom_theme", { input }, () => PREVIEW_SNAPSHOT);
  }

  async deleteCustomThemes(ids: string[]): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("delete_custom_themes", { ids }, () => PREVIEW_SNAPSHOT);
  }

  async applyCustomTheme(
    id: string,
    phase: ThemeMode | null
  ): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("apply_custom_theme", { id, phase }, () => PREVIEW_SNAPSHOT);
  }

  async exportCustomThemeFile(
    id: string,
    targetDir?: string
  ): Promise<CustomThemeRecordDto> {
    return await this.invokeCmd("export_custom_theme_file", { id, targetDir });
  }

  async importThemeFile(filePath: string): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("import_theme_file", { filePath }, () => PREVIEW_SNAPSHOT);
  }

  async pickImageFile(): Promise<string | null> {
    return await this.invokeCmd("pick_image_file", undefined, () => null);
  }

  async pickThemeFile(): Promise<string | null> {
    return await this.invokeCmd("pick_theme_file", undefined, () => null);
  }

  async getWallpaperPreview(path: string): Promise<string | null> {
    return await this.invokeCmd("get_wallpaper_preview", { path }, () =>
      path.startsWith("/samples/") ? path : null
    );
  }

  async updateAutoSwitchConfig(
    config: AutoSwitchConfigDto
  ): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("update_auto_switch_config", { config }, () => PREVIEW_SNAPSHOT);
  }

  async pauseAutoSwitch(hours: number): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("pause_auto_switch", { hours }, () => PREVIEW_SNAPSHOT);
  }

  async evaluateAutoSwitchNow(): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("evaluate_auto_switch_now", undefined, () => PREVIEW_SNAPSHOT);
  }

  async updateAppSettings(settings: AppSettingsDto): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("update_app_settings", { settings }, () => ({
      ...PREVIEW_SNAPSHOT,
      appSettings: settings,
    }));
  }

  async captureSnapshotNow(reason: string): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("capture_snapshot_now", { reason }, () => PREVIEW_SNAPSHOT);
  }

  async rollbackLastSnapshot(): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("rollback_last_snapshot", undefined, () => PREVIEW_SNAPSHOT);
  }

  async checkAppUpdate(
    customUrl?: string,
    isManual = true
  ): Promise<UpdateCheckResultDto> {
    const resolvedUrl = (customUrl ?? "").trim() || DEFAULT_GITHUB_RELEASE_URL;
    return await this.invokeCmd(
      "check_app_update",
      { customUrl: customUrl?.trim() || null, isManual },
      () => ({
        currentVersion: PREVIEW_SNAPSHOT.appVersion,
        latestVersion: PREVIEW_SNAPSHOT.appVersion,
        releaseName: `WinTheme v${PREVIEW_SNAPSHOT.appVersion}`,
        releaseNotes: "",
        publishedAt: "",
        downloadUrl: "",
        assetFileName: "",
        installerKind: "none",
        hasUpdate: false,
        isManualCheck: isManual,
        feedUrl: resolvedUrl,
        checkedAt: new Date().toISOString(),
        statusMessage: "Preview mode",
      })
    );
  }

  async installAppUpdate(
    downloadUrl: string,
    assetFileName: string,
    latestVersion: string
  ): Promise<string> {
    return await this.invokeCmd("install_app_update", {
      downloadUrl,
      assetFileName,
      latestVersion,
    });
  }

  async subscribeUpdateEvents(handlers: {
    onUpdateAvailable: (result: UpdateCheckResultDto) => void;
    onUpdateCheckResult: (result: UpdateCheckResultDto) => void;
    onUpdateCheckError: (message: string) => void;
  }): Promise<() => void> {
    const eventApi = await getEventApi();
    if (!eventApi) {
      return () => {};
    }
    const un1 = await eventApi.listen<UpdateCheckResultDto>(
      "wintheme://update-available",
      (evt) => handlers.onUpdateAvailable(evt.payload)
    );
    const un2 = await eventApi.listen<UpdateCheckResultDto>(
      "wintheme://update-check-result",
      (evt) => handlers.onUpdateCheckResult(evt.payload)
    );
    const un3 = await eventApi.listen<string>(
      "wintheme://update-check-error",
      (evt) => handlers.onUpdateCheckError(evt.payload)
    );
    return () => {
      un1();
      un2();
      un3();
    };
  }

  async windowAction(
    action: "minimize" | "hide_to_tray" | "toggle_fullscreen" | "close" | "start_drag"
  ): Promise<boolean> {
    return await this.invokeCmd("window_control_action", { action }, () => false);
  }

  async updateShellSettings(settings: ShellSettingsDto): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("update_shell_settings", { settings }, () => ({
      ...PREVIEW_SNAPSHOT,
      shellSettings: settings,
    }));
  }

  async upsertHookExclusion(input: HookExclusionUpsertInput): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("upsert_hook_exclusion", { input }, () => PREVIEW_SNAPSHOT);
  }

  async toggleHookExclusion(id: string, enabled: boolean): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("toggle_hook_exclusion", { id, enabled }, () => PREVIEW_SNAPSHOT);
  }

  async deleteHookExclusion(id: string): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("delete_hook_exclusion", { id }, () => PREVIEW_SNAPSHOT);
  }

  async listRunningHookCandidates(): Promise<RunningAppCandidateDto[]> {
    return await this.invokeCmd("list_running_hook_candidates", undefined, () => []);
  }

  async pickExecutableFile(): Promise<string | null> {
    return await this.invokeCmd("pick_executable_file", undefined, () => null);
  }

  async emergencyRestoreShell(): Promise<AppFullSnapshotDto> {
    return await this.invokeCmd("emergency_restore_shell", undefined, () => PREVIEW_SNAPSHOT);
  }
}

export const winThemeBridge = new WinThemeBridge();
