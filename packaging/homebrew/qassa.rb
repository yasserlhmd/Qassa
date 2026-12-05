# Homebrew cask for Qassa, for Qassa's own tap: github.com/yasserlhmd/homebrew-qassa
# (users type `brew tap yasserlhmd/qassa` then `brew install --cask qassa`).
# Template: {{VERSION}} and {{SHA256_DMG}} are filled by scripts/release-assets.mjs;
# the filled copy goes to Casks/qassa.rb in the tap repository.
#
# Qassa is not signed or notarized by Apple yet. The postflight below removes the
# "downloaded from the internet" flag so macOS opens it without the
# "Open Anyway" detour. Drop it once the app is signed and notarized.
cask "qassa" do
  version "{{VERSION}}"
  sha256 "{{SHA256_DMG}}"

  url "https://github.com/yasserlhmd/Qassa/releases/download/v#{version}/Qassa_#{version}_aarch64.dmg",
      verified: "github.com/yasserlhmd/Qassa/"
  name "Qassa"
  desc "Free AI video editor for content creators, in Arabic and English"
  homepage "https://yasserlhmd.github.io/Qassa/"

  livecheck do
    url :url
    strategy :github_latest
  end

  # Qassa updates itself (Tauri updater); brew should not fight it.
  auto_updates true
  depends_on arch: :arm64
  depends_on macos: ">= :big_sur"

  app "Qassa.app"

  postflight do
    system_command "/usr/bin/xattr",
                   args: ["-dr", "com.apple.quarantine", "#{appdir}/Qassa.app"],
                   sudo: false
  end

  zap trash: [
    "~/Library/Application Support/org.qassa.editor",
    "~/Library/Caches/org.qassa.editor",
    "~/Library/Preferences/org.qassa.editor.plist",
    "~/Library/Saved Application State/org.qassa.editor.savedState",
    "~/Library/WebKit/org.qassa.editor",
  ]

  caveats <<~EOS
    Qassa is not signed by Apple yet. If macOS still says it cannot be opened,
    open System Settings > Privacy & Security and click "Open Anyway".
  EOS
end
