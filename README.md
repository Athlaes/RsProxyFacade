# rs-proxy-facade

A desktop app for routing HTTP and HTTPS traffic through a local forward proxy. The app forwards HTTP requests and tunnels HTTPS connections using CONNECT.

## Features

- Start and stop the proxy and the built-in PAC server from the desktop app.
- Connect directly (`DIRECT`), use an HTTP upstream proxy with bypass rules (`MANUAL`), read the operating system’s proxy settings (`SYSTEM`), or evaluate a local or remote proxy auto-configuration script for each destination (`PAC`).
- Serve a PAC script at `/proxy.pac`. With `localhost` as the listening address, both servers accept IPv4 and IPv6 connections on the configured port.
- Optionally set the system proxy environment variables or publish the local PAC URL in the system proxy settings.

**Upstream proxy authentication is currently unsupported.** If the upstream proxy requires authentication, the local proxy returns HTTP `407 Proxy Authentication Required`.

## Installation

| Platform | Release package | Default application location |
| --- | --- | --- |
| Windows | NSIS installer (`.exe`), per user | `%LOCALAPPDATA%\rs-proxy-facade\rs-proxy-facade.exe` |
| macOS | Disk image (`.dmg`) | `/Applications/rs-proxy-facade.app` after dragging the app to Applications |
| Debian / Ubuntu | Debian package (`.deb`) | `/usr/bin/rs-proxy-facade` |

## Settings and logs

The app stores user files in `.rsproxyfacade` under your home directory. Open `%USERPROFILE%\.rsproxyfacade` on Windows or `~/.rsproxyfacade` on macOS and Linux.

| File | Contents |
| --- | --- |
| `settings.json` | Desktop app preferences, written when you save settings. |
| `rsProxyFacade.log` | Diagnostic messages for the current session. The app recreates the file at startup. |

See the [privacy policy](PRIVACY.md) for details about proxy traffic and locally stored data.
