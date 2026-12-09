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

当前提供源代码。可在 GitHub 仓库中选择 **Code → Download ZIP**，或克隆仓库。安装包由下列方法在本机生成。

```sh
git clone https://github.com/theonegis/BiliMusic.git
cd BiliMusic
```

| 平台 | 安装方式 |
| --- | --- |
| macOS | 使用 Xcode 命令行工具和 Rust 编译，生成 `BiliMusic.app` 后双击打开，也可将它拖入「应用程序」文件夹。 |
| Windows | 安装 Rust 的 MSVC 工具链、Visual Studio C++ 构建工具、Windows SDK，再编译并运行 `target\release\bilimusic-desktop.exe`。 |
| Linux | 安装 Rust、Clang、pkg-config，以及 GPUI 所需的 X11/Wayland、XKB、字体、Vulkan 和 ALSA 开发库。编译后用项目脚本安装到 `~/.local`。 |
| Android | 在 macOS 或 Linux 上按 [移动端开发说明](apps/mobile/README.md#android) 生成 APK，再安装到 Android 7 或更高版本的设备。 |
| iOS | 使用 [移动端开发说明](apps/mobile/README.md#ios) 在 macOS 上通过 Xcode 运行模拟器，或完成开发签名后安装到 iOS 15 或更高版本的设备。 |

桌面端使用 Rust 1.100 或更高版本。在仓库根目录编译：

```sh
cargo build --release --locked -p bilimusic-desktop
```

macOS 打包：

```sh
apps/desktop/packaging/macos/package.sh target/release/bilimusic-desktop target/BiliMusic.app
```

Linux 安装到当前用户：

```sh
apps/desktop/packaging/linux/install.sh target/release/bilimusic-desktop
```

Android 和 iOS 的 SDK、签名与小组件配置见 [移动端开发说明](apps/mobile/README.md)。

## 许可证

本项目采用与 [Aurora Dict](https://github.com/theonegis/Aurora-Dict) 相同的 [PolyForm Noncommercial License 1.0.0](LICENSE)。许可证允许其中定义的非商业用途，分发时须保留许可证和适用的署名声明。商业使用须另行取得权利人的书面授权。

感谢 [Biu](https://github.com/wood3n/biu) 提供功能和 B 站接入参考。BiliMusic 为独立项目，与哔哩哔哩无官方关联。
