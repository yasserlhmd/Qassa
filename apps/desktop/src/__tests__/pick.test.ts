import { describe, expect, it, vi } from "vitest";
import { pickedList, usablePaths } from "../pick";

describe("picked files", () => {
  it("reads what a picker answered as a list", () => {
    expect(pickedList(null)).toEqual([]);
    expect(pickedList(undefined)).toEqual([]);
    expect(pickedList("/v/a.mp4")).toEqual(["/v/a.mp4"]);
    expect(pickedList(["/v/a.mp4", "/v/b.png"])).toEqual(["/v/a.mp4", "/v/b.png"]);
  });

  it("copies picked files into Qassa's folder on a phone before using them", async () => {
    const copy = vi.fn(async (paths: string[]) => paths.map((_, i) => `/data/Qassa/Media/picked ${i}.srt`));
    const picked = ["content://com.android.providers.downloads.documents/document/42"];
    expect(await usablePaths(picked, true, copy)).toEqual(["/data/Qassa/Media/picked 0.srt"]);
    expect(copy).toHaveBeenCalledWith(picked);
  });

  it("uses the files where they are on a computer, and copies nothing when nothing was picked", async () => {
    const copy = vi.fn(async (paths: string[]) => paths);
    expect(await usablePaths(["/home/me/logo.png"], false, copy)).toEqual(["/home/me/logo.png"]);
    expect(await usablePaths([], true, copy)).toEqual([]);
    expect(copy).not.toHaveBeenCalled();
  });
});
