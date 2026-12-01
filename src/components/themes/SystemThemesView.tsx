"use client";

import React, { useMemo, useState } from "react";
import { Icon } from "@iconify/react";
import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  ComboBox,
  Input,
} from "@min98/ui";
import { toast } from "sonner";
import { AppTooltip } from "@/components/layout/AppTooltip";
import { WallpaperPreviewThumb } from "@/components/themes/WallpaperPreviewThumb";
import { useWinTheme } from "@/lib/WinThemeProvider";
import { useWinThemeStore } from "@/stores/useWinThemeStore";
import { CustomThemeUpsertInput, WindowsBuiltinThemeDto } from "@/types/wintheme";
import { parseError } from "@/utils/systemUtil";

type SystemThemeFilter = "all" | "light" | "dark" | "contrast";
type SystemThemeSort = "active_first" | "name_asc" | "name_desc" | "category" | "mode";

const CATEGORY_ORDER: Record<WindowsBuiltinThemeDto["category"], number> = {
  system: 0,
  user_installed: 1,
  ease_of_access: 2,
};

function sortSystemThemes(
  items: WindowsBuiltinThemeDto[],
  sortBy: SystemThemeSort,
  locale: "VI" | "EN"
): WindowsBuiltinThemeDto[] {
  const collator = locale === "VI" ? "vi" : "en";
  return [...items].sort((a, b) => {
    if (sortBy === "active_first" && a.isActive !== b.isActive) {
      return a.isActive ? -1 : 1;
    }
    if (sortBy === "name_desc") {
      return b.name.localeCompare(a.name, collator);
    }
    if (sortBy === "category") {
      const catDiff = CATEGORY_ORDER[a.category] - CATEGORY_ORDER[b.category];
      if (catDiff !== 0) return catDiff;
    }
    if (sortBy === "mode" && a.systemMode !== b.systemMode) {
      return a.systemMode === "light" ? -1 : 1;
    }
    return a.name.localeCompare(b.name, collator);
  });
}

