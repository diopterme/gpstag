#!/bin/sh
# Homebrew 안내표(gpstag.rb)를 만든다.
# 사용법: formula.sh <아이디/gpstag> <태그> <압축 파일 폴더>
set -eu
repo=$1 tag=$2 dir=$3

asset() {
  sum=$(sha256sum "$dir/gpstag-$1.tar.gz")
  printf '      url "https://github.com/%s/releases/download/%s/gpstag-%s.tar.gz"\n' "$repo" "$tag" "$1"
  printf '      sha256 "%s"' "${sum%% *}"
}

# $(asset …) 안의 실패는 heredoc 에서 무시되므로 먼저 변수에 담는다.
mac_arm=$(asset macos-apple-silicon)
mac_intel=$(asset macos-intel)
linux_arm=$(asset linux-arm64)
linux_intel=$(asset linux-x64)

cat <<RUBY
class Gpstag < Formula
  desc "Add GPS to photos and videos from Dawarich or GPX tracks"
  homepage "https://github.com/$repo"
  version "${tag#v}"
  license "MIT"

  depends_on "exiftool"

  on_macos do
    on_arm do
$mac_arm
    end
    on_intel do
$mac_intel
    end
  end

  on_linux do
    on_arm do
$linux_arm
    end
    on_intel do
$linux_intel
    end
  end

  def install
    bin.install "gpstag"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/gpstag --version")
  end
end
RUBY
