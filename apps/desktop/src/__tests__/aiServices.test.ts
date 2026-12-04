import { describe, expect, it } from "vitest";
import { SERVICES, isLocal, missing, presetOf } from "../aiServices";

describe("own AI service", () => {
  it("knows its presets by address", () => {
    expect(presetOf("https://api.groq.com/openai/v1/")?.id).toBe("groq");
    expect(presetOf("https://example.com/v1")).toBeUndefined();
    expect(SERVICES.filter((s) => s.local).every((s) => isLocal(s.baseUrl))).toBe(true);
  });
  it("asks for what is missing, and no key for a service on this computer", () => {
    expect(missing("api.openai.com", "m", "k", false)).toBe("address");
    expect(missing("https://api.openai.com/v1", " ", "k", false)).toBe("model");
    expect(missing("https://api.openai.com/v1", "m", "", false)).toBe("key");
    expect(missing("https://api.openai.com/v1", "m", "", true)).toBeNull();
    expect(missing("http://localhost:11434/v1", "qwen3:8b", "", false)).toBeNull();
  });
});
