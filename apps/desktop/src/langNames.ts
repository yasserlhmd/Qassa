/** Languages captions can be translated into (as the engine offers them). */
export const TRANSLATE_LANGS = ["en", "ar", "fr", "es", "de", "tr", "ur", "fa", "id", "hi"] as const;

/** A language's name in the app's language, such as "English" or "الإنجليزية". */
export function languageName(code: string, uiLang: string): string {
  try {
    return new Intl.DisplayNames([uiLang], { type: "language" }).of(code) ?? code;
  } catch {
    return code;
  }
}

