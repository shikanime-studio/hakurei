#!/bin/sh
# Installs Hakurei on Linux and macOS, for the person who runs it:
#
#   curl -fsSL https://hakurei-downloads.i.shikanime.studio/install.sh | sh
#
# It takes the launcher from the download server and opens it. The launcher then
# signs in and downloads the game. To remove both:
#
#   curl -fsSL https://hakurei-downloads.i.shikanime.studio/install.sh | sh -s -- --uninstall
set -eu

site="${HAKUREI_SITE:-https://hakurei-downloads.i.shikanime.studio}"

fail() {
  echo "hakurei: $1" >&2
  exit 1
}

# Everything is in functions, so that half of a download does nothing.
places() {
  case "$(uname -s)" in
  Linux)
    os=linux
    home="${XDG_DATA_HOME:-$HOME/.local/share}/hakurei"
    entry="${XDG_DATA_HOME:-$HOME/.local/share}/applications/hakurei.desktop"
    ;;
  Darwin)
    os=macos
    app="$HOME/Applications/Hakurei.app"
    home="$app/Contents/MacOS"
    ;;
  *) fail "there is no version for $(uname -s). For Windows, see $site" ;;
  esac
  case "$(uname -m)" in
  x86_64 | amd64) arch=x86_64 ;;
  arm64 | aarch64) arch=aarch64 ;;
  *) arch="$(uname -m)" ;;
  esac
}

sha256() {
  if command -v sha256sum >/dev/null; then
    sha256sum "$1"
  else
    shasum -a 256 "$1"
  fi | cut -d ' ' -f 1
}

linux_entry() {
  mkdir -p "$(dirname "$entry")"
  cat >"$entry" <<-EOF
		[Desktop Entry]
		Type=Application
		Name=Hakurei
		Comment=Tactical battles in Gensokyo
		Exec="$home/hakurei"
		Categories=Game;
	EOF
}

macos_app() {
  cat >"$app/Contents/Info.plist" <<-EOF
		<?xml version="1.0" encoding="UTF-8"?>
		<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
		<plist version="1.0"><dict>
			<key>CFBundleIdentifier</key><string>studio.shikanime.hakurei</string>
			<key>CFBundleName</key><string>Hakurei</string>
			<key>CFBundleExecutable</key><string>hakurei</string>
			<key>CFBundlePackageType</key><string>APPL</string>
			<key>NSHighResolutionCapable</key><true/>
		</dict></plist>
	EOF
}

install() {
  places
  new="$(mktemp -d)"
  trap 'rm -rf "$new"' EXIT

  # The hash comes with the file, in the header that names it.
  curl -fsSL -D "$new/headers" -o "$new/hakurei" \
    "$site/api/latest/$os-$arch/launcher" ||
    fail "there is no version for $os on $arch, or $site can't be reached"
  said="$(tr -d '\r' <"$new/headers" | sed -n 's/^[Xx]-[Ss][Hh][Aa]256: //p' | tail -n 1)"
  [ "$said" = "$(sha256 "$new/hakurei")" ] || fail "the download arrived damaged"

  mkdir -p "$home"
  chmod 755 "$new/hakurei"
  mv -f "$new/hakurei" "$home/hakurei"
  if [ "$os" = macos ]; then macos_app; else linux_entry; fi

  echo "Hakurei is installed in $home"
  if [ -n "${HAKUREI_NO_START:-}" ]; then
    return
  elif [ "$os" = macos ]; then
    open "$app"
  else
    "$home/hakurei" >/dev/null 2>&1 &
  fi
}

uninstall() {
  places
  if [ "$os" = macos ]; then
    rm -rf "$app"
  else
    rm -f "$entry" "$home/hakurei" "$home/hakurei-game" \
      "$home/launcher.json" "$home"/*.part
    rm -rf "$home/content"
    rmdir "$home" 2>/dev/null || true
  fi
  echo "Hakurei is gone. Its settings are kept."
}

case "${1:-}" in
"") install ;;
--uninstall) uninstall ;;
*) fail "$1 is not an option. There is only --uninstall" ;;
esac
