"use client";

import React from "react";
import { UseFormReturn } from "react-hook-form";
import { Icon } from "@iconify/react";
import {
  ComboBox,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  Slider,
  Switch,
} from "@min98/ui";
import { UI_PALETTES, useWinTheme } from "@/lib/WinThemeProvider";
import { CustomThemeFormValues } from "@/schemas/customTheme.schema";

interface CustomThemeGlassFieldsProps {
  form: UseFormReturn<CustomThemeFormValues>;
}

export const CustomThemeGlassFields: React.FC<CustomThemeGlassFieldsProps> = ({
  form,
}) => {
  const { t } = useWinTheme();
  const frostCustom = form.watch("glassFrostCustom");
  const frostValue = form.watch("glassFrost");
  const surfaceChoice = form.watch("glassSurfaceStyle");

  const presetOptions = [
    { value: "standard", label: t("editor.winPresetStandard") },
    { value: "liquid_glass_full", label: t("editor.winPresetLiquidGlassFull") },
  ];

  const surfaceOptions = [
    { value: "inherit", label: t("editor.glassInherit") },
    { value: "liquid_glass", label: t("app.surfaceLiquidGlassShort") },
    { value: "mica", label: t("app.surfaceMicaShort") },
    { value: "solid", label: t("app.surfaceSolidShort") },
  ];

  const paletteOptions = [
    { value: "inherit", label: t("editor.glassInherit") },
    ...UI_PALETTES.map((opt) => ({
      value: opt.id,
      label: t(opt.labelKey),
    })),
  ];

  return (
    <div className="wintheme-glass-subcard space-y-3 rounded-xl border border-border/80 bg-background/55 p-3.5">
      <div className="flex items-center gap-2 text-xs font-bold text-foreground">
        <Icon icon="lucide:sparkles" className="size-4 text-primary" />
        <span>{t("editor.glassProfileHeading")}</span>
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <FormField
          control={form.control}
          name="windowsStylePreset"
          render={({ field }) => (
            <FormItem>
              <FormLabel className="text-xs">{t("editor.winPresetLabel")}</FormLabel>
              <FormControl>
                <ComboBox
                  options={presetOptions}
                  value={field.value}
                  onChange={(val) => val && field.onChange(val)}
                  allowDeselect={false}
                  className="w-full"
                />
              </FormControl>
            </FormItem>
          )}
        />

        <FormField
          control={form.control}
          name="glassSurfaceStyle"
          render={({ field }) => (
            <FormItem>
              <FormLabel className="text-xs">{t("editor.glassSurfaceLabel")}</FormLabel>
              <FormControl>
                <ComboBox
                  options={surfaceOptions}
                  value={field.value}
                  onChange={(val) => val && field.onChange(val)}
                  allowDeselect={false}
                  className="w-full"
                />
              </FormControl>
            </FormItem>
          )}
        />

        <FormField
          control={form.control}
          name="uiPalette"
          render={({ field }) => (
            <FormItem>
              <FormLabel className="text-xs">{t("settings.paletteLabel")}</FormLabel>
              <FormControl>
                <ComboBox
                  options={paletteOptions}
                  value={field.value}
                  onChange={(val) => val && field.onChange(val)}
                  allowDeselect={false}
                  className="w-full"
                />
              </FormControl>
            </FormItem>
          )}
        />
      </div>

      <div className="space-y-2.5 rounded-xl border border-border/60 bg-background/45 p-3">
        <FormField
          control={form.control}
          name="glassFrostCustom"
          render={({ field }) => (
            <FormItem className="flex items-center justify-between gap-3">
              <FormLabel className="cursor-pointer text-xs font-medium">
                {t("editor.customFrostToggleLabel")}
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

        {frostCustom && surfaceChoice !== "solid" && (
          <div className="flex items-center gap-3 pt-1">
            <span className="shrink-0 text-[11px] text-muted-foreground">
              {t("settings.glassClearEnd")}
            </span>
            <Slider
              value={[frostValue]}
              min={0}
              max={100}
              step={1}
              aria-label={t("settings.glassDensityLabel")}
              onValueChange={(vals) => {
                const v = vals[0];
                if (typeof v === "number") {
                  form.setValue("glassFrost", v, { shouldDirty: true });
                }
              }}
              className="flex-1"
            />
            <span className="shrink-0 font-mono text-[11px] font-semibold text-primary">
              {frostValue}%
            </span>
          </div>
        )}
      </div>
    </div>
  );
};
