# HopKey

*The plugin has a new ID since v0.2.0, so OpenDeck treats it as a new plugin: add its actions to your keys again, then remove the old version.*

OpenDeck plugin for Windows and Linux: a key opens a website, an app link, a file or a folder. The icon is the favicon of the page, comes from the [selfh.st](https://selfh.st/icons/) library or is an emoji.

![HopKey: keys and settings](docs/vorschau.png)

## Targets
- **Websites** open in your default browser. Without `http://` or `https://`, the plugin uses `https`, or `http` for devices in your own network (e.g. `192.168.1.5:8123`, `nas` or `homeassistant.local:8123`).
- **App links** such as `steam://run/620`, `spotify:…`, `mailto:…` or `ms-settings:display`.
- **Files and folders** by path, e.g. `D:\Projects` or `~/Documents`. On Windows, variables such as `%APPDATA%` work too.

To start and close programs on Windows, use *Open* in [SwissDeck](https://github.com/CaptainCookLP/opendeck/blob/main/essentials/README.md).

## Icons
- **Favicon:** the plugin reads the page and takes the best icon it offers (SVG, touch icon, web app manifest, `favicon.ico`). *Reload favicon* fetches it again.
- **Library:** search the icons of selfh.st, including their light and dark versions. Before you type, icons that match the address or name come first.
- **Emoji:** search in the language of OpenDeck, or paste an emoji into the search field.

Dark icons get a light background so that they stay visible on the key. The name is optional. Without it, the icon fills the key.

Not every page has a usable favicon. Pages that only show it after signing in, block automated requests or use a certificate your system doesn't trust get a globe instead. Choose an icon from the library or an emoji in that case.

## Network and storage
- For a favicon, the plugin requests the page itself, without your browser's cookies. No other service is involved.
- The library and emojis come from the public CDN [jsDelivr](https://www.jsdelivr.com/), only when you search or use them.
- Icons are stored in `%LOCALAPPDATA%\io.github.captaincooklp.hopkey` (Windows) or `~/.cache/io.github.captaincooklp.hopkey` (Linux), so they also appear without a connection. You can delete the folder at any time.

## Languages
The same as OpenDeck itself: English, German, Korean, Portuguese (Brazil), Swedish, Ukrainian (fallback: English).

## Installation
1. Download `HopKey-vX.Y.Z.zip` from the [releases](https://github.com/CaptainCookLP/opendeck/releases?q=shortcuts) (test builds: Actions → *HopKey CI* → Artifacts).
2. OpenDeck → Plugins → *Install from file*.
3. Drag the **Shortcut** action (category HopKey) onto a key and enter the address.

On Linux, the plugin opens targets with `xdg-open`, which desktop environments usually include.

## Development
```bash
cargo test
cargo build --release
python3 scripts/validate_plugin.py
```
Releases: start Actions → *HopKey Release* on `main` with a version number, see the [main README](https://github.com/CaptainCookLP/opendeck/blob/main/README.md#publishing-a-release).

The entry for the OpenAction catalogue is in `docs/openaction-catalogue-entry.json`.

## Status
Alpha. Tested with OpenDeck, and automatically against a simulated OpenDeck with a local copy of the libraries.

## Credits
Icons: [selfh.st/icons](https://github.com/selfhst/icons), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Emojis: [Twemoji](https://github.com/jdecked/twemoji), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Emoji names: [Emojibase](https://emojibase.dev/), MIT. Logos belong to their respective owners.

*Note: This plugin was developed with the help of AI (Claude).*

---

This repository is generated from the [opendeck](https://github.com/CaptainCookLP/opendeck) monorepo with every release.
Please open issues and pull requests [there](https://github.com/CaptainCookLP/opendeck/issues).
