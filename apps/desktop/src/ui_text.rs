use bilimusic_core::UiLanguage;

pub(crate) fn tr<'a>(language: UiLanguage, chinese: &'a str, english: &'a str) -> &'a str {
    match language {
        UiLanguage::ZhCn => chinese,
        UiLanguage::En => english,
    }
}

macro_rules! tr_format {
    ($language:expr, $chinese:literal, $english:literal $(, $arg:expr)* $(,)?) => {
        match $language {
            bilimusic_core::UiLanguage::ZhCn => format!($chinese $(, $arg)*),
            bilimusic_core::UiLanguage::En => format!($english $(, $arg)*),
        }
    };
}

pub(crate) use tr_format;

pub(crate) fn search_placeholder(language: UiLanguage) -> &'static str {
    tr(
        language,
        "搜索音乐或粘贴链接",
        "Search music or paste a link",
    )
}

pub(crate) fn playlist_placeholder(language: UiLanguage) -> &'static str {
    tr(language, "歌单名称", "Playlist name")
}

/// Translate messages from desktop workers when shown, including ones received before a language change.
pub(crate) fn message(language: UiLanguage, message: &str) -> &str {
    if language == UiLanguage::ZhCn {
        return bilimusic_core::localize_message(message, language);
    }
    match message {
        "无法保存窗口关闭设置。" => "Could not save the window close preference.",
        "无法读取播放器数据。" => "Could not read player data.",
        "播放器未返回当前操作的数据。" => {
            "The player returned no data for this operation."
        }
        "系统未能恢复迷你播放器置顶。" => {
            "The system could not restore the Mini Player’s pinned state."
        }
        "无法切换播放器窗口。" => "Could not switch player windows.",
        "系统未能更改迷你播放器置顶状态。" => {
            "The system could not pin or unpin the Mini Player."
        }
        "请先选择需要关联歌词的曲目。" => "Select a track before importing lyrics.",
        "无法打开歌词文件选择器。" => "Could not open the lyrics file picker.",
        "输入曲名、UP 主、视频编号（BV 号）或 B 站视频链接。" => {
            "Enter a track name, uploader, BV number, or Bilibili video link."
        }
        "无法打开文件选择器。" => "Could not open the file picker.",
        "请输入歌单名称。" => "Enter a playlist name.",
        "配对码已复制，请在手机上打开「局域网同步」并粘贴。" => {
            "Code copied. Open Local Network Sync on your phone and paste the code."
        }
        "播放器不支持这种音频格式。" => "This audio format is unsupported.",
        "找不到这个音频文件。" => "Could not find this audio file.",
        "本地音频不可访问，请重新选择文件。" => {
            "Could not read the audio file. Select it again."
        }
        "无法初始化音频连接。" => "Could not start the audio connection.",
        "已取消加载。" => "Loading canceled.",
        "本机音频缓存不可用。" => "The local audio cache is unavailable.",
        "音频链接无效。" => "The audio link is invalid.",
        "音频来源须使用 HTTPS。" => "The audio source must use HTTPS.",
        "音频载入失败，请检查网络后重试。" => {
            "Could not load audio. Check your connection and try again."
        }
        "音频链接已经失效。" => "The audio link has expired.",
        "音频来源暂不可用。" => "The audio source is temporarily unavailable.",
        "音频超出本次播放的缓冲容量。" => {
            "This audio exceeds the playback buffer limit."
        }
        "音频下载中断，请重试。" => "The audio download was interrupted. Try again.",
        "无法开启系统的音频输出设备。" => "Could not open the system audio output.",
        "无法启动当前音频设备。" => "Could not start the current audio device.",
        "这段音频无法跳到所选位置。" => {
            "This audio cannot seek to the selected position."
        }
        "音频解码中断，请重试。" => "Audio decoding stopped. Try again.",
        "视频暂时无法播放。" => "This video is temporarily unavailable.",
        "二维码已过期，请重新获取。" => "This QR code expired. Request a new code.",
        "无法显示登录二维码，请重新获取。" => {
            "Could not display the QR code. Request a new code."
        }
        "扫码已结束，请重新获取二维码。" => {
            "The sign-in attempt ended. Request a new QR code."
        }
        "暂时无法检查扫码状态，正在重试。" => {
            "Could not check QR sign-in status. Retrying…"
        }
        "请选择 .lrc 歌词文件。" => "Select an .lrc lyrics file.",
        "找不到选中的歌词文件。" => "Could not find the selected lyrics file.",
        "歌词文件转换后超过 1 MB。" => "The converted lyrics file exceeds 1 MB.",
        "无法找到歌词文件夹。" => "Could not find the lyrics folder.",
        "无法创建本机歌词目录。" => "Could not create the local lyrics folder.",
        "无法保存当前曲目的歌词。" => "Could not save lyrics for this track.",
        "无法读取歌词文件。" => "Could not read the lyrics file.",
        "歌词文件超过 1 MB。" => "The lyrics file exceeds 1 MB.",
        "请使用 UTF-8 或 UTF-16 编码的歌词文件（.lrc）。" => {
            "Use an .lrc file encoded in UTF-8 or UTF-16."
        }
        "歌词文件缺少歌词文字或每句对应的时间。" => {
            "The lyrics file is missing text or timestamps."
        }
        _ => bilimusic_core::localize_message(message, language),
    }
}
