cask "ofa" do
  version "@VERSION@"
  sha256 "@SHA256@"

  url "https://github.com/thangvofastboy/OFA/releases/download/v#{version}/Herdr-#{version}-universal-apple-darwin.dmg"
  name "Herdr"
  desc "Native GUI client for an existing local Herdr daemon"
  homepage "https://herdrui.dev"

  depends_on macos: :sonoma

  app "Herdr.app"
end
