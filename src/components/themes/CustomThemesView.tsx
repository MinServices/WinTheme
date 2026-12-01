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
  ConfirmModal,
  Input,
} from "@min98/ui";
import { toast } from "sonner";
import { AppTooltip } from "@/components/layout/AppTooltip";
import { CustomThemeEditorModal } from "@/components/themes/CustomThemeEditorModal";
import {
  WallpaperPreviewThumb,
  detectWallpaperMediaType,
} from "@/components/themes/WallpaperPreviewThumb";
import { useWinTheme } from "@/lib/WinThemeProvider";
import { winThemeBridge } from "@/lib/tauriBridge";
import { useWinThemeStore } from "@/stores/useWinThemeStore";
import {
  CustomThemeRecordDto,
  CustomThemeUpsertInput,
  ThemeMode,
  WallpaperFitStyle,
} from "@/types/wintheme";
import { formatTime, parseError } from "@/utils/systemUtil";

type CustomThemeFilter = "all" | "light" | "dark" | "glass_full";
type CustomMediaFilter = "all" | "image" | "gif" | "video";
type CustomThemeSort =
  | "updated_desc"
  | "updated_asc"
  | "created_desc"
  | "name_asc"
  | "name_desc"
  | "media_type"
  | "mode";

const MEDIA_ORDER: Record<"image" | "gif" | "video", number> = {
  image: 0,
  gif: 1,
  video: 2,
};

function classifyThemeMedia(item: CustomThemeRecordDto): "image" | "gif" | "video" {
  const dayType = detectWallpaperMediaType(item.dayWallpaperPath);
  const nightType = detectWallpaperMediaType(item.nightWallpaperPath);
  if (dayType === "video" || nightType === "video") return "video";
  if (dayType === "gif" || nightType === "gif") return "gif";
  return "image";
}

function sortCustomThemes(
  items: CustomThemeRecordDto[],
  sortBy: CustomThemeSort,
  locale: "VI" | "EN"
): CustomThemeRecordDto[] {
  const collator = locale === "VI" ? "vi" : "en";
  return [...items].sort((a, b) => {
    if (sortBy === "updated_desc") return b.updatedAt.localeCompare(a.updatedAt);
    if (sortBy === "updated_asc") return a.updatedAt.localeCompare(b.updatedAt);
    if (sortBy === "created_desc") return b.createdAt.localeCompare(a.createdAt);
    if (sortBy === "name_desc") return b.name.localeCompare(a.name, collator);
    if (sortBy === "media_type") {
      const diff =
        MEDIA_ORDER[classifyThemeMedia(a)] - MEDIA_ORDER[classifyThemeMedia(b)];
      if (diff !== 0) return diff;
    }
    if (sortBy === "mode" && a.systemMode !== b.systemMode) {
      return a.systemMode === "light" ? -1 : 1;
    }
    return a.name.localeCompare(b.name, collator);
  });
}

function resolveFitLabel(
  style: WallpaperFitStyle,
  t: (key: string) => string
): string {
  const map: Record<WallpaperFitStyle, string> = {
    fit: t("editor.styleFit"),
    fill: t("editor.styleFill"),
    stretch: t("editor.styleStretch"),
    tile: t("editor.styleTile"),
    center: t("editor.styleCenter"),
    span: t("editor.styleSpan"),
  };
  return map[style] ?? style;
}

