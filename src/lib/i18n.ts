import turkish from "../locales/tr.json";

/** Anahtar, İngilizce metnin kendisidir. Uygulama Windows'un dilinde açılır; çevirisi olmayan dilde İngilizce görünür. */
type Text = keyof typeof turkish;

const isTurkish = navigator.language.startsWith("tr");
const texts: Partial<Record<Text, string>> = isTurkish ? turkish : {};

export const language = isTurkish ? "tr" : "en";

export function t(text: Text, ...values: (string | number)[]): string {
  return (texts[text] ?? text).replace(/\{(\d)\}/g, (_, index) => String(values[index]));
}
