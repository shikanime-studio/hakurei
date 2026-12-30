# Installers

They install the launcher for the person who runs them, without an
administrator, and open it. The launcher signs in and downloads the game next to
itself (ADR-0018).

| System  | Installer             | Installs to                                      |
| ------- | --------------------- | ------------------------------------------------ |
| Windows | `hakurei.nsi`         | `%LOCALAPPDATA%\Programs\hakurei`, Start menu    |
| macOS   | `install.sh`          | `~/Applications/Hakurei.app`                     |
| Linux   | `install.sh`          | `~/.local/share/hakurei`, and the desktop's menu |

## Build the Windows installer

It needs [NSIS](https://nsis.sourceforge.io) 3, which runs on Linux too:

```sh
makensis -DVERSION=0.1.0 -DLAUNCHER=/path/to/hakurei.exe \
  hakurei-launcher/installer/hakurei.nsi
```

The path is absolute. The result is `hakurei-setup.exe` beside the script. `/S`
installs and uninstalls without questions, and does not open the launcher. The
App workflow builds it on every release.

## The script

The download server gives it out as `/install.sh`:

- `HAKUREI_SITE` is another download server.
- `HAKUREI_NO_START=1` does not open the launcher.
- `--uninstall` removes the launcher, the game and its content.
