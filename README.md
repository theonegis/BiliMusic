# BiliMusic

BiliMusic 是一款哔哩哔哩音频播放器。**非 B 站官方产品，仅供个人学习和交流。** 桌面端采用 GPUI 和 Rust，移动端使用 Flutter，双端共享 Rust 核心。

## 功能

- 搜索 B 站视频，或粘贴分享链接、视频编号（BV 号），选择视频分段后收听音频。
- 管理播放列表和本机歌单，收藏曲目、查看本机播放历史、恢复上次的播放进度。
- 扫码登录 B 站后，可在音乐库浏览自己的收藏夹、稍后再看和 B 站观看历史。可以一次添加整个收藏夹到播放列表，也可以从观看历史中按原视频分段和进度续播。
- 登录后，在「音乐库 → 我关注的 UP 主」选择「保存为歌单」。每个视频收录第一段，按投稿时间从新到旧排列。播放时后台检查新投稿，补到歌单顶部，保留本次播放顺序。默认只保存曲目信息，不下载音频。
- 手机和电脑可在同一局域网配对，双向同步本机歌单、「喜欢」和播放列表中的 B 站曲目。
- 桌面端可播放本地音频。点击播放栏左侧的封面可打开歌词页，当前歌词会随进度滚动。播放 B 站歌曲时，歌词页会尝试自动匹配歌词。已导入的 `.lrc` 文件优先显示，本地歌曲也会自动读取同名歌词文件。歌词与视频可在同一播放界面切换。macOS 和 Windows 上的迷你播放器支持置顶。
- 桌面和手机可从歌曲菜单缓存音频，在「音乐库 → 已缓存」离线播放，或勾选曲目后清理缓存。
- 桌面和手机都支持简体中文与 English。可选择浅色、深色或跟随系统，并在「设置 → 外观」独立选择九种主题色。桌面端也可选择界面字体。
- 移动端支持系统媒体控件和主屏幕小组件。

日常收听可以从「搜索」开始。B 站账号入口在「设置 → 哔哩哔哩账号」。可以播放哪些视频，由 B 站的访问权限决定。

桌面端将 B 站登录保存在当前用户的 BiliMusic 数据目录，退出登录时删除保存的登录。升级时可静默读取的旧登录会自动沿用。需要系统授权时，可以在「哔哩哔哩账号」点击「登录哔哩哔哩」继续。登录失效后可重新扫码。

桌面歌词页和迷你播放器会向 LRCLIB 查询歌名，并在本机核对歌手线索和时长。找到的带时间轴歌词会缓存在本机。 [LRCLIB](https://lrclib.net/docs)

### 手机与电脑同步

1. 让两台设备接入同一局域网。在电脑上打开「设置 → 局域网同步」，开启同步并生成配对码。配对码可使用一次，五分钟后失效。
2. 在手机上打开同一设置项，输入设备名称并粘贴配对码。iPhone 首次询问时，请允许访问本地网络。
3. 配对后会合并两台设备已有的曲目，同名歌单会合并。电脑保持开启时，手机在前台会定期同步，也可以点「立即同步」。可以在电脑或手机上解除配对。电脑的局域网地址变化后，需要重新配对。

同步通过局域网加密传输。B 站登录信息、本地音频文件、播放进度、播放历史、歌词和主题设置保存在各自设备上。同步无需登录 B 站。

## 下载与使用

从 [GitHub Releases](https://github.com/theonegis/BiliMusic/releases) 下载适合设备的安装包。桌面和移动端最新版本均为 v0.4.0。各版本的 Release 页面提供 SHA256SUMS.txt。

| 平台 | 下载与安装 |
| --- | --- |
| macOS | [Apple Silicon DMG](https://github.com/theonegis/BiliMusic/releases/download/v0.4.0/bilimusic_0.4.0_macos_aarch64.dmg) · [Intel DMG](https://github.com/theonegis/BiliMusic/releases/download/v0.4.0/bilimusic_0.4.0_macos_x64.dmg)。打开 DMG 后将 BiliMusic 拖入「应用程序」。 |
| Windows x64 | [Windows 安装程序](https://github.com/theonegis/BiliMusic/releases/download/v0.4.0/bilimusic_0.4.0_windows_x64_setup.exe)。运行安装程序后，从开始菜单启动。 |
| Linux x64 | [Debian / Ubuntu DEB](https://github.com/theonegis/BiliMusic/releases/download/v0.4.0/bilimusic_0.4.0_linux_amd64.deb) · [Fedora 系 RPM](https://github.com/theonegis/BiliMusic/releases/download/v0.4.0/bilimusic_0.4.0_linux_x86_64.rpm)。可分别用 `sudo apt install ./文件名.deb` 或 `sudo dnf install ./文件名.rpm` 安装。 |
| Android | [v0.4.0 通用 APK](https://github.com/theonegis/BiliMusic/releases/download/v0.4.0/bilimusic_0.4.0_android_universal.apk)，适用于 Android 7 及以上的 ARM64 或 x86_64 设备。下载后在手机上打开 APK，按系统提示允许当前来源安装。此包采用 Release 编译和本机 Android 调试证书签名，覆盖安装需要与旧版签名一致，请先备份本地数据。 |
| iOS | [v0.4.0 未签名 IPA](https://github.com/theonegis/BiliMusic/releases/download/v0.4.0/bilimusic_0.4.0_ios_unsigned.ipa) · [使用 Xcode 自行签名安装](apps/mobile/README.md#ios-真机自行签名安装)。IPA 需要使用自己的 Apple 账号重新签名后安装，需要 Mac 和 iOS 15 或更高版本的设备。 |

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

在 Mac 上执行 `./apps/mobile/scripts/package-mobile.sh` 可同时生成 Android APK 和未签名 iOS IPA。[打包说明](apps/mobile/README.md#一键打包移动端)。Android 和 iOS 的 SDK、签名与小组件配置见 [移动端开发说明](apps/mobile/README.md)。

## 许可证

本项目采用与 [Aurora Dict](https://github.com/theonegis/Aurora-Dict) 相同的 [PolyForm Noncommercial License 1.0.0](LICENSE)。许可证允许其中定义的非商业用途，分发时须保留许可证和适用的署名声明。商业使用须另行取得权利人的书面授权。

感谢 [Biu](https://github.com/wood3n/biu) 提供功能和 B 站接入参考。BiliMusic 为独立项目，与哔哩哔哩无官方关联。

随源码分发的第三方组件沿用各自的许可证。用于兼容 GPUI 的 xattr 源码附有原始许可证。 [xattr](crates/vendor/xattr)
