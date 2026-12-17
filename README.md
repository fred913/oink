<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/banner-dark.png">
    <img alt="Oink — Oink Is Not only a KVM. Your computers, working as one." src=".github/assets/banner-light.png" width="860">
  </picture>
</p>

# Oink — Oink Is Not only a KVM

**English** | [简体中文](README.zh-CN.md) | [日本語](README.ja.md) | [한국어](README.ko.md)

Oink, short for "Oink Is Not only a KVM", is modern software that builds a peer-to-peer sharing network across multiple Windows and Mac computers. Use the keyboard, mouse and trackpad of any device to control any nearby device, with the same native feel everywhere; play the audio of several devices through the speakers or headphones connected to one of them; share the clipboard and drag and drop between devices; discover devices on the local network automatically; all traffic is encrypted by default.

## Install

Get installers and matching source from [GitHub Releases](https://github.com/oinkvm/oink/releases).

Supported operating systems and versions:

- **Mac:** Apple silicon (arm64), macOS 14.2+; Intel (x64), macOS 14.2+ (untested)
- **Windows:** x64, Windows 10 version 1809 (build 17763) or later, or Windows 11. Windows 10 versions before 22H2 are untested. Windows 10 LTSC (such as LTSC 2019 / LTSC 2021) does not include the WebView2 Runtime; install the Microsoft Edge WebView2 Runtime (Evergreen) first: https://developer.microsoft.com/microsoft-edge/webview2/

If SmartScreen says "Windows protected your PC", use **More info → Run anyway** only if offered. UAC may show an unknown publisher.

### Sponsor

If this project helps you, consider sponsoring some of my AI subscription costs. Those tokens help make Oink better.

<a href="https://ko-fi.com/hachiwii"><img alt="Ko-fi" src="https://ko-fi.com/img/githubbutton_sm.svg" height="36"></a>

## Network links (custom build)

Open **Network links** at the bottom left of the main window. Select a device to see incoming and outgoing connections. Click an edge or list entry to inspect a pair. Arrows identify the initiator of a bidirectional connection. Dashed lines indicate relays. Links between other members are read-only and appear when the two members agree on the path. Older peers may omit the direction.

Select a pair that includes this computer and click **Apply** after editing. Rules take effect locally, even for offline members. **Default** restores normal discovery and relay selection.

- **Single** pins the peer's IPv4 address and QUIC port for both outgoing and incoming connections. Only that endpoint is retried. Automatic probes of other addresses and relays are disabled.
- **Failover** tries up to eight direct endpoints of the same peer in priority order. Optionally choose a third member as a relay after all direct paths fail. Use at least two direct addresses or one direct address and a relay. A relay needs direct links to both endpoints.
- **Hot standby** preconnects and periodically refreshes authenticated spare QUIC connections when multiple direct addresses are available. If the active path fails, Oink tries the highest-priority usable warm spare first. Only the active path carries application traffic. Switching may briefly interrupt a session.
- **Recovery** checks higher-priority addresses every 1–300 seconds while on a backup. Automatic return rechecks after a stability delay of 0–3600 seconds. Zero switches at the first successful check. With automatic return disabled, click **Switch** on a restored address. Healthy hot spares also refresh independently.

For three computers, establish all three direct links and configure both peers on each computer. On A, use C as the fallback relay to B and B as the fallback to C. Repeat on B and C with the roles rotated. With independent direct links, any one computer can go offline while the others stay connected. If a direct path has already failed, losing the relay too will interrupt that pair. Input devices attached to a powered-off computer are unavailable.

The local `link-policies.json` file remains compatible with previous single-endpoint rules. The default data directory is `%LOCALAPPDATA%\Oink` on Windows and `~/Library/Application Support/Oink` on macOS. The OS routing table selects the outgoing interface.

## Contributing

This project does not accept pull requests without context, because there is no one to review the code. Please use [Issues](https://github.com/oinkvm/oink/issues) for all bug reports and feature requests. When you report a problem, please include your device environment, diagnostic data, steps to reproduce and your AI-assisted investigation's conclusions. Using Oink in real environments and sending feedback is the biggest contribution to this project.

## FAQ

**Is Oink based on, or compatible with, Deskflow?**\
No. Oink is a project started completely from scratch. It uses its own peer-to-peer (not client–server) protocol and is not compatible with other software KVMs.

**Do I have to designate one device as the controller?**\
No. Oink uses a peer-to-peer design: the keyboard and mouse connected to any device can control the other devices.

**Can I share trackpad gestures?**\
Yes, but trackpads on Windows have not been tested.

**Does it support clipboard sharing and drag and drop across operating systems?**\
Yes. The clipboard is synced across devices automatically, and you can drag text, images and files directly from one device to another — even straight into apps such as Chrome.

**Do I need to buy a license for personal or commercial use?**\
No. Oink is free software released under GPL-3.0-only with additional terms, so you can use it for any personal or commercial purpose without asking for any further license. If you distribute Oink or a modified version of it, you must provide the complete source code under the same license, keep the original author attribution and license notices, and mark your changes; under the additional terms you also may not use the Oink name to promote derived products. Modifying Oink only for your own use, without distributing it, carries none of these obligations.

## License

This project is licensed under [GPL-3.0-only](LICENSE) with [additional terms](LICENSE-ADDITIONAL-TERMS.md).
