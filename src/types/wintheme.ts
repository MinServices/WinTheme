export type ThemeMode = "light" | "dark";
export type BuiltinThemeCategory = "system" | "ease_of_access" | "user_installed";
export type WallpaperFitStyle = "fill" | "fit" | "stretch" | "tile" | "center" | "span";
export type AutoSwitchMode = "off" | "sunset_sunrise" | "custom_time";
export type UiPaletteId = "default" | "ocean" | "emerald" | "amber" | "violet";
export type UiSurfaceStyle = "solid" | "liquid_glass" | "mica";
export type WindowsGlassPreset = "standard" | "liquid_glass_full";
export type DockPosition = "bottom" | "left" | "right";
export type ExclusionMatchKind =
  | "process_name"
  | "exact_path"
  | "folder_prefix"
  | "window_class";
export type RunningAppProtection =
  | "eligible"
  | "excluded_by_user"
  | "protected_core_or_game"
  | "protected_admin";
export type WinThemeNavTab = "overview" | "system-themes" | "custom-themes" | "auto-switch" | "settings";

export interface WindowsBuiltinThemeDto {
  id: string;
  name: string;
  filePath: string;
  category: BuiltinThemeCategory;
  systemMode: ThemeMode;
  appMode: ThemeMode;
  accentColorHex: string;
  wallpaperPath: string;
  wallpaperStyle?: WallpaperFitStyle;
  isSlideshow: boolean;
  enableTransparency: boolean;
  colorPrevalence: boolean;
  cursorScheme: string;
  soundScheme: string;
  isActive: boolean;
}

export interface CustomThemeRecordDto {
  id: string;
  name: string;
  description: string;
  systemMode: ThemeMode;
  appMode: ThemeMode;
  accentColorHex: string;
  enableTransparency: boolean;
  colorPrevalence: boolean;
  dayWallpaperPath: string;
  nightWallpaperPath: string;
  wallpaperStyle: WallpaperFitStyle;
  cursorScheme: string;
  soundScheme: string;
  tags: string[];
  exportedThemePath: string;
  glassSurfaceStyle?: UiSurfaceStyle | null;
  glassFrost?: number | null;
  uiPalette?: UiPaletteId | null;
  windowsStylePreset?: WindowsGlassPreset;
  createdAt: string;
  updatedAt: string;
}

export interface CustomThemeUpsertInput {
  id?: string;
  name: string;
  description: string;
  systemMode: ThemeMode;
  appMode: ThemeMode;
  accentColorHex: string;
  enableTransparency: boolean;
  colorPrevalence: boolean;
  dayWallpaperPath: string;
  nightWallpaperPath: string;
  wallpaperStyle: WallpaperFitStyle;
  cursorScheme: string;
  soundScheme: string;
  tags: string[];
  glassSurfaceStyle?: UiSurfaceStyle | null;
  glassFrost?: number | null;
  uiPalette?: UiPaletteId | null;
  windowsStylePreset?: WindowsGlassPreset;
}

export interface LiveSystemAppearanceDto {
  systemUsesLight: boolean;
  appsUseLight: boolean;
  accentColorHex: string;
  colorPrevalence: boolean;
  enableTransparency: boolean;
  currentWallpaper: string;
  currentThemePath: string;
  taskbarCentered?: boolean;
  onBattery: boolean;
  isFullscreenBusy: boolean;
}

export interface AppearanceSnapshotDto {
  snapshotId: string;
  createdAt: string;
  reason: string;
  appearance: LiveSystemAppearanceDto;
}

export interface AutoSwitchConfigDto {
  enabled: boolean;
  mode: AutoSwitchMode;
  latitude: number;
  longitude: number;
  locationLabel: string;
  sunriseOffsetMin: number;
  sunsetOffsetMin: number;
  lightTimeHhmm: string;
  darkTimeHhmm: string;
  preferredLightThemeId: string;
  preferredDarkThemeId: string;
  pauseOnFullscreen: boolean;
  darkOnBatterySaver: boolean;
  pausedUntilEpochMs: number;
  updatedAt: string;
}

export interface SolarScheduleComputationDto {
  sunriseHhmm: string;
  sunsetHhmm: string;
  sunriseMinutes: number;
  sunsetMinutes: number;
  targetPhase: ThemeMode;
  nextTransitionHhmm: string;
  nextTransitionInMinutes: number;
}

export interface AppSettingsDto {
  schemaVersion: number;
  startWithWindows: boolean;
  startMinimizedToTray: boolean;
  closeToTray: boolean;
  language: "EN" | "VI";
  uiPalette: UiPaletteId;
  appThemeMode: ThemeMode;
  autoCheckUpdates: boolean;
  updateFeedUrl: string;
  uiSurfaceStyle: UiSurfaceStyle;
  liquidGlassFrost: number;
  antiFreezeGuard: boolean;
  updatedAt: string;
}

export interface UpdateCheckResultDto {
  currentVersion: string;
  latestVersion: string;
  releaseName: string;
  releaseNotes: string;
  publishedAt: string;
  downloadUrl: string;
  assetFileName: string;
  installerKind: "msi" | "exe" | "none" | string;
  hasUpdate: boolean;
  isManualCheck: boolean;
  feedUrl: string;
  checkedAt: string;
  statusMessage: string;
}

export interface AppFullSnapshotDto {
  appVersion: string;
  isWindows: boolean;
  systemThemes: WindowsBuiltinThemeDto[];
  customThemes: CustomThemeRecordDto[];
  currentAppearance: LiveSystemAppearanceDto;
  lastSnapshot: AppearanceSnapshotDto | null;
  scheduleConfig: AutoSwitchConfigDto;
  solarComputation: SolarScheduleComputationDto;
  appSettings: AppSettingsDto;
  cursorSchemes: string[];
  soundSchemes: string[];
  lastAutoEventMessage: string;
  activeGlassSafeMode?: boolean;
  shellSettings?: ShellSettingsDto;
  hookExclusions?: HookExclusionRuleDto[];
  shellRuntimeStatus?: ShellRuntimeStatusDto;
}

export interface ShellSettingsDto {
  glassShellEnabled: boolean;
  windowChromeHookEnabled: boolean;
  topMenubarEnabled: boolean;
  dockPosition: DockPosition;
  dockIconSize: number;
  dockMagnification: boolean;
  dockAutoHide: boolean;
  dockSmartHide: boolean;
  glassRefractionStrength: number;
  chromeRoundedCorners: boolean;
  dialogThemingEnabled: boolean;
  gameModeAutoPause: boolean;
  updatedAt: string;
}

export interface HookExclusionRuleDto {
  id: string;
  matchKind: ExclusionMatchKind;
  pattern: string;
  displayName: string;
  reason: string;
  enabled: boolean;
  isPreset: boolean;
  presetGroup: string;
  createdAt: string;
  updatedAt: string;
}

export interface HookExclusionUpsertInput {
  id?: string | null;
  matchKind: ExclusionMatchKind;
  pattern: string;
  displayName: string;
  reason: string;
  enabled: boolean;
}

export interface RunningAppCandidateDto {
  pid: number;
  exeName: string;
  exePath: string;
  windowClass: string;
  windowTitle: string;
  protection: RunningAppProtection;
  matchedRuleId?: string | null;
}

export interface ShellRuntimeStatusDto {
  shellRunning: boolean;
  watchdogRunning: boolean;
  shellBinaryReady: boolean;
  hookDllsReady: boolean;
  activeHooksCount: number;
  exclusionRulesActive: number;
  hotkeyHint: string;
}