export const SystemThemesView: React.FC = () => {
  const { locale, t } = useWinTheme();
  const snapshot = useWinThemeStore((s) => s.snapshot);
  const busy = useWinThemeStore((s) => s.busy);
  const rescanSystemThemes = useWinThemeStore((s) => s.rescanSystemThemes);
  const applyBuiltinTheme = useWinThemeStore((s) => s.applyBuiltinTheme);
  const upsertCustomTheme = useWinThemeStore((s) => s.upsertCustomTheme);
  const setActiveTab = useWinThemeStore((s) => s.setActiveTab);

  const [filter, setFilter] = useState<SystemThemeFilter>("all");
  const [sortBy, setSortBy] = useState<SystemThemeSort>("name_asc");
  const [search, setSearch] = useState("");

  const themes = snapshot?.systemThemes ?? [];

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    const matching = themes.filter((item) => {
      if (filter === "light" && item.systemMode !== "light") return false;
      if (filter === "dark" && item.systemMode !== "dark") return false;
      if (filter === "contrast" && item.category !== "ease_of_access") return false;
      if (!q) return true;
      return (
        item.name.toLowerCase().includes(q) ||
        item.filePath.toLowerCase().includes(q) ||
        item.accentColorHex.toLowerCase().includes(q)
      );
    });
    return sortSystemThemes(matching, sortBy, locale);
  }, [themes, filter, sortBy, search, locale]);

  const handleApply = async (
    theme: WindowsBuiltinThemeDto,
    method: "fast" | "native"
  ) => {
    try {
      await applyBuiltinTheme(theme.id, method);
      toast.success(t("message.themeApplied", { name: theme.name }));
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleCloneToCustom = async (theme: WindowsBuiltinThemeDto) => {
    const input: CustomThemeUpsertInput = {
      name: `${theme.name} Copy`,
      description: theme.filePath,
      systemMode: theme.systemMode,
      appMode: theme.appMode,
      accentColorHex: theme.accentColorHex,
      enableTransparency: theme.enableTransparency,
      colorPrevalence: theme.colorPrevalence,
      dayWallpaperPath: theme.wallpaperPath,
      nightWallpaperPath: theme.wallpaperPath,
      wallpaperStyle: theme.wallpaperStyle ?? "fill",
      cursorScheme: theme.cursorScheme,
      soundScheme: theme.soundScheme,
      tags: [theme.systemMode, theme.category],
    };
    try {
      await upsertCustomTheme(input);
      toast.success(t("message.customSaved", { name: input.name }));
      setActiveTab("custom-themes");
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const categoryLabel = (cat: WindowsBuiltinThemeDto["category"]): string => {
    if (cat === "ease_of_access") return t("systemThemes.catEaseOfAccess");
    if (cat === "user_installed") return t("systemThemes.catUserInstalled");
    return t("systemThemes.catSystem");
  };

  const filterButtons: Array<{ id: SystemThemeFilter; label: string }> = [
    { id: "all", label: t("systemThemes.filterAll") },
    { id: "light", label: t("systemThemes.filterLight") },
    { id: "dark", label: t("systemThemes.filterDark") },
    { id: "contrast", label: t("systemThemes.filterContrast") },
  ];

  const sortOptions: Array<{ value: SystemThemeSort; label: string }> = [
    { value: "active_first", label: t("systemThemes.sortActiveFirst") },
    { value: "name_asc", label: t("systemThemes.sortNameAsc") },
    { value: "name_desc", label: t("systemThemes.sortNameDesc") },
    { value: "category", label: t("systemThemes.sortCategory") },
    { value: "mode", label: t("systemThemes.sortMode") },
  ];

  return (
    <div className="mx-auto flex w-full max-w-5xl flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-xl font-bold tracking-tight text-foreground">
          {t("systemThemes.title")}
        </h1>

        <Button
          type="button"
          variant="outline"
          size="sm"
          disabled={busy}
          tooltip={t("tooltip.rescanSystemThemes")}
          onClick={() => void rescanSystemThemes()}
          className="gap-1.5 rounded-xl text-xs"
        >
          <Icon icon="lucide:refresh-cw" className="size-3.5" />
          <span>{t("systemThemes.rescanBtn")}</span>
        </Button>
      </div>

      <div className="flex flex-col gap-2.5 lg:flex-row lg:items-center lg:justify-between">
        <div className="flex flex-wrap items-center gap-1.5">
          {filterButtons.map((btn) => (
            <Button
              key={btn.id}
              type="button"
              size="xs"
              variant={filter === btn.id ? "default" : "outline"}
              tooltip={t("tooltip.filterByMode", { label: btn.label })}
              onClick={() => setFilter(btn.id)}
              className="rounded-lg px-3 text-xs"
            >
              {btn.label}
            </Button>
          ))}
        </div>

        <div className="flex flex-col gap-2 sm:flex-row sm:items-center">
          <AppTooltip content={t("tooltip.sortThemes")}>
            <div className="w-full sm:w-52">
              <ComboBox
                options={sortOptions}
                value={sortBy}
                onChange={(val) => val && setSortBy(val as SystemThemeSort)}
                allowDeselect={false}
                className="h-9 w-full rounded-xl text-xs"
              />
            </div>
          </AppTooltip>

          <div className="relative w-full sm:w-64">
            <Icon
              icon="lucide:search"
              className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground"
            />
            <Input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder={t("systemThemes.searchPlaceholder")}
              aria-label={t("systemThemes.searchPlaceholder")}
              className="h-9 rounded-xl pl-8 text-xs"
            />
          </div>
        </div>
      </div>

      {filtered.length === 0 ? (
        <Card className="border-border/80 bg-card/85">
          <CardContent className="flex flex-col items-center justify-center py-12 text-center">
            <Icon icon="lucide:monitor" className="size-8 text-muted-foreground" />
            <div className="mt-3 text-sm font-semibold text-foreground">
              {t("systemThemes.emptyTitle")}
            </div>
            <p className="mt-1 text-xs text-muted-foreground">
              {t("systemThemes.emptyDesc")}
            </p>
          </CardContent>
        </Card>
      ) : (
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
          {filtered.map((item) => (
            <Card
              key={item.id}
              className={`overflow-hidden border transition-colors ${
                item.isActive
                  ? "border-primary/60 bg-primary/[0.05]"
                  : "border-border/80 bg-card/90"
              }`}
            >
              <WallpaperPreviewThumb
                themeName={item.name}
                wallpaperPath={item.wallpaperPath}
                accentColorHex={item.accentColorHex}
                mode={item.systemMode}
                fitStyle={item.wallpaperStyle ?? "fill"}
                isSlideshow={item.isSlideshow}
                heightClass="h-40"
              >
                <div className="pointer-events-none absolute inset-x-2.5 top-2.5 flex items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-1.5">
                    {item.isActive && (
                      <Badge variant="success" className="px-2 py-0.5 text-[10px] shadow-sm">
                        {t("systemThemes.activeBadge")}
                      </Badge>
                    )}
                    {item.isSlideshow && (
                      <Badge
                        variant="secondary"
                        className="border-white/25 bg-slate-950/60 px-2 py-0.5 text-[10px] text-white backdrop-blur-md"
                      >
                        {t("systemThemes.slideshowBadge")}
                      </Badge>
                    )}
                  </div>
                  <Badge
                    variant="outline"
                    className="border-white/25 bg-slate-950/60 px-2 py-0.5 text-[10px] text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.28)] backdrop-blur-md"
                  >
                    {categoryLabel(item.category)}
                  </Badge>
                </div>
              </WallpaperPreviewThumb>

              <CardHeader className="pb-2.5 pt-3.5">
                <div className="min-w-0">
                  <CardTitle className="truncate text-sm font-bold">
                    {item.name}
                  </CardTitle>
                  <CardDescription
                    className="mt-1 truncate font-mono text-[11px]"
                    title={item.filePath}
                  >
                    {item.filePath}
                  </CardDescription>
                </div>
              </CardHeader>

              <CardContent className="space-y-3">
                <div className="flex flex-wrap items-center gap-2 text-[11px]">
                  <Badge variant="secondary" className="gap-1 px-2 py-0.5">
                    <Icon
                      icon={item.systemMode === "light" ? "lucide:sun" : "lucide:moon"}
                      className="size-3"
                    />
                    <span>
                      {item.systemMode === "light"
                        ? t("app.modeLight")
                        : t("app.modeDark")}
                    </span>
                  </Badge>

                  <span className="inline-flex items-center gap-1.5 rounded-md border border-border/70 bg-background/70 px-2 py-0.5 font-mono text-[11px]">
                    <span
                      className="size-2.5 rounded-full border border-border"
                      style={{ backgroundColor: item.accentColorHex }}
                    />
                    <span>{item.accentColorHex}</span>
                  </span>

                  <Badge variant="outline" className="px-2 py-0.5 text-[10px]">
                    {item.enableTransparency
                      ? t("systemThemes.transparencyOn")
                      : t("systemThemes.transparencyOff")}
                  </Badge>
                </div>

                <div className="flex flex-wrap items-center gap-2 pt-1">
                  <Button
                    type="button"
                    size="xs"
                    variant="default"
                    disabled={busy}
                    tooltip={t("tooltip.applySystemTheme", { name: item.name })}
                    onClick={() =>
                      void handleApply(
                        item,
                        item.category === "ease_of_access" ? "native" : "fast"
                      )
                    }
                    className="gap-1.5 rounded-lg px-3.5 text-xs"
                  >
                    <Icon icon="lucide:check" className="size-3.5" />
                    <span>{t("systemThemes.applyBtn")}</span>
                  </Button>

                  <Button
                    type="button"
                    size="xs"
                    variant="ghost"
                    disabled={busy}
                    tooltip={t("tooltip.cloneToCustom", { name: item.name })}
                    onClick={() => void handleCloneToCustom(item)}
                    className="ml-auto gap-1.5 rounded-lg text-xs"
                  >
                    <Icon icon="lucide:copy" className="size-3.5" />
                    <span>{t("systemThemes.cloneBtn")}</span>
                  </Button>
                </div>
              </CardContent>
            </Card>
          ))}
        </div>
      )}
    </div>
  );
};
