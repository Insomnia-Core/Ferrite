cask "ferrite" do
  arch arm: "aarch64", intel: "x86_64"

  version "1.2.0"
  sha256 arm:   "34f0aafd2efd1348bf5846bd916b3c721fc79b2dc59d36568f5ff371e512a9a5",
         intel: "72d6b96c3509e6279cd75ea1ff582faca8446e45df6b30c1b6c3a5d98c4640c0"

  url "https://github.com/Insomnia-Core/Ferrite/releases/download/v#{version}/Ferrite-#{version}-macos-#{arch}.zip"
  name "Ferrite"
  desc "Rust-based terminal emulator"
  homepage "https://github.com/Insomnia-Core/Ferrite"

  depends_on :macos

  app "Ferrite.app"
end
