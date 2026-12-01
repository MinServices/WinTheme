import { z } from "zod";

export const createCustomThemeSchema = (
  t: (key: string, vars?: Record<string, string | number>) => string
) =>
  z.object({
    name: z
      .string()
      .trim()
      .min(1, t("label.required"))
      .max(80, t("label.maxLength")),
    description: z.string().max(280, t("label.maxLength")),
    systemMode: z.enum(["light", "dark"]),
    appMode: z.enum(["light", "dark"]),
    accentColorHex: z
      .string()
      .trim()
      .regex(/^#[0-9A-Fa-f]{6}$/, t("label.invalidHex")),
    enableTransparency: z.boolean(),
    colorPrevalence: z.boolean(),
    dayWallpaperPath: z.string().max(520, t("label.maxLength")),
    nightWallpaperPath: z.string().max(520, t("label.maxLength")),
    wallpaperStyle: z.enum([
      "fill",
      "fit",
      "stretch",
      "tile",
      "center",
      "span",
    ]),
    cursorScheme: z.string().max(120, t("label.maxLength")),
    soundScheme: z.string().max(120, t("label.maxLength")),
    tagsText: z.string().max(160, t("label.maxLength")),
    glassSurfaceStyle: z.enum(["inherit", "liquid_glass", "mica", "solid"]),
    glassFrostCustom: z.boolean(),
    glassFrost: z.number().int().min(0).max(100),
    uiPalette: z.enum(["inherit", "default", "ocean", "emerald", "amber", "violet"]),
    windowsStylePreset: z.enum(["standard", "liquid_glass_full"]),
  });

export type CustomThemeFormValues = z.infer<
  ReturnType<typeof createCustomThemeSchema>
>;
