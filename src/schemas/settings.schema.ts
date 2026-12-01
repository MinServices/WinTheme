import { z } from "zod";

export const createAppSettingsSchema = () =>
  z.object({
    startWithWindows: z.boolean(),
    startMinimizedToTray: z.boolean(),
    closeToTray: z.boolean(),
    language: z.enum(["EN", "VI"]),
    uiPalette: z.enum(["default", "ocean", "emerald", "amber", "violet"]),
    appThemeMode: z.enum(["light", "dark"]),
    uiSurfaceStyle: z.enum(["solid", "liquid_glass", "mica"]),
    liquidGlassFrost: z.number().int().min(0).max(100),
    antiFreezeGuard: z.boolean(),
    autoCheckUpdates: z.boolean(),
  });

export type AppSettingsFormValues = z.infer<
  ReturnType<typeof createAppSettingsSchema>
>;

export const createHookExclusionSchema = (t: (key: string) => string) =>
  z
    .object({
      matchKind: z.enum([
        "process_name",
        "exact_path",
        "folder_prefix",
        "window_class",
      ]),
      pattern: z
        .string()
        .trim()
        .min(1, t("label.required"))
        .max(255, t("label.maxLength")),
      displayName: z.string().trim().max(120, t("label.maxLength")),
      reason: z.string().trim().max(240, t("label.maxLength")),
      enabled: z.boolean(),
    })
    .superRefine((vals, ctx) => {
      const normalized = vals.pattern.trim().replace(/\//g, "\\").toLowerCase();
      if (normalized === "*" || normalized === "*.*") {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["pattern"],
          message: t("shell.exclusionWildcardError"),
        });
        return;
      }
      if (normalized.split("\\").some((seg) => seg === ".." || seg.includes(".."))) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["pattern"],
          message: t("shell.exclusionTraversalError"),
        });
        return;
      }
      if (
        vals.matchKind === "process_name" &&
        (normalized.includes("\\") ||
          normalized.includes(":") ||
          !normalized.endsWith(".exe"))
      ) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["pattern"],
          message: t("shell.exclusionExeNameError"),
        });
      } else if (
        (vals.matchKind === "exact_path" || vals.matchKind === "folder_prefix") &&
        !normalized.includes("\\") &&
        !normalized.includes(":")
      ) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["pattern"],
          message: t("shell.exclusionPathError"),
        });
      }
    });

export type HookExclusionFormValues = z.infer<
  ReturnType<typeof createHookExclusionSchema>
>;
