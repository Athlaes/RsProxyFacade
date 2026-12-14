# rs-proxy-facade — Local HTTP and HTTPS forward proxy

**rs-proxy-facade** is a desktop app for Windows, macOS and Linux that gives browsers and command-line tools
a single local proxy address (default `localhost:3128`). It forwards HTTP requests and tunnels HTTPS using
`CONNECT`. The app uses Rust, Tokio and Hyper for networking, with a Tauri and Angular desktop interface.

For example, if a tool accepts a fixed proxy address but cannot read a Proxy Auto-Configuration (PAC) file,
point it at rs-proxy-facade. The local proxy evaluates the PAC script to choose a route for each destination.

**Upstream proxy authentication is currently unsupported.** If your network requires an authenticated proxy,
see [authentication limits](#does-rs-proxy-facade-support-authenticated-proxies).

## Installation

Download the package for your operating system from [GitHub Releases](https://github.com/Athlaes/RsProxyFacade/releases).

| Platform | Release package | Default application location |
| --- | --- | --- |
| Windows | NSIS installer (`.exe`), per user | `%LOCALAPPDATA%\rs-proxy-facade\rs-proxy-facade.exe` |
| macOS | Disk image (`.dmg`) | `/Applications/rs-proxy-facade.app` after dragging the app to Applications |
| Debian / Ubuntu | Debian package (`.deb`) | `/usr/bin/rs-proxy-facade` |

## Quick start with curl

1. Open **Local proxy** and keep the default address `localhost:3128`.
2. Under **Connection mode**, select **Direct** if your network allows direct access.
   Otherwise, [choose a mode](#which-connection-mode-should-i-use) that matches your network.
3. Start the local proxy. Run these commands to test HTTP forwarding and HTTPS tunneling.

```sh
curl -I --proxy http://localhost:3128 http://example.com/
curl -I --proxy http://localhost:3128 https://example.com/
```

In Windows PowerShell, use `curl.exe`. If you changed the listener address, substitute it in both commands.
The proxy URL stays `http://` for both requests. For the HTTPS request, curl first asks the proxy to open
a tunnel to `example.com:443`, then establishes TLS through that tunnel.

## Which connection mode should I use?

The mode controls how rs-proxy-facade reaches the destination. Your client keeps the same local proxy address.

| Mode | Use it when… | How traffic is routed |
| --- | --- | --- |
| `DIRECT` | You can reach the destination directly. | The local proxy opens a connection to the destination. |
| `MANUAL` | You know the upstream HTTP proxy host and port. | Requests go through that proxy unless they match a bypass rule. |
| `SYSTEM` | Your operating system already has proxy settings. | The app reads the system proxy configuration. |
| `PAC` | A script selects the route. | The app evaluates a local PAC file or a PAC URL for each destination. |

## Frequently asked questions

### How do I use a PAC file with a tool that only accepts a proxy URL?

Select **Pac**, choose a local file or enter the PAC URL, and start the local proxy.
Configure the tool to use `http://localhost:3128`. The tool sends requests to that address and
rs-proxy-facade handles route selection. You can try this with the curl commands above.

### Do I need to start the built-in PAC server?

Only if you want to serve a PAC script to other clients. The PAC server provides the script at
`/proxy.pac` on its own port. You can start and stop it independently of the forward proxy.
With `localhost` as the listening address, both servers accept IPv4 and IPv6 connections.
The app can also publish the local PAC URL in system proxy settings or set proxy environment variables.

### Does rs-proxy-facade support authenticated proxies?

No. The local proxy cannot authenticate to an upstream proxy using Basic, Digest, NTLM or Negotiate/Kerberos.
If the upstream responds with HTTP `407 Proxy Authentication Required`, the local proxy returns `407`
to the client for both HTTP requests and HTTPS tunnels. See the [roadmap (French)](roadmap.md) for planned work.

### Does rs-proxy-facade decrypt HTTPS traffic?

No. The local proxy relays bytes through the CONNECT tunnel. The client handles TLS and validates
the destination certificate.

## Settings and logs

The app stores user files in `.rsproxyfacade` under your home directory. Open `%USERPROFILE%\.rsproxyfacade` on Windows or `~/.rsproxyfacade` on macOS and Linux.

| File | Contents |
| --- | --- |
| `settings.json` | Desktop app preferences, written when you save settings. |
| `rsProxyFacade.log` | Diagnostic messages for the current session. The app recreates the file at startup. |

See the [privacy policy](PRIVACY.md) for details about proxy traffic and locally stored data.
