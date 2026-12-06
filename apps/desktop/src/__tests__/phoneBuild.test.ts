// The phone builds' settings files, read as text: what Android may ask for
// and hand out, what backups leave out, what the iPhone tells people, and
// how CI fetches and signs. These cannot be run here (no phone builds), so
// the files themselves are checked.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

const repo = resolve(import.meta.dirname, "../../../..");
const read = (path: string) => readFileSync(resolve(repo, path), "utf8");
const android = "apps/desktop/src-tauri/gen/android/app/src/main/";

describe("Android", () => {
  const manifest = read(`${android}AndroidManifest.xml`);

  it("asks only for what Qassa uses", () => {
    expect(manifest).not.toMatch(/uses-permission[^>]*READ_MEDIA_/);
    expect(manifest).not.toMatch(/uses-permission[^>]*POST_NOTIFICATIONS/);
    expect(manifest).toMatch(/android\.permission\.RECORD_AUDIO/);
  });

  it("asks for the microphone while the app runs, through its own plugin", () => {
    const plugin = read(`${android}java/org/qassa/editor/PhonePlugin.kt`);
    expect(plugin).toMatch(/Manifest\.permission\.RECORD_AUDIO\], alias = "microphone"/);
    expect(plugin).toMatch(/RELATIVE_PATH, folder\)/);
    expect(plugin).toMatch(/DIRECTORY_MOVIES \+ "\/Qassa"/);
  });

  it("hands other apps only Qassa's own folder", () => {
    const paths = read(`${android}res/xml/file_paths.xml`);
    expect(paths).not.toMatch(/<external-path/);
    expect(paths).not.toMatch(/<cache-path/);
    expect(paths).toMatch(/<external-files-path name="qassa" path="Movies\/Qassa\/" \/>/);
  });

  it("keeps the AI key and the sync identity out of backups", () => {
    expect(manifest).toMatch(/android:dataExtractionRules="@xml\/data_extraction_rules"/);
    expect(manifest).toMatch(/android:fullBackupContent="@xml\/backup_rules"/);
    for (const file of ["data_extraction_rules", "backup_rules"]) {
      const rules = read(`${android}res/xml/${file}.xml`);
      expect(rules).toMatch(/path="org\.qassa\.editor\/\.ai-key"/);
      expect(rules).toMatch(/path="org\.qassa\.editor\/sync\/"/);
    }
  });
});

describe("iPhone", () => {
  it("says honestly that devices may meet through an encrypted relay, in English and Arabic", () => {
    const en = [read("apps/desktop/src-tauri/Info.ios.plist"), read("apps/desktop/src-tauri/gen/apple/qassa-desktop_iOS/en.lproj/InfoPlist.strings")];
    for (const text of en) {
      expect(text).not.toMatch(/Nothing goes to a server/);
      expect(text).toMatch(/encrypted relay/);
    }
    const ar = read("apps/desktop/src-tauri/gen/apple/qassa-desktop_iOS/ar.lproj/InfoPlist.strings");
    expect(ar).not.toMatch(/لا يذهب أي شيء إلى خادم/);
    expect(ar).toMatch(/وسيط مشفّر/);
  });
});

describe("phone CI", () => {
  for (const wf of [".github/workflows/android.yml", ".github/workflows/ios.yml"]) {
    const text = read(wf);
    it(`${wf}: reads the repository by default and pins third-party actions`, () => {
      expect(text).toMatch(/^permissions:\n {2}contents: read$/m);
      const uses = [...text.matchAll(/uses: ([\w.-]+\/[\w.-]+)@(\S+)/g)];
      expect(uses.length).toBeGreaterThan(3);
      for (const [, action, ref] of uses) {
        if (action.startsWith("actions/")) continue;
        expect(ref, action).toMatch(/^[0-9a-f]{40}$/);
      }
      // All or none of the signing secrets, and their files gone whatever happens.
      expect(text).toMatch(/name: Check the signing secrets/);
      expect(text).toMatch(/name: Remove the key files\n {8}if: always\(\)/);
    });
  }

  it("never puts the debug-signed test APK on a release; only the release job may write", () => {
    const text = read(".github/workflows/android.yml");
    const release = text.slice(text.indexOf("\n  release:"));
    expect(release).toMatch(/contents: write/);
    expect(release).toMatch(/files=\$\(ls out\/\*-android-arm64\.apk\)/);
    expect(release).not.toMatch(/android-test/);
    expect(text.slice(0, text.indexOf("\n  release:"))).not.toMatch(/contents: write/);
  });

  for (const script of ["scripts/android-ffmpeg.sh", "scripts/ios-ffmpeg.sh"]) {
    it(`${script}: FFmpeg (and x264 on Android) come from pinned, checked commits`, () => {
      const text = read(script);
      expect(text).toMatch(/^FFMPEG_COMMIT=[0-9a-f]{40}$/m);
      if (script.includes("android")) {
        expect(text).toMatch(/^X264_COMMIT=[0-9a-f]{40}$/m);
        expect(text).toMatch(/fetch "\$X264_GIT" "\$X264_COMMIT"/);
      }
      expect(text).toMatch(/fetch "\$FFMPEG_GIT" "\$FFMPEG_COMMIT"/);
      expect(text).toMatch(/\[ "\$got" = "\$2" \] \|\| \{/);
      expect(text).not.toMatch(/curl -fsSL "https:\/\/ffmpeg\.org/);
    });
  }

  it("the iPhone build holds no GPL code by others, so it can go on the App Store", () => {
    const text = read("scripts/ios-ffmpeg.sh");
    expect(text).not.toMatch(/--enable-gpl|libx264|X264/);
    expect(text).toMatch(/CONFIG_GPL 0/);
    expect(read(".github/workflows/ios.yml")).toMatch(/x264_encoder_encode.*must not/s);
    expect(read("LICENSE-APPSTORE.md")).toMatch(/section 7/);
  });
});
