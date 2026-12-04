/** Arabic letters in most of the text: pick an Arabic voice for it. */
export function looksArabic(text: string): boolean {
  const letters = [...text].filter((c) => /\p{L}/u.test(c));
  const arabic = letters.filter((c) => /[؀-ۿ]/.test(c)).length;
  return letters.length > 0 && arabic * 2 >= letters.length;
}

