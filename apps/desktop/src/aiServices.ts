// "Use my own key": ready addresses for services that speak the OpenAI chat
// format. The model name is the person's choice; a hint is given where one
// is stable.
export interface ServicePreset { id: string; name: string; baseUrl: string; model: string; keyUrl?: string; local?: boolean }

export const SERVICES: ServicePreset[] = [
  { id: "openrouter", name: "OpenRouter", baseUrl: "https://openrouter.ai/api/v1", model: "", keyUrl: "https://openrouter.ai/keys" },
  { id: "openai", name: "OpenAI", baseUrl: "https://api.openai.com/v1", model: "", keyUrl: "https://platform.openai.com/api-keys" },
  { id: "gemini", name: "Gemini", baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai", model: "", keyUrl: "https://aistudio.google.com/apikey" },
  { id: "groq", name: "Groq", baseUrl: "https://api.groq.com/openai/v1", model: "", keyUrl: "https://console.groq.com/keys" },
  { id: "deepseek", name: "DeepSeek", baseUrl: "https://api.deepseek.com/v1", model: "deepseek-chat", keyUrl: "https://platform.deepseek.com/api_keys" },
  { id: "ollama", name: "Ollama", baseUrl: "http://localhost:11434/v1", model: "qwen3:8b", local: true },
  { id: "lmstudio", name: "LM Studio", baseUrl: "http://localhost:1234/v1", model: "", local: true },
];

/** The preset an address belongs to, if any. */
export function presetOf(baseUrl: string): ServicePreset | undefined {
  const b = baseUrl.trim().replace(/\/+$/, "").toLowerCase();
  return SERVICES.find((s) => b === s.baseUrl.toLowerCase() || b.startsWith(`${s.baseUrl.toLowerCase()}/`));
}

export const isLocal = (baseUrl: string) => /^https?:\/\/(localhost|127\.0\.0\.1|\[::1\])(:|\/|$)/i.test(baseUrl.trim());

/** What the form still needs before it can be saved, or null. */
export function missing(baseUrl: string, model: string, key: string, hasKey: boolean): "address" | "model" | "key" | null {
  if (!/^https?:\/\/\S+$/i.test(baseUrl.trim())) return "address";
  if (!model.trim()) return "model";
  if (!isLocal(baseUrl) && !key.trim() && !hasKey) return "key";
  return null;
}
