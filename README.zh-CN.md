<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/banner-zh-CN-dark.png">
    <img alt="Oink — Oink Is Not only a KVM。你的电脑，合而为一" src=".github/assets/banner-zh-CN-light.png" width="860">
  </picture>
</p>

# Oink — Oink Is Not only a KVM

[English](README.md) | **简体中文** | [日本語](README.ja.md) | [한국어](README.ko.md)

Oink 是 Oink Is Not only a KVM 的缩写，是一款在多台 Windows 和 Mac 设备间建立对等共享网络的现代软件。同时使用任何设备的键盘、鼠标、触摸板操控任意邻近设备，保持统一、原生的操作手感；将多台设备的音频通过连接至一台设备的扬声器或耳机播放；支持剪贴板共享和跨设备拖拽；支持局域网设备自动发现；默认加密传输。

## 安装

从 [GitHub Releases](https://github.com/oinkvm/oink/releases) 下载安装包和对应的源码。

支持的操作系统和版本：

- **Mac**：Apple 芯片（arm64），macOS 14.2 及以上；Intel（x64），macOS 14.2 及以上（未经测试）
- **Windows**：x64，Windows 10 1809（build 17763）及以上，或 Windows 11。22H2 之前的 Windows 10 版本未经测试。Windows 10 LTSC（如 LTSC 2019 / LTSC 2021）不自带 WebView2 Runtime，请先安装 Microsoft Edge WebView2 Runtime（Evergreen）：https://developer.microsoft.com/microsoft-edge/webview2/

如果 SmartScreen 提示“Windows 已保护你的电脑”，仅在出现相应选项时点击 **更多信息 → 仍要运行**。UAC 可能显示发布者未知。

### 赞助

如果这个项目帮助到了你，可以考虑赞助我一些 AI 订阅费用。这些 Token 会让 Oink 发展得更好。

<a href="https://ko-fi.com/hachiwii"><img alt="Ko-fi" src="https://ko-fi.com/img/githubbutton_sm.svg" height="36"></a>

## 网络链路（定制版）

在主窗口左下角打开 **网络链路**。点设备查看它发起和接入的连接，点连线或列表项选择要查看的设备对。箭头表示哪一端发起了连接，数据可以双向传输。虚线表示中继。其他两台设备之间的连接只读，双方的状态报告一致后才会显示。旧版可能没有报告发起方向。

选择本机与一台成员设备，在右侧设定策略，点 **应用策略**。设置只保存在本机，立即生效，离线成员也能配置。选择 **默认** 并应用可恢复自动发现和原有的中继行为。

- **单线**。只连接指定的对端 IPv4 地址和 QUIC 端口，入站来源也须匹配。断线只重试这一条，不自动探测其他地址或使用中继。
- **自动灾备**。填入同一台对端设备的直连地址，用上下箭头排序，最多 8 个。所有直连都失败后，可经指定的第三台成员设备中继。至少需要两个直连地址，或一个直连地址加一个中继。中继必须能分别直连两端。
- **热备**。有多个直连地址时可启用。预先建立并定期刷新备用 QUIC 连接，验证对端设备身份，缩短故障切换时间。只有当前线路承载业务。切换时可能短暂重连。
- **探测与回切**。使用备用线路时，每隔 1–300 秒探测更高优先级地址。自动回切会等待 0–3600 秒后再次确认可用，0 表示首次成功即切换。关闭自动回切后，点已恢复线路旁的 **切换**。正常的热备连接还会定期续接。

### 三机互备

让 A、B、C 加入同一设备组。每台电脑都要能直接连接另外两台，且不依赖第三台转发。按下表在三台电脑上各配置两次 **自动灾备**。每条策略的首选地址都填写目标电脑的实际地址和端口。

| 在哪台配置 | 目标与备用中继 | 目标与备用中继 |
| --- | --- | --- |
| A | 到 B，备用 C | 到 C，备用 B |
| B | 到 A，备用 C | 到 C，备用 A |
| C | 到 A，备用 B | 到 B，备用 A |

确认图上三对设备均为直连，再逐台退出 Oink 或关机，检查其余两台是否仍可互控。每轮恢复三条直连后再测下一台。若两台之间的直连已不可用，此时再关掉它们依赖的中继，连接会中断。断电设备上的键盘、触控板等也会随之离线。

设置保存在本机 Oink 数据目录的 `link-policies.json` 中，兼容之前的单线配置。Windows 默认目录为 `%LOCALAPPDATA%\Oink`，macOS 为 `~/Library/Application Support/Oink`。本机出站网卡由系统路由决定。

## 贡献

本项目不接受没有上下文的 PR，因为没有人能对代码进行 Review。欢迎通过 [Issues](https://github.com/oinkvm/oink/issues) 提交一切问题反馈和功能请求，在反馈问题时，最好能带上你的设备环境、诊断数据、复现流程和 AI 排查结论。在真实环境中使用和反馈是对该项目的最大贡献。

## 常见问题

**Oink 是基于 Deskflow 或兼容 Deskflow 的吗？**\
不是。Oink 是完全从零开始的项目，使用自研的对等（非客户端-服务端）协议，不兼容其他软件 KVM。

**必须指定一台设备为控制端吗？**\
不必须。Oink 采用对等网络设计，连接在任何设备上的键鼠都可以用来控制其他设备。

**支持共享触摸板手势吗？**\
支持，但 Windows 触摸板未经过测试。

**支持跨操作系统的剪贴板共享和跨设备拖拽吗？**\
支持。剪贴板会在设备间自动同步，也可以直接将文字、图片、文件从一台设备拖拽到另一台设备，甚至直接拖进 Chrome 等应用内。

**个人或商业使用 Oink 需要购买许可吗？**\
不需要。Oink 是以 GPL-3.0-only（附带附加条款）发布的自由软件，可以用于任何个人或商业用途，无需申请额外许可。如果分发 Oink 或基于它修改的版本，必须以同一许可证提供完整源码，保留原作者署名和许可声明，并标明所做的修改；按附加条款，也不得以 Oink 的名义推广衍生产品。仅供自己使用的修改、不对外分发时，没有这些义务。

## 许可证

本项目以 [GPL-3.0-only](LICENSE) 许可证发布，并附有[附加条款](LICENSE-ADDITIONAL-TERMS.md)。
