use crate::UiLanguage;

/// Localizes application messages while preserving videos, song titles, and user-entered text.
pub fn localize_message(message: &str, language: UiLanguage) -> &str {
    MESSAGES
        .iter()
        .find(|&&(chinese, english)| message == chinese || message == english)
        .map_or(message, |&(chinese, english)| match language {
            UiLanguage::ZhCn => chinese,
            UiLanguage::En => english,
        })
}

const MESSAGES: &[(&str, &str)] = &[
    (
        "操作或请求参数无效",
        "Invalid action or request parameters.",
    ),
    (
        "歌单已变更，请重新打开",
        "Playlist changed. Please reopen it.",
    ),
    ("UP 主信息无效", "Invalid creator information."),
    (
        "关注或投稿列表不完整，请稍后重试",
        "Incomplete following or upload list. Please try again.",
    ),
    (
        "该 UP 主暂无可播放的投稿",
        "No playable uploads from this creator.",
    ),
    ("曲目信息无效", "Invalid track information."),
    (
        "收藏夹或页码无效",
        "Invalid favorites folder or page number.",
    ),
    (
        "哔哩哔哩返回的收藏夹列表不完整",
        "Bilibili returned an incomplete list of favorites folders.",
    ),
    (
        "此收藏夹不属于当前哔哩哔哩账号",
        "This favorites folder belongs to another Bilibili account.",
    ),
    (
        "哔哩哔哩返回的收藏夹内容不完整",
        "Bilibili returned an incomplete favorites folder.",
    ),
    (
        "哔哩哔哩返回的收藏夹分页不完整",
        "Bilibili did not return all pages of this favorites folder.",
    ),
    (
        "收藏夹分页重复，请刷新后重试",
        "Bilibili returned a duplicate page. Refresh the folder and try again.",
    ),
    (
        "收藏夹页数超出预期",
        "The favorites folder has more pages than expected.",
    ),
    (
        "哔哩哔哩登录状态已变更，请重新打开列表",
        "Your Bilibili session changed. Reopen the list.",
    ),
    (
        "哔哩哔哩未能完成登录，请重新扫码",
        "Bilibili could not complete sign-in. Scan the QR code again.",
    ),
    (
        "保存的登录已失效，请重新扫码",
        "Your saved session expired. Scan the QR code to sign in again.",
    ),
    ("扫码请求已取消", "QR code sign-in was canceled."),
    (
        "哔哩哔哩登录已过期，请重新扫码",
        "Your Bilibili session expired. Scan the QR code to sign in again.",
    ),
    (
        "请先登录哔哩哔哩账号",
        "Sign in to your Bilibili account first.",
    ),
    (
        "哔哩哔哩未返回有效扫码授权",
        "Bilibili did not return a valid QR code sign-in session.",
    ),
    (
        "哔哩哔哩暂时无法确认扫码结果",
        "Bilibili could not confirm the result of QR code sign-in.",
    ),
    (
        "哔哩哔哩返回的账号资料不完整",
        "Bilibili returned incomplete account information.",
    ),
    (
        "请输入 1 到 160 个字符的关键词",
        "Enter a search term of 1 to 160 characters.",
    ),
    (
        "请检查系统日期和时间",
        "Check the date and time on this device.",
    ),
    (
        "短链接未指向 B 站视频",
        "This short link does not point to a Bilibili video.",
    ),
    (
        "来源缺少有效的视频标识",
        "The source did not provide a valid video ID.",
    ),
    (
        "此条目没有可播放的 B 站视频",
        "There is no playable Bilibili video for this item.",
    ),
    (
        "此视频已变更或无法访问",
        "This video has changed or is unavailable.",
    ),
    (
        "本地音频应由设备直接打开",
        "Open local audio directly on this device.",
    ),
    (
        "暂时无法取得搜索参数，请稍后重试",
        "Search is temporarily unavailable. Try again later.",
    ),
    (
        "来源缺少视频分段 信息",
        "The source did not provide video segment information.",
    ),
    (
        "原视频分段 已无法访问",
        "The original video segment is no longer available.",
    ),
    (
        "哔哩哔哩返回的扫码地址无效",
        "Bilibili returned an invalid QR code sign-in address.",
    ),
    (
        "无法生成哔哩哔哩登录二维码",
        "Could not create a Bilibili sign-in QR code.",
    ),
    (
        "请输入 B 站视频链接、短链接或 视频编号（BV 号）",
        "Enter a Bilibili video link, short link, or BV video ID.",
    ),
    (
        "来源返回的数据超出预期大小",
        "The source returned more data than expected.",
    ),
    (
        "来源返回的数据格式异常",
        "The source returned data in an unexpected format.",
    ),
    (
        "当前内容需要访问权限",
        "Permission is required to access this content.",
    ),
    (
        "视频已下架或链接无效",
        "The video was removed or the link is invalid.",
    ),
    (
        "来源暂时不可用，请稍后重试",
        "The source is temporarily unavailable. Try again later.",
    ),
    ("来源缺少有效数据", "The source did not return valid data."),
    (
        "此视频有访问限制，请确认登录状态和所在地区",
        "This video is restricted. Check your sign-in status and region.",
    ),
    (
        "来源暂时无法提供内容，请稍后重试",
        "The source cannot provide this content right now. Try again later.",
    ),
    ("视频缺少标题", "The video is missing a title."),
    (
        "该视频没有可播放的分段",
        "This video has no playable segments.",
    ),
    (
        "该内容当前没有可用的音频流",
        "There is no audio stream available for this item.",
    ),
    (
        "该曲目暂时没有可播放的视频",
        "There is no playable video for this track.",
    ),
    (
        "歌词暂时无法获取，请稍后重试",
        "Could not load lyrics. Try again later.",
    ),
    (
        "这首歌没有可用的 B 站视频编号",
        "This track has no valid Bilibili video ID.",
    ),
    ("没有找到可缓存的音频", "No downloadable audio was found."),
    (
        "没有可缓存的音频",
        "There is no audio available to download.",
    ),
    (
        "音乐库暂时无法读取，请重启应用",
        "Could not read the music library. Restart the app.",
    ),
    (
        "要清理的曲目信息无效",
        "The track selected for removal is invalid.",
    ),
    (
        "音频缓存暂时不可用",
        "The audio cache is temporarily unavailable.",
    ),
    (
        "清理缓存失败，请稍后重试",
        "Could not clear the cache. Try again later.",
    ),
    (
        "这首歌没有可缓存的音频格式",
        "This track has no audio in a downloadable format.",
    ),
    (
        "音频暂时无法缓存，请稍后重试",
        "Could not save this track offline. Try again later.",
    ),
    (
        "歌曲超过单首缓存容量",
        "This track exceeds the maximum download size.",
    ),
    (
        "音频下载中断，请重试",
        "The audio download was interrupted. Try again.",
    ),
    (
        "收到的内容不是可播放的音频",
        "The downloaded file is not playable audio.",
    ),
    (
        "无法连接电脑，请确认设备在同一局域网、电脑同步已开启",
        "Could not connect to the computer. Connect both devices to the same network and enable sync on the computer.",
    ),
    (
        "配对码中的局域网地址无效",
        "The pairing code contains an invalid network address.",
    ),
    (
        "配对码中的证书无效",
        "The pairing code contains an invalid certificate.",
    ),
    (
        "电脑的配对证书已变化，请重新配对",
        "The computer's pairing certificate changed. Pair the devices again.",
    ),
    (
        "歌单数据过大，无法同步",
        "The playlist library is too large to sync.",
    ),
    (
        "收到的同步数据大小无效",
        "The received sync data has an invalid size.",
    ),
    (
        "无法读取收到的同步数据",
        "Could not read the received sync data.",
    ),
    (
        "未找到可用的局域网地址，请先连接 Wi-Fi 或有线网络",
        "No local network address is available. Connect to Wi-Fi or a wired network.",
    ),
    ("请先开启局域网同步", "Turn on local network sync first."),
    (
        "已达到配对设备数量上限，请先移除旧设备",
        "The paired device limit has been reached. Remove an old device first.",
    ),
    ("无法执行此同步操作", "This sync action is unavailable."),
    (
        "局域网同步暂时无法打开，请重试",
        "Could not start local network sync. Try again.",
    ),
    (
        "同步数据包含无效曲目",
        "The sync data contains an invalid track.",
    ),
    (
        "配对码已过期或已用过，请在电脑上生成新的配对码",
        "The pairing code expired or was already used. Generate a new code on the computer.",
    ),
    ("正在同步，请稍候", "Syncing. Please wait."),
    (
        "请在电脑上开启局域网同步",
        "Enable local network sync on your computer.",
    ),
    (
        "请先解除当前电脑的配对",
        "Unpair the current computer first.",
    ),
    (
        "设备名称长度应为 1 到 40 个字符",
        "The device name must be 1 to 40 characters long.",
    ),
    ("请先与电脑配对", "Pair with a computer first."),
    (
        "请将两台设备上的 BiliMusic 更新到相同版本",
        "Update BiliMusic on both devices to the same version.",
    ),
    (
        "配对码无效，请粘贴电脑上显示的完整配对码",
        "Invalid pairing code. Paste the complete code shown on your computer.",
    ),
    ("配对码格式无效", "The pairing code has an invalid format."),
    ("界面字体名称无效", "Invalid interface font name."),
    (
        "歌单中找不到这首曲目",
        "This track is missing from the playlist.",
    ),
    ("无法执行此播放操作", "This playback action is unavailable."),
    (
        "播放列表中找不到这首歌",
        "This track is missing from the play queue.",
    ),
    ("歌单不存在", "The playlist no longer exists."),
    (
        "请输入 1 到 80 个字符的歌单名称",
        "Enter a playlist name of 1 to 80 characters.",
    ),
    ("「喜欢」是内置歌单", "Liked Songs is a built-in playlist."),
    (
        "稍后再看列表无需翻页",
        "Watch Later has no additional pages.",
    ),
    (
        "历史记录分页位置无效",
        "Invalid position in the history list.",
    ),
    (
        "哔哩哔哩返回的列表格式异常",
        "Bilibili returned a list in an unexpected format.",
    ),
    (
        "配对已失效，请在两端解除配对后重新连接",
        "Pairing expired. Unpair on both devices and connect again.",
    ),
    (
        "无法连接哔哩哔哩，请检查网络后重试",
        "Could not connect to Bilibili. Check your network and try again.",
    ),
    (
        "哔哩哔哩暂时限制了此请求，请稍后重试",
        "Bilibili temporarily limited this request. Try again later.",
    ),
    (
        "音乐库由较新版本创建，请使用较新版本打开",
        "This library was created by a newer version of BiliMusic. Update the app to open it.",
    ),
    (
        "音乐库暂时不可用",
        "The music library is temporarily unavailable.",
    ),
    (
        "音乐库数据读取失败",
        "Could not read the music library data.",
    ),
    (
        "无法打开应用数据目录",
        "Could not open the app's data folder.",
    ),
    (
        "系统安全存储暂时不可用",
        "System secure storage is temporarily unavailable.",
    ),
];
