import 'package:flutter/widgets.dart';

enum UiLanguage {
  simplifiedChinese('zh_cn', Locale('zh', 'CN'), '简体中文'),
  english('en', Locale('en'), 'English');

  const UiLanguage(this.id, this.locale, this.label);

  final String id;
  final Locale locale;
  final String label;

  static UiLanguage fromId(Object? id) =>
      id == english.id ? english : simplifiedChinese;

  static UiLanguage of(BuildContext context) =>
      Localizations.localeOf(context).languageCode == 'en'
      ? english
      : simplifiedChinese;

  String text(String chinese, String english) =>
      this == UiLanguage.english ? english : chinese;
}

extension UiText on BuildContext {
  String tr(String chinese, String english) =>
      UiLanguage.of(this).text(chinese, english);

  String trackCount(int count) =>
      tr('$count 首曲目', '$count ${count == 1 ? 'track' : 'tracks'}');

  String serviceError(String message) => message
      .split('\n')
      .map((line) => tr(line, _nativeServiceErrors[line] ?? line))
      .join('\n');
}

// Host-side fallback errors can arrive before the Rust service returns data.
const _nativeServiceErrors = {
  '该视频没有可播放的分段': 'This video has no playable segments.',
  '播放状态响应无效': 'Invalid playback status response.',
  '播放服务请求失败': 'The playback service request failed.',
  '播放服务请求无效': 'Invalid playback service request.',
  'Rust 播放服务没有响应': 'The playback service did not respond.',
  'Rust 播放服务响应无效': 'Invalid playback service response.',
  '无法打开本机音乐库': 'Unable to open the local music library.',
  '当前曲目已切换': 'The current track has changed.',
  '没有可用的音轨': 'No audio track is available.',
  '无法播放该音频文件': 'Unable to play this audio file.',
  '音频流暂时无法播放，请重试': 'The audio stream is unavailable. Try again.',
  '播放列表中没有后续可播放的曲目': 'There are no more playable tracks in the queue.',
  '无法启用系统音频会话': 'Unable to start the system audio session.',
  '暂时无法使用本机账号服务': 'The local account service is unavailable.',
  '请先退出当前哔哩哔哩登录': 'Sign out of your current Bilibili account first.',
  '无法清除本机登录凭据，请重试':
      'Unable to remove the saved sign-in credentials. Try again.',
  '请回到应用开始播放': 'Open the app to start playback.',
  '无法启用系统媒体播放服务': 'Unable to start the system media playback service.',
};
