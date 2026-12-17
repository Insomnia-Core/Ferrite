cask "ferrite" do
  arch arm: "aarch64", intel: "x86_64"

  version "1.1.1"
  sha256 arm:   "1b1f8f443fad571794eb317925d957aa9e6b309c140c12d767e5159d68c5dcc1",
         intel: "ca746bf69fbe4dfe3717893b2a11052c556c1902b19be4034b03ff3161cd7e59"

  url "https://github.com/Insomnia-Core/Ferrite/releases/download/v#{version}/Ferrite-#{version}-macos-#{arch}.zip"
  name "Ferrite"
  desc "Rust-based terminal emulator"
  homepage "https://github.com/Insomnia-Core/Ferrite"

  depends_on :macos

  app "Ferrite.app"
end
