"use client";

import React, { useEffect, useMemo } from "react";
import { useForm } from "react-hook-form";
import { zodResolver } from "@hookform/resolvers/zod";
import { Icon } from "@iconify/react";
import {
  Button,
  ComboBox,
  Form,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
  Input,
  Modal,
  Switch,
} from "@min98/ui";
import { toast } from "sonner";
import { AppTooltip } from "@/components/layout/AppTooltip";
import { CustomThemeGlassFields } from "@/components/themes/CustomThemeGlassFields";
import { useWinTheme } from "@/lib/WinThemeProvider";
import { winThemeBridge } from "@/lib/tauriBridge";
import {
  CustomThemeFormValues,
  createCustomThemeSchema,
} from "@/schemas/customTheme.schema";
import {
  CustomThemeRecordDto,
  CustomThemeUpsertInput,
} from "@/types/wintheme";
import { normalizeHexColor, parseError } from "@/utils/systemUtil";

interface CustomThemeEditorModalProps {
  open: boolean;
  editingTheme: CustomThemeRecordDto | null;
  cursorSchemes: string[];
  soundSchemes: string[];
  busy: boolean;
  onOpenChange: (open: boolean) => void;
  onSave: (input: CustomThemeUpsertInput) => Promise<void>;
}

const ACCENT_PRESETS = [
  "#0078D4",
  "#00B7C3",
  "#107C10",
  "#FFB900",
  "#E74856",
  "#8764B8",
  "#F7630C",
  "#64748B",
];

