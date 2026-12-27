# BiliMusic 移动端

Flutter 提供发现、搜索、音乐库、设置和播放器。Pigeon 把 Flutter 命令发给原生播放会话，再经 C ABI 或 JNI 调用本仓 `crates/bilimusic-core`。iOS 使用 AVPlayer 与系统媒体控制，Android 使用 Media3 ExoPlayer、媒体前台服务和系统 MediaSession。两端由 Rust 保存本机歌单、队列和上次播放位置。

## 开发环境

- Flutter SDK 与 Rust。已用 Flutter 3.50、Dart 3.14 和 Rust 1.100 验证。
- iOS 使用 macOS 和 Xcode，最低 iOS 15。Android 使用 JDK 17、SDK Platform 36、NDK 28.2.13676358 和 CMake 3.22.1，最低 Android 7。
- 安装需要的 Rust 目标。正常 Flutter 构建会调用 Gradle 或 Xcode 自动构建 Rust 静态库，使用仓库根目录的 `Cargo.lock`。Flutter 会在首次 Android 构建时从 SDK 生成缺少的 Gradle 启动脚本和 wrapper jar。

在仓库根目录运行环境准备和 Dart 检查。

```sh
cd apps/mobile
flutter pub get
flutter analyze
flutter test
```

### iOS

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
flutter build ios --debug --simulator
flutter run -d <iOS-simulator-ID>
```

真实设备运行时，在 Xcode 的 Signing & Capabilities 中设置开发团队和可用的 Bundle Identifier。开发机本地签名设置按平台保留。Rust 静态库由 Xcode 构建阶段生成。

### 一键打包移动端

完成开发环境配置后，在仓库根目录运行以下命令。默认在 Mac 上同时构建两个平台，无需连接手机。

```sh
./apps/mobile/scripts/package-mobile.sh
```

只构建一个平台时，在命令后追加 `android` 或 `ios`。版本号和构建号取自 `apps/mobile/pubspec.yaml`。输出目录为 `apps/mobile/build/packages/<版本号>/`，重复构建同一版本会替换对应平台的安装包。

- Android 生成 ARM64 和 x86_64 通用 Release APK。默认使用本机 `~/.android/debug.keystore` 签名。请保留原证书以便覆盖安装。可通过 `ANDROID_HOME` 和 `ANDROID_BUILD_TOOLS` 指定 SDK 目录和构建工具版本，默认版本为 36.0.0。
- 自有发布证书可通过环境变量 `BILIMUSIC_KEYSTORE` 和 `BILIMUSIC_PASSWORD_FILE` 指定密钥库与密码文件的绝对路径，密钥别名为 `bilimusic-release`。请将这两个文件保存在仓库之外。
- iOS 生成未签名的 Release IPA，含小组件扩展。安装前需自行签名。如需直接部署到已配对的 iPhone，使用下方部署脚本。
- 本次产物的校验文件为 `SHA256SUMS-all.txt`、`SHA256SUMS-android.txt` 或 `SHA256SUMS-ios.txt`，在输出目录执行 `shasum -a 256 -c SHA256SUMS-all.txt` 可复核双平台构建。

### iOS 真机自行签名安装

已配置个人团队和 Rust iOS 目标后，解锁已配对的 iPhone，在最新源码根目录运行以下命令即可重新签名并覆盖安装。连接多台设备时，在命令末尾加上 `flutter devices` 显示的设备 ID。

```sh
./apps/mobile/scripts/deploy-iphone.sh
```

脚本自动选择唯一在线的 iOS 真机，构建 Release，分别检查安装与启动结果。它临时移除两个目标的 App Groups 权限，保留扩展和项目设置。此次安装的小组件无法同步播放状态。续签时请沿用原团队和 Bundle Identifier，保留手机上的应用数据。首次配置按下方步骤 1–3 操作，使用当前源码即可。需要完整小组件功能时请继续完成步骤 4–5。

1. 在 Mac 上安装 Xcode、Flutter 和 Rust。用 Xcode 打开「Settings → Accounts」，登录自己的 Apple 账号。保留小组件时，使用可注册 App Groups 的团队。 [Apple 真机运行说明](https://developer.apple.com/documentation/xcode/running-your-app-on-simulated-or-physical-devices)
2. 下载 [BiliMusic v0.4.0 源码](https://github.com/theonegis/BiliMusic/archive/refs/tags/v0.4.0.zip)，解压后进入项目根目录，生成 iOS 构建配置并打开工作区。

   ```sh
   cd apps/mobile
   rustup target add aarch64-apple-ios
   flutter pub get
   flutter build ios --debug --config-only --no-codesign
   open ios/Runner.xcworkspace
   ```

3. 在 Xcode 的项目设置中，给 `Runner` 和 `NowPlayingWidget` 选择同一个 Team，并勾选 **Automatically manage signing**。为 `Runner` 设置自己可用的 Bundle Identifier，例如 `com.example.bilimusic`，再将扩展设为 `com.example.bilimusic.NowPlayingWidget`。使用自己的域名或标识替换示例。
4. 两个目标都需要同一个已注册的 App Group。将项目级 Build Settings 中 Debug、Profile 和 Release 的 `BILIMUSIC_WIDGET_APP_GROUP` 改成该组标识，并在两个目标的 Signing & Capabilities 中使用同一组。 [Apple App Groups 说明](https://developer.apple.com/documentation/xcode/configuring-app-groups)
5. 连接 iPhone，在系统提示时信任 Mac 并启用开发者模式。在 Xcode 顶部选择 `Runner` 和对应的 iPhone，按 **Run** 构建并安装。首次安装后，按系统提示完成开发者信任。

如果个人团队无法为 App Groups 配置描述文件，可以只安装播放器。在 `Runner` 的 Build Phases 中，把 `NowPlayingWidget` 从 Target Dependencies 和 Embed App Extensions 移除，再移除 `Runner` 的 App Groups 能力与对应的 Code Signing Entitlements 设置，然后重新运行。这个配置提供主应用，主屏幕小组件需要第 4 步的团队配置。

### Android

在 macOS 或 Linux 上构建 Android 版。安装 SDK 和 Rust 目标后，在 `apps/mobile` 运行：

```sh
rustup target add aarch64-linux-android x86_64-linux-android
flutter build apk --debug --target-platform android-arm64,android-x64
adb install build/app/outputs/flutter-apk/app-debug.apk
```

调试 APK 输出到 `build/app/outputs/flutter-apk/app-debug.apk`，安装时使用模拟器或已启用 USB 调试的真机。当前发布签名需要单独配置。Gradle 通过 NDK 构建 JNI，Rust 目标支持 arm64 与 x86_64。

### 主屏幕小组件

在系统主屏幕的小组件列表中添加 BiliMusic。两端显示当前曲名、歌手和播放状态，点按曲目信息进入「正在播放」。Android 小组件还可直接播放或暂停。

iOS 使用 WidgetKit 扩展。真机签名时为 `Runner` 和 `NowPlayingWidget` 两个目标开通同一个 App Group，并将 Xcode 项目设置 `BILIMUSIC_WIDGET_APP_GROUP` 改为团队名下的组标识。项目默认值为 `group.cn.tzy.bilimusic`。更换应用 Bundle Identifier 时，扩展标识须使用相同前缀。

Android 使用 `AppWidgetProvider` 与 `RemoteViews`。播放和暂停按钮调用应用的原生媒体前台服务，延续设备上保存的播放列表。

### 修改 Pigeon 接口

在 `apps/mobile` 重新运行以下命令，同时提交 Dart、Swift 和 Kotlin 的生成文件。

```sh
dart run pigeon --input pigeons/mobile_api.dart
```

默认以访客访问 B 站内容。在「设置 → 哔哩哔哩账号」可以扫码登录或退出，音源访问以 B 站返回的账号权限为准。登录后，可在音乐库访问 B 站收藏夹、稍后再看和B 站观看历史。iOS 使用 Keychain 保存会话，Android 使用 Keystore 保护本机加密会话。
