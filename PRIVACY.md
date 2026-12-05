# rs-proxy-facade privacy policy

This policy covers version 1.0.0. Last updated December 5, 2026.

## Proxy traffic

rs-proxy-facade runs on your computer. When a client sends an HTTP request to the proxy, the app reads the destination, headers and body to forward the request to the site, either directly or through the upstream proxy selected by your routing settings. For HTTPS, the app uses the destination host and port to open a CONNECT tunnel. The HTTPS content stays encrypted as it passes through rs-proxy-facade. The app does not send a copy of your traffic to the project maintainer.

If your routing settings specify a remote proxy auto-configuration (PAC) script, the app contacts the server hosting that script to download it. If you enable the built-in PAC server, any client that can reach its listening address can download your script. Choose a loopback address such as `127.0.0.1` to restrict access to your computer. You can stop the proxy and PAC servers from the app.

## Settings and diagnostics on your computer

The app saves preferences in `.rsproxyfacade/settings.json` in your home directory. Its web view also stores your theme, proxy addresses and ports, bypass rules, and PAC paths or URLs in local storage. These settings persist between sessions. To clear them, close the app, delete the preferences file and clear the app’s web view data.

If you enable the relevant options, the app sets the user environment variables `HTTP_PROXY` and `HTTPS_PROXY` or changes the operating system’s PAC settings. It attempts to restore the previous values during normal shutdown. A forced exit can leave those settings in place.

Depending on the log level, local diagnostics can include IP addresses, ports, HTTP status codes and the number of bytes transferred through a tunnel. If you save this output, you control how long you keep that copy.

## External services

Opening the app can contact Google Fonts to load Roboto and Material Symbols, even while the proxy is stopped. When this happens, Google receives the connection’s IP address and technical request headers. [Google Fonts privacy information](https://developers.google.com/fonts/faq/privacy)

Clicking the maintainer’s profile link opens GitHub in your browser. [GitHub General Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)

## Contact

For privacy questions or requests, email Lucas Chartier (Athlaes) at [chartierlucas@outlook.fr](mailto:chartierlucas@outlook.fr).
