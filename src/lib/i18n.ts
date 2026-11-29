import en from "@/lang/en.json";
import vi from "@/lang/vi.json";

export type SupportedLocale = "EN" | "VI";
export type TranslationSchema = typeof en;

const LOCALES: Record<SupportedLocale, TranslationSchema> = {
  EN: en,
  VI: vi,
};

export function normalizeLocale(input?: string | null): SupportedLocale {
  return input?.toUpperCase() === "VI" ? "VI" : "EN";
}

export function getTranslationBundle(locale: SupportedLocale): TranslationSchema {
  return LOCALES[locale] ?? LOCALES.EN;
}

export function translateKey(
  locale: SupportedLocale,
  path: string,
  vars?: Record<string, string | number>
): string {
  const bundle = getTranslationBundle(locale) as unknown as Record<string, unknown>;
  const fallback = LOCALES.EN as unknown as Record<string, unknown>;

  const resolve = (root: Record<string, unknown>): string | null => {
    let cursor: unknown = root;
    for (const part of path.split(".")) {
      if (cursor && typeof cursor === "object" && part in cursor) {
        cursor = (cursor as Record<string, unknown>)[part];
      } else {
        return null;
      }
    }
    return typeof cursor === "string" ? cursor : null;
  };

  let raw = resolve(bundle) ?? resolve(fallback) ?? path;
  if (vars) {
    for (const [k, v] of Object.entries(vars)) {
      raw = raw.replaceAll(`{{${k}}}`, String(v));
    }
  }
  return raw;
}
