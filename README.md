# BiliMusic

BiliMusic 是一款为个人自用和学习开发的非官方哔哩哔哩音频播放器。桌面端采用 GPUI 和 Rust，移动端使用 Flutter，双端共享 Rust 核心。

## 功能

- 搜索 B 站视频，或粘贴分享链接、BV 号，选择分 P 后收听音频。
- 管理播放队列和本机歌单，收藏曲目、查看本机播放历史、恢复上次的播放进度。
- 扫码登录 B 站后，在音乐库浏览自己创建的收藏夹、稍后再看和站内历史。收藏夹可整夹追加到队列，站内历史可按原分 P 和进度续播。
- 桌面端可打开本地音频，切换到迷你播放器，显示本地或手动关联的 LRC 歌词。macOS 和 Windows 上的迷你窗口支持置顶。
- 移动端支持系统媒体控件和主屏幕小组件。浅色、深色和跟随系统主题在双端均可用。

日常收听可以从「搜索」开始。B 站账号入口在「设置 → 哔哩哔哩账号」。在线音源的可用性以 B 站返回的访问权限为准。

## 下载与使用

从 [GitHub Releases](https://github.com/theonegis/BiliMusic/releases/latest) 下载适合设备的安装包。需要自行验证文件时，可以下载同一版本的 [SHA256SUMS.txt](https://github.com/theonegis/BiliMusic/releases/download/v0.1.0/SHA256SUMS.txt)。

| 平台 | 下载与安装 |
| --- | --- |
| macOS | [Apple Silicon DMG](https://github.com/theonegis/BiliMusic/releases/download/v0.1.0/bilimusic_0.1.0_macos_aarch64.dmg) · [Intel DMG](https://github.com/theonegis/BiliMusic/releases/download/v0.1.0/bilimusic_0.1.0_macos_x64.dmg)。打开 DMG 后将 BiliMusic 拖入「应用程序」。 |
| Windows x64 | [Windows 安装程序](https://github.com/theonegis/BiliMusic/releases/download/v0.1.0/bilimusic_0.1.0_windows_x64_setup.exe)。运行安装程序后，从开始菜单启动。 |
| Linux x64 | [Debian / Ubuntu DEB](https://github.com/theonegis/BiliMusic/releases/download/v0.1.0/bilimusic_0.1.0_linux_amd64.deb) · [Fedora 系 RPM](https://github.com/theonegis/BiliMusic/releases/download/v0.1.0/bilimusic_0.1.0_linux_x86_64.rpm)。可分别用 `sudo apt install ./文件名.deb` 或 `sudo dnf install ./文件名.rpm` 安装。 |
| Android | [通用 APK](https://github.com/theonegis/BiliMusic/releases/download/v0.1.0/bilimusic_0.1.0_android_universal.apk)，适用于 Android 7 及以上的 ARM64 或 x86_64 设备。下载后在手机上打开 APK，按系统提示允许当前来源安装。 |
| iOS | [使用 Xcode 自行签名安装](apps/mobile/README.md#ios-真机自行签名安装)，需要 Mac 和 iOS 15 或更高版本的设备。 |

macOS 安装包采用本地签名，Windows 安装程序未使用商业签名证书。首次启动遇到系统提示时，请先核对下载来源与校验值。macOS 可按 Apple 的说明为已验证的应用单独授权。 [Apple 支持](https://support.apple.com/zh-cn/102445)

## 从源码构建

可在 GitHub 仓库中选择 **Code → Download ZIP**，或克隆仓库。

```sh
git clone https://github.com/theonegis/BiliMusic.git
cd BiliMusic
```

桌面端使用 Rust 1.100 或更高版本。Windows 需要 MSVC 与 Windows SDK，macOS 需要 Xcode 命令行工具，Linux 的开发依赖见 [桌面构建工作流](.github/workflows/desktop-installers.yml)。在仓库根目录运行以下构建命令。

```sh
cargo build --release --locked -p bilimusic-desktop
```

macOS 可生成本机应用包。

```sh
apps/desktop/packaging/macos/package.sh target/release/bilimusic-desktop target/BiliMusic.app
```

Linux 可安装到当前用户的 `~/.local`。

```sh
apps/desktop/packaging/linux/install.sh target/release/bilimusic-desktop
```

Android 和 iOS 的 SDK、签名与小组件配置见 [移动端开发说明](apps/mobile/README.md)。

## 许可证

本项目采用与 [Aurora Dict](https://github.com/theonegis/Aurora-Dict) 相同的 [PolyForm Noncommercial License 1.0.0](LICENSE)。许可证允许其中定义的非商业用途，分发时须保留许可证和适用的署名声明。商业使用须另行取得权利人的书面授权。

感谢 [Biu](https://github.com/wood3n/biu) 提供功能和 B 站接入参考。BiliMusic 为独立项目，与哔哩哔哩无官方关联。