export const CustomThemesView: React.FC = () => {
  const { locale, t } = useWinTheme();
  const snapshot = useWinThemeStore((s) => s.snapshot);
  const busy = useWinThemeStore((s) => s.busy);
  const upsertCustomTheme = useWinThemeStore((s) => s.upsertCustomTheme);
  const deleteCustomThemes = useWinThemeStore((s) => s.deleteCustomThemes);
  const applyCustomTheme = useWinThemeStore((s) => s.applyCustomTheme);
  const exportCustomThemeFile = useWinThemeStore((s) => s.exportCustomThemeFile);
  const importThemeFile = useWinThemeStore((s) => s.importThemeFile);

  const [filter, setFilter] = useState<CustomThemeFilter>("all");
  const [mediaFilter, setMediaFilter] = useState<CustomMediaFilter>("all");
  const [sortBy, setSortBy] = useState<CustomThemeSort>("updated_desc");
  const [search, setSearch] = useState("");
  const [editorOpen, setEditorOpen] = useState(false);
  const [editingTheme, setEditingTheme] = useState<CustomThemeRecordDto | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<{
    ids: string[];
    title: string;
    description: string;
  } | null>(null);

  const customThemes = snapshot?.customThemes ?? [];

  const filteredThemes = useMemo(() => {
    const q = search.trim().toLowerCase();
    const matching = customThemes.filter((item) => {
      if (filter === "light" && item.systemMode !== "light") return false;
      if (filter === "dark" && item.systemMode !== "dark") return false;
      if (
        filter === "glass_full" &&
        item.windowsStylePreset !== "liquid_glass_full" &&
        !item.glassSurfaceStyle
      ) {
        return false;
      }
      if (mediaFilter !== "all" && classifyThemeMedia(item) !== mediaFilter) {
        return false;
      }
      if (!q) return true;
      return (
        item.name.toLowerCase().includes(q) ||
        item.description.toLowerCase().includes(q) ||
        item.accentColorHex.toLowerCase().includes(q) ||
        item.tags.some((tag) => tag.toLowerCase().includes(q))
      );
    });
    return sortCustomThemes(matching, sortBy, locale);
  }, [customThemes, filter, mediaFilter, sortBy, search, locale]);

  const handleApplyPhase = async (item: CustomThemeRecordDto, phase: ThemeMode) => {
    try {
      await applyCustomTheme(item.id, phase);
      toast.success(
        item.windowsStylePreset === "liquid_glass_full"
          ? t("message.themeAppliedFullGlass", { name: item.name })
          : t("message.themeApplied", { name: item.name })
      );
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleExportOne = async (item: CustomThemeRecordDto) => {
    try {
      const exportedPath = await exportCustomThemeFile(item.id);
      toast.success(t("message.exportedTheme", { path: exportedPath }));
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleImportTheme = async () => {
    try {
      const picked = await winThemeBridge.pickThemeFile();
      if (!picked) return;
      await importThemeFile(picked);
      toast.success(t("message.importedTheme"));
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleSaveEditor = async (input: CustomThemeUpsertInput) => {
    try {
      await upsertCustomTheme(input);
      setEditorOpen(false);
      setEditingTheme(null);
      toast.success(t("message.customSaved", { name: input.name }));
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleConfirmDelete = async () => {
    if (!confirmDelete) return;
    try {
      await deleteCustomThemes(confirmDelete.ids);
      toast.success(
        confirmDelete.ids.length > 1
          ? t("message.bulkDeleted", { count: confirmDelete.ids.length })
          : t("message.customDeleted")
      );
      setConfirmDelete(null);
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const filterButtons: Array<{ id: CustomThemeFilter; label: string }> = [
    { id: "all", label: t("systemThemes.filterAll") },
    { id: "glass_full", label: t("customThemes.filterGlassFull") },
    { id: "light", label: t("systemThemes.filterLight") },
    { id: "dark", label: t("systemThemes.filterDark") },
  ];

  const mediaButtons: Array<{ id: CustomMediaFilter; label: string }> = [
    { id: "all", label: t("customThemes.mediaAll") },
    { id: "image", label: t("customThemes.mediaImage") },
    { id: "gif", label: t("customThemes.mediaGif") },
    { id: "video", label: t("customThemes.mediaVideo") },
  ];

  const sortOptions: Array<{ value: CustomThemeSort; label: string }> = [
    { value: "updated_desc", label: t("customThemes.sortUpdatedDesc") },
    { value: "updated_asc", label: t("customThemes.sortUpdatedAsc") },
    { value: "created_desc", label: t("customThemes.sortCreatedDesc") },
    { value: "name_asc", label: t("customThemes.sortNameAsc") },
    { value: "name_desc", label: t("customThemes.sortNameDesc") },
    { value: "media_type", label: t("customThemes.sortMediaType") },
    { value: "mode", label: t("customThemes.sortMode") },
  ];

  return (
    <div className="mx-auto flex w-full max-w-5xl flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <h1 className="text-xl font-bold tracking-tight text-foreground">
            {t("customThemes.title")}
          </h1>
          <Badge variant="outline" className="font-mono text-[11px]">
            {filteredThemes.length}
          </Badge>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Button
            type="button"
            variant="outline"
            size="sm"
            disabled={busy}
            tooltip={t("tooltip.importThemeFile")}
            onClick={() => void handleImportTheme()}
            className="gap-1.5 rounded-xl text-xs"
          >
            <Icon icon="lucide:upload" className="size-3.5" />
            <span>{t("customThemes.importBtn")}</span>
          </Button>
          <Button
            type="button"
            variant="default"
            size="sm"
            disabled={busy}
            tooltip={t("tooltip.createCustomTheme")}
            onClick={() => {
              setEditingTheme(null);
              setEditorOpen(true);
            }}
            className="gap-1.5 rounded-xl text-xs"
          >
            <Icon icon="lucide:plus" className="size-3.5" />
            <span>{t("customThemes.createBtn")}</span>
          </Button>
        </div>
      </div>

      <div className="flex flex-col gap-2.5">
        <div className="flex flex-col gap-2 lg:flex-row lg:items-center lg:justify-between">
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

            <div className="mx-1 hidden h-4 w-px bg-border/80 sm:block" />

            {mediaButtons.map((btn) => (
              <Button
                key={btn.id}
                type="button"
                size="xs"
                variant={mediaFilter === btn.id ? "secondary" : "ghost"}
                tooltip={t("tooltip.filterByMedia", { label: btn.label })}
                onClick={() => setMediaFilter(btn.id)}
                className="rounded-lg px-2.5 text-xs"
              >
                {btn.label}
              </Button>
            ))}
          </div>

          <div className="flex flex-col gap-2 sm:flex-row sm:items-center">
            <AppTooltip content={t("tooltip.sortThemes")}>
              <div className="w-full sm:w-56">
                <ComboBox
                  options={sortOptions}
                  value={sortBy}
                  onChange={(val) => val && setSortBy(val as CustomThemeSort)}
                  allowDeselect={false}
                  className="h-9 w-full rounded-xl text-xs"
                />
              </div>
            </AppTooltip>

            <div className="relative w-full sm:w-60">
              <Icon
                icon="lucide:search"
                className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground"
              />
              <Input
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder={t("customThemes.searchPlaceholder")}
                aria-label={t("customThemes.searchPlaceholder")}
                className="h-9 rounded-xl pl-8 text-xs"
              />
            </div>
          </div>
        </div>
      </div>

      {filteredThemes.length === 0 ? (
        <Card className="border-border/80 bg-card/85">
          <CardContent className="flex flex-col items-center justify-center py-12 text-center">
            <Icon icon="lucide:palette" className="size-8 text-muted-foreground" />
            <div className="mt-3 text-sm font-semibold text-foreground">
              {t("customThemes.emptyTitle")}
            </div>
            <p className="mt-1 max-w-md text-xs text-muted-foreground">
              {t("customThemes.emptyDesc")}
            </p>
            <div className="mt-4 flex flex-wrap items-center justify-center gap-2">
              <Button
                type="button"
                size="sm"
                variant="outline"
                disabled={busy}
                tooltip={t("tooltip.importThemeFile")}
                onClick={() => void handleImportTheme()}
                className="gap-1.5 rounded-xl text-xs"
              >
                <Icon icon="lucide:upload" className="size-3.5" />
                <span>{t("customThemes.importBtn")}</span>
              </Button>
              <Button
                type="button"
                size="sm"
                variant="default"
                disabled={busy}
                tooltip={t("tooltip.createCustomTheme")}
                onClick={() => {
                  setEditingTheme(null);
                  setEditorOpen(true);
                }}
                className="gap-1.5 rounded-xl text-xs"
              >
                <Icon icon="lucide:plus" className="size-3.5" />
                <span>{t("customThemes.createBtn")}</span>
              </Button>
            </div>
          </CardContent>
        </Card>
      ) : (
        <div className="grid grid-cols-1 gap-4 md:grid-cols-2 lg:grid-cols-3">
          {filteredThemes.map((item) => (
            <Card
              key={item.id}
              className="flex flex-col overflow-hidden border-border/80 bg-card/90 transition-colors hover:border-primary/45"
            >
              <WallpaperPreviewThumb
                themeName={item.name}
                wallpaperPath={item.dayWallpaperPath || item.nightWallpaperPath}
                nightWallpaperPath={
                  item.dayWallpaperPath && item.nightWallpaperPath
                    ? item.nightWallpaperPath
                    : undefined
                }
                accentColorHex={item.accentColorHex}
                mode={item.systemMode}
                fitStyle={item.wallpaperStyle}
                heightClass="h-36"
              >
                {(item.windowsStylePreset === "liquid_glass_full" ||
                  item.glassSurfaceStyle) && (
                  <div className="pointer-events-none absolute inset-x-2.5 bottom-7 flex justify-start">
                    <span className="inline-flex items-center gap-1 rounded-full border border-white/30 bg-slate-950/60 px-2.5 py-0.5 text-[10px] font-semibold text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.32)] backdrop-blur-md">
                      <Icon icon="lucide:sparkles" className="size-2.5 text-sky-300" />
                      <span>
                        {item.windowsStylePreset === "liquid_glass_full"
                          ? t("customThemes.fullGlassBadge")
                          : t("app.surfaceLiquidGlassShort")}
                        {typeof item.glassFrost === "number"
                          ? ` · ${item.glassFrost}%`
                          : ""}
                      </span>
                    </span>
                  </div>
                )}
              </WallpaperPreviewThumb>

              <CardHeader className="pb-2.5 pt-3.5">
                <CardTitle className="truncate text-sm font-bold" title={item.name}>
                  {item.name}
                </CardTitle>
                {item.description ? (
                  <CardDescription
                    className="line-clamp-1 text-[11px]"
                    title={item.description}
                  >
                    {item.description}
                  </CardDescription>
                ) : null}
              </CardHeader>

              <CardContent className="mt-auto flex flex-1 flex-col justify-between gap-3">
                <div className="space-y-2.5">
                  <div className="flex flex-wrap items-center gap-1.5 text-[11px]">
                    <Badge variant="outline" className="gap-1 px-2 py-0.5 text-[10px]">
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

                    <Badge variant="secondary" className="px-2 py-0.5 text-[10px]">
                      {resolveFitLabel(item.wallpaperStyle, t)}
                    </Badge>

                    <span className="inline-flex items-center gap-1.5 rounded-md border border-border/70 bg-background/70 px-2 py-0.5 font-mono text-[10.5px]">
                      <span
                        className="size-2.5 rounded-full border border-border"
                        style={{ backgroundColor: item.accentColorHex }}
                      />
                      <span>{item.accentColorHex}</span>
                    </span>
                  </div>

                  {item.tags.length > 0 && (
                    <div className="flex flex-wrap items-center gap-1">
                      {item.tags.slice(0, 4).map((tag) => (
                        <Badge
                          key={tag}
                          variant="outline"
                          className="border-border/60 bg-background/50 px-1.5 py-0 text-[10px] text-muted-foreground"
                        >
                          #{tag}
                        </Badge>
                      ))}
                    </div>
                  )}

                  <div className="flex items-center gap-1.5 text-[10.5px] text-muted-foreground">
                    <Icon icon="lucide:clock" className="size-3 shrink-0" />
                    <span className="truncate font-mono">
                      {formatTime(item.updatedAt, locale)}
                    </span>
                  </div>
                </div>

                <div className="space-y-2 pt-1">
                  <div className="grid grid-cols-2 gap-1.5">
                    <Button
                      type="button"
                      size="xs"
                      variant="outline"
                      disabled={busy}
                      tooltip={t("tooltip.applyDayPhase", { name: item.name })}
                      onClick={() => void handleApplyPhase(item, "light")}
                      className="gap-1 rounded-lg text-[11px]"
                    >
                      <Icon icon="lucide:sun" className="size-3 text-amber-500" />
                      <span className="truncate">{t("customThemes.applyDayBtn")}</span>
                    </Button>
                    <Button
                      type="button"
                      size="xs"
                      variant="outline"
                      disabled={busy}
                      tooltip={t("tooltip.applyNightPhase", { name: item.name })}
                      onClick={() => void handleApplyPhase(item, "dark")}
                      className="gap-1 rounded-lg text-[11px]"
                    >
                      <Icon icon="lucide:moon" className="size-3 text-indigo-600 dark:text-indigo-400" />
                      <span className="truncate">{t("customThemes.applyNightBtn")}</span>
                    </Button>
                  </div>

                  <div className="flex items-center justify-between gap-1 border-t border-border/60 pt-2">
                    <Button
                      type="button"
                      size="xs"
                      variant="ghost"
                      disabled={busy}
                      tooltip={t("tooltip.editCustomTheme", { name: item.name })}
                      onClick={() => {
                        setEditingTheme(item);
                        setEditorOpen(true);
                      }}
                      className="gap-1 rounded-lg text-[11px]"
                    >
                      <Icon icon="lucide:pencil" className="size-3" />
                      <span>{t("customThemes.editBtn")}</span>
                    </Button>

                    <Button
                      type="button"
                      size="xs"
                      variant="ghost"
                      disabled={busy}
                      tooltip={t("tooltip.exportCustomTheme", { name: item.name })}
                      onClick={() => void handleExportOne(item)}
                      className="gap-1 rounded-lg text-[11px]"
                    >
                      <Icon icon="lucide:download" className="size-3" />
                      <span>{t("customThemes.exportBtn")}</span>
                    </Button>

                    <Button
                      type="button"
                      size="icon-xs"
                      variant="ghost"
                      disabled={busy}
                      tooltip={t("tooltip.deleteCustomTheme", { name: item.name })}
                      aria-label={t("customThemes.deleteBtn")}
                      onClick={() =>
                        setConfirmDelete({
                          ids: [item.id],
                          title: t("customThemes.deleteConfirmTitle"),
                          description: t("customThemes.deleteConfirmDesc", {
                            name: item.name,
                          }),
                        })
                      }
                      className="rounded-lg text-destructive hover:bg-destructive/15 hover:text-destructive"
                    >
                      <Icon icon="lucide:trash" className="size-3.5" />
                    </Button>
                  </div>
                </div>
              </CardContent>
            </Card>
          ))}
        </div>
      )}

      <CustomThemeEditorModal
        open={editorOpen}
        editingTheme={editingTheme}
        cursorSchemes={snapshot?.cursorSchemes ?? ["Windows Default"]}
        soundSchemes={snapshot?.soundSchemes ?? ["Windows Default"]}
        busy={busy}
        onOpenChange={(next) => {
          setEditorOpen(next);
          if (!next) setEditingTheme(null);
        }}
        onSave={handleSaveEditor}
      />

      <ConfirmModal
        open={Boolean(confirmDelete)}
        onOpenChange={(next) => {
          if (!next) setConfirmDelete(null);
        }}
        variant="destructive"
        title={confirmDelete?.title ?? ""}
        description={confirmDelete?.description ?? ""}
        confirmText={t("customThemes.deleteBtn")}
        cancelText={t("editor.cancelBtn")}
        loading={busy}
        onConfirm={() => void handleConfirmDelete()}
      />
    </div>
  );
};
