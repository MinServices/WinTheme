export type ThemeMode = "light" | "dark";
export type BuiltinThemeCategory = "system" | "ease_of_access" | "user_installed";
export type WallpaperFitStyle = "fill" | "fit" | "stretch" | "tile" | "center" | "span";
export type AutoSwitchMode = "off" | "sunset_sunrise" | "custom_time";
export type UiPaletteId = "default" | "ocean" | "emerald" | "amber" | "violet";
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
}

export interface LiveSystemAppearanceDto {
  systemUsesLight: boolean;
  appsUseLight: boolean;
  accentColorHex: string;
  colorPrevalence: boolean;
  enableTransparency: boolean;
  currentWallpaper: string;
  currentThemePath: string;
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
}