export const CustomThemeEditorModal: React.FC<CustomThemeEditorModalProps> = ({
  open,
  editingTheme,
  cursorSchemes,
  soundSchemes,
  busy,
  onOpenChange,
  onSave,
}) => {
  const { t } = useWinTheme();
  const schema = useMemo(() => createCustomThemeSchema(t), [t]);

  const form = useForm<CustomThemeFormValues>({
    resolver: zodResolver(schema),
    defaultValues: {
      name: "",
      description: "",
      systemMode: "dark",
      appMode: "dark",
      accentColorHex: "#0078D4",
      enableTransparency: true,
      colorPrevalence: false,
      dayWallpaperPath: "",
      nightWallpaperPath: "",
      wallpaperStyle: "fit",
      cursorScheme: "Windows Default",
      soundScheme: "Windows Default",
      tagsText: "",
      glassSurfaceStyle: "inherit",
      glassFrostCustom: false,
      glassFrost: 52,
      uiPalette: "inherit",
      windowsStylePreset: "standard",
    },
  });

  useEffect(() => {
    if (!open) return;
    if (editingTheme) {
      form.reset({
        name: editingTheme.name,
        description: editingTheme.description,
        systemMode: editingTheme.systemMode,
        appMode: editingTheme.appMode,
        accentColorHex: normalizeHexColor(editingTheme.accentColorHex),
        enableTransparency: editingTheme.enableTransparency,
        colorPrevalence: editingTheme.colorPrevalence,
        dayWallpaperPath: editingTheme.dayWallpaperPath,
        nightWallpaperPath: editingTheme.nightWallpaperPath,
        wallpaperStyle: editingTheme.wallpaperStyle,
        cursorScheme: editingTheme.cursorScheme || "Windows Default",
        soundScheme: editingTheme.soundScheme || "Windows Default",
        tagsText: editingTheme.tags.join(", "),
        glassSurfaceStyle: editingTheme.glassSurfaceStyle ?? "inherit",
        glassFrostCustom: typeof editingTheme.glassFrost === "number",
        glassFrost: editingTheme.glassFrost ?? 52,
        uiPalette: editingTheme.uiPalette ?? "inherit",
        windowsStylePreset: editingTheme.windowsStylePreset ?? "standard",
      });
    } else {
      form.reset({
        name: "",
        description: "",
        systemMode: "dark",
        appMode: "dark",
        accentColorHex: "#0078D4",
        enableTransparency: true,
        colorPrevalence: false,
        dayWallpaperPath: "",
        nightWallpaperPath: "",
        wallpaperStyle: "fit",
        cursorScheme: cursorSchemes[0] ?? "Windows Default",
        soundScheme: soundSchemes[0] ?? "Windows Default",
        tagsText: "custom, day-night",
        glassSurfaceStyle: "inherit",
        glassFrostCustom: false,
        glassFrost: 52,
        uiPalette: "inherit",
        windowsStylePreset: "standard",
      });
    }
  }, [open, editingTheme, form, cursorSchemes, soundSchemes]);

  const handleBrowseImage = async (field: "dayWallpaperPath" | "nightWallpaperPath") => {
    try {
      const picked = await winThemeBridge.pickImageFile();
      if (picked) {
        form.setValue(field, picked, { shouldValidate: true });
      }
    } catch (err) {
      toast.error(parseError(err));
    }
  };

  const handleSubmitForm = async (values: CustomThemeFormValues) => {
    const tags = values.tagsText
      .split(",")
      .map((s) => s.trim())
      .filter((s) => s.length > 0);

    const payload: CustomThemeUpsertInput = {
      id: editingTheme?.id,
      name: values.name.trim(),
      description: values.description.trim(),
      systemMode: values.systemMode,
      appMode: values.appMode,
      accentColorHex: normalizeHexColor(values.accentColorHex),
      enableTransparency: values.enableTransparency,
      colorPrevalence: values.colorPrevalence,
      dayWallpaperPath: values.dayWallpaperPath.trim(),
      nightWallpaperPath: values.nightWallpaperPath.trim(),
      wallpaperStyle: values.wallpaperStyle,
      cursorScheme: values.cursorScheme,
      soundScheme: values.soundScheme,
      tags,
      glassSurfaceStyle:
        values.glassSurfaceStyle === "inherit" ? null : values.glassSurfaceStyle,
      glassFrost: values.glassFrostCustom ? values.glassFrost : null,
      uiPalette: values.uiPalette === "inherit" ? null : values.uiPalette,
      windowsStylePreset: values.windowsStylePreset,
    };

    await onSave(payload);
  };

  const modeOptions = [
    { value: "light", label: t("app.modeLight") },
    { value: "dark", label: t("app.modeDark") },
  ];

  const styleOptions = [
    { value: "fit", label: t("editor.styleFit") },
    { value: "fill", label: t("editor.styleFill") },
    { value: "stretch", label: t("editor.styleStretch") },
    { value: "tile", label: t("editor.styleTile") },
    { value: "center", label: t("editor.styleCenter") },
    { value: "span", label: t("editor.styleSpan") },
  ];

  const cursorOptions = cursorSchemes.map((s) => ({ value: s, label: s }));
  const soundOptions = soundSchemes.map((s) => ({ value: s, label: s }));
  const watchedAccent = form.watch("accentColorHex");

  return (
    <Modal
      open={open}
      onOpenChange={onOpenChange}
      size="2xl"
      title={editingTheme ? t("editor.editTitle") : t("editor.createTitle")}
    >
      <Form {...form}>
        <form
          onSubmit={(e) => void form.handleSubmit(handleSubmitForm)(e)}
          className="space-y-4"
        >
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <FormField
              control={form.control}
              name="name"
              render={({ field }) => (
                <FormItem>
                  <FormLabel>{t("editor.nameLabel")}</FormLabel>
                  <FormControl>
                    <Input
                      placeholder={t("editor.namePlaceholder")}
                      {...field}
                    />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />

            <FormField
              control={form.control}
              name="tagsText"
              render={({ field }) => (
                <FormItem>
                  <FormLabel>{t("editor.tagsLabel")}</FormLabel>
                  <FormControl>
                    <Input
                      placeholder={t("editor.tagsPlaceholder")}
                      {...field}
                    />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
          </div>

          <FormField
            control={form.control}
            name="description"
            render={({ field }) => (
              <FormItem>
                <FormLabel>{t("editor.descLabel")}</FormLabel>
                <FormControl>
                  <Input
                    placeholder={t("editor.descPlaceholder")}
                    {...field}
                  />
                </FormControl>
                <FormMessage />
              </FormItem>
            )}
          />

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <FormField
              control={form.control}
              name="systemMode"
              render={({ field }) => (
                <FormItem>
                  <FormLabel>{t("editor.systemModeLabel")}</FormLabel>
                  <FormControl>
                    <ComboBox
                      options={modeOptions}
                      value={field.value}
                      onChange={(val) => val && field.onChange(val)}
                      allowDeselect={false}
                      className="w-full"
                    />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />

            <FormField
              control={form.control}
              name="appMode"
              render={({ field }) => (
                <FormItem>
                  <FormLabel>{t("editor.appModeLabel")}</FormLabel>
                  <FormControl>
                    <ComboBox
                      options={modeOptions}
                      value={field.value}
                      onChange={(val) => val && field.onChange(val)}
                      allowDeselect={false}
                      className="w-full"
                    />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />

            <FormField
              control={form.control}
              name="wallpaperStyle"
              render={({ field }) => (
                <FormItem>
                  <FormLabel>{t("editor.wallpaperStyleLabel")}</FormLabel>
                  <FormControl>
                    <ComboBox
                      options={styleOptions}
                      value={field.value}
                      onChange={(val) => val && field.onChange(val)}
                      allowDeselect={false}
                      className="w-full"
                    />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
          </div>

          <div className="rounded-xl border border-border/80 bg-background/55 p-3">
            <FormField
              control={form.control}
              name="accentColorHex"
              render={({ field }) => (
                <FormItem>
                  <FormLabel>{t("editor.accentLabel")}</FormLabel>
                  <div className="flex flex-wrap items-center gap-2">
                    <input
                      type="color"
                      value={normalizeHexColor(watchedAccent)}
                      onChange={(e) =>
                        field.onChange(normalizeHexColor(e.target.value))
                      }
                      aria-label={t("editor.accentLabel")}
                      className="h-9 w-12 cursor-pointer rounded-lg border border-border bg-transparent p-0.5"
                    />
                    <FormControl>
                      <Input
                        className="w-32 font-mono text-xs"
                        {...field}
                      />
                    </FormControl>
                    <div className="flex flex-wrap items-center gap-1.5">
                      {ACCENT_PRESETS.map((hex) => (
                        <AppTooltip key={hex} content={hex}>
                          <button
                            type="button"
                            onClick={() => field.onChange(hex)}
                            className={`size-6 rounded-full border transition-transform hover:scale-110 ${
                              normalizeHexColor(watchedAccent) === hex
                                ? "border-white ring-2 ring-primary"
                                : "border-white/20"
                            }`}
                            style={{ backgroundColor: hex }}
                            aria-label={hex}
                          />
                        </AppTooltip>
                      ))}
                    </div>
                  </div>
                  <FormMessage />
                </FormItem>
              )}
            />
          </div>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <FormField
              control={form.control}
              name="dayWallpaperPath"
              render={({ field }) => (
                <FormItem>
                  <FormLabel>{t("editor.dayWallpaperLabel")}</FormLabel>
                  <div className="flex items-center gap-2">
                    <FormControl>
                      <Input
                        placeholder={t("editor.wallpaperPlaceholder")}
                        className="font-mono text-xs"
                        {...field}
                      />
                    </FormControl>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      tooltip={t("tooltip.browseDayWallpaper")}
                      onClick={() => void handleBrowseImage("dayWallpaperPath")}
                      className="shrink-0 gap-1 rounded-lg text-xs"
                    >
                      <Icon icon="lucide:folder-open" className="size-3.5" />
                      <span>{t("editor.browseBtn")}</span>
                    </Button>
                  </div>
                  <FormMessage />
                </FormItem>
              )}
            />

            <FormField
              control={form.control}
              name="nightWallpaperPath"
              render={({ field }) => (
                <FormItem>
                  <FormLabel>{t("editor.nightWallpaperLabel")}</FormLabel>
                  <div className="flex items-center gap-2">
                    <FormControl>
                      <Input
                        placeholder={t("editor.wallpaperPlaceholder")}
                        className="font-mono text-xs"
                        {...field}
                      />
                    </FormControl>
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      tooltip={t("tooltip.browseNightWallpaper")}
                      onClick={() => void handleBrowseImage("nightWallpaperPath")}
                      className="shrink-0 gap-1 rounded-lg text-xs"
                    >
                      <Icon icon="lucide:folder-open" className="size-3.5" />
                      <span>{t("editor.browseBtn")}</span>
                    </Button>
                  </div>
                  <FormMessage />
                </FormItem>
              )}
            />
          </div>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <FormField
              control={form.control}
              name="cursorScheme"
              render={({ field }) => (
                <FormItem>
                  <FormLabel>{t("editor.cursorSchemeLabel")}</FormLabel>
                  <FormControl>
                    <ComboBox
                      options={cursorOptions}
                      value={field.value}
                      onChange={(val) => val && field.onChange(val)}
                      allowDeselect={false}
                      className="w-full"
                    />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />

            <FormField
              control={form.control}
              name="soundScheme"
              render={({ field }) => (
                <FormItem>
                  <FormLabel>{t("editor.soundSchemeLabel")}</FormLabel>
                  <FormControl>
                    <ComboBox
                      options={soundOptions}
                      value={field.value}
                      onChange={(val) => val && field.onChange(val)}
                      allowDeselect={false}
                      className="w-full"
                    />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
          </div>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <FormField
              control={form.control}
              name="enableTransparency"
              render={({ field }) => (
                <FormItem className="flex items-center justify-between rounded-xl border border-border/70 bg-background/55 px-3 py-2.5">
                  <FormLabel className="cursor-pointer text-xs font-medium">
                    {t("editor.transparencyLabel")}
                  </FormLabel>
                  <FormControl>
                    <Switch
                      checked={field.value}
                      onCheckedChange={field.onChange}
                    />
                  </FormControl>
                </FormItem>
              )}
            />

            <FormField
              control={form.control}
              name="colorPrevalence"
              render={({ field }) => (
                <FormItem className="flex items-center justify-between rounded-xl border border-border/70 bg-background/55 px-3 py-2.5">
                  <FormLabel className="cursor-pointer text-xs font-medium">
                    {t("editor.prevalenceLabel")}
                  </FormLabel>
                  <FormControl>
                    <Switch
                      checked={field.value}
                      onCheckedChange={field.onChange}
                    />
                  </FormControl>
                </FormItem>
              )}
            />
          </div>

          <CustomThemeGlassFields form={form} />

          <div className="flex items-center justify-end gap-2 border-t border-border/70 pt-3">
            <Button
              type="button"
              variant="outline"
              tooltip={t("tooltip.cancelEditor")}
              onClick={() => onOpenChange(false)}
              className="rounded-xl text-xs"
            >
              {t("editor.cancelBtn")}
            </Button>
            <Button
              type="submit"
              disabled={busy}
              tooltip={t("tooltip.saveCustomTheme")}
              className="gap-1.5 rounded-xl text-xs"
            >
              <Icon icon="lucide:check" className="size-3.5" />
              <span>{t("editor.saveBtn")}</span>
            </Button>
          </div>
        </form>
      </Form>
    </Modal>
  );
};
