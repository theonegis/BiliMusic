import 'dart:async';
import 'dart:ui' show FontFeature, ImageFilter;

import 'package:flutter/services.dart'
    show
        MethodChannel,
        MissingPluginException,
        PlatformException,
        StandardMessageCodec,
        SystemChrome,
        SystemUiMode,
        SystemUiOverlayStyle;
import 'package:flutter_hooks/flutter_hooks.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:shadcn_ui/shadcn_ui.dart' show ShadDecoration, ShadInput;
import 'package:signals_flutter/signals_flutter.dart';
import 'package:url_launcher/url_launcher.dart';

import 'music_controller.dart';
import 'ui_language.dart';

part 'mobile_style.dart';
part 'mobile_player.dart';
part 'mobile_playback_stage.dart';
part 'mobile_sheets.dart';
part 'mobile_account.dart';
part 'mobile_remote_library.dart';
part 'mobile_lan_sync.dart';
part 'mobile_audio_cache.dart';

enum _MobileTab {
  home,
  queue,
  library;

  String title(BuildContext context) => switch (this) {
    home => context.tr('首页', 'Home'),
    queue => context.tr('播放列表', 'Queue'),
    library => context.tr('音乐库', 'Library'),
  };
}

class MobileShell extends StatelessWidget {
  const MobileShell({super.key, required this.controller, required this.shell});

  final MusicController controller;
  final StatefulNavigationShell shell;

  @override
  Widget build(BuildContext context) {
    final light = Theme.of(context).brightness == Brightness.light;
    final tab = _MobileTab.values[shell.currentIndex];
    return _Atmosphere(
      child: Scaffold(
        backgroundColor: Colors.transparent,
        body: SafeArea(
          bottom: false,
          child: Column(
            children: [
              Padding(
                padding: _pageInsets(context, top: 4, bottom: 7),
                child: Row(
                  children: [
                    SizedBox.square(
                      dimension: 34,
                      child: Center(
                        child: Image.asset(
                          'assets/branding/bilimusic-mark.png',
                          width: 28,
                          height: 30,
                          color: light ? const Color(0xff0c666e) : null,
                          excludeFromSemantics: true,
                        ),
                      ),
                    ),
                    const SizedBox(width: 9),
                    Expanded(
                      child: Text(
                        tab.title(context),
                        overflow: TextOverflow.ellipsis,
                        style: Theme.of(context).textTheme.titleMedium
                            ?.copyWith(
                              fontWeight: FontWeight.w800,
                              letterSpacing: -.38,
                            ),
                      ),
                    ),
                    if (tab == _MobileTab.queue) _QueueActions(controller),
                    if (tab == _MobileTab.library)
                      _IconControl(
                        label: context.tr('新建歌单', 'New playlist'),
                        onPressed: () => _editPlaylist(context, controller),
                        icon: Icons.add_rounded,
                      ),
                    _IconControl(
                      label: context.tr('设置', 'Settings'),
                      onPressed: () => context.push('/settings'),
                      icon: Icons.tune_rounded,
                    ),
                  ],
                ),
              ),
              Expanded(child: shell),
            ],
          ),
        ),
        bottomNavigationBar: SignalBuilder(
          builder: (context) {
            final state = controller.snapshot.value;
            final current = state.current;
            if (MediaQuery.viewInsetsOf(context).bottom > 0) {
              return const SizedBox.shrink();
            }
            final gutter = _gutter(context);
            final isIOS = Theme.of(context).platform == TargetPlatform.iOS;
            // Use the upper part of the iOS bottom inset while clearing the home indicator.
            final bottomGap = isIOS
                ? MediaQuery.paddingOf(context).bottom
                      .clamp(2.0, 18.0)
                      .toDouble()
                : 2.0;
            return SafeArea(
              top: false,
              bottom: !isIOS,
              child: Padding(
                padding: EdgeInsets.fromLTRB(gutter, 4, gutter, bottomGap),
                child: SurfacePanel(
                  radius: 22,
                  glass: true,
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      if (current != null) ...[
                        _MiniPlayer(controller, current),
                      ] else if (state.queue.isNotEmpty) ...[
                        ListTile(
                          contentPadding: const EdgeInsets.fromLTRB(
                            12,
                            0,
                            8,
                            0,
                          ),
                          leading: const _IconTile(Icons.queue_music_rounded),
                          title: Text(context.tr('待播放', 'Up next')),
                          trailing: _IconControl(
                            label: context.tr('播放第一首', 'Play the first track'),
                            icon: Icons.play_arrow_rounded,
                            selected: true,
                            onPressed: () => controller.command('play'),
                          ),
                        ),
                        const _TrackDivider(),
                      ],
                      _NavigationDock(
                        index: shell.currentIndex,
                        select: shell.goBranch,
                      ),
                    ],
                  ),
                ),
              ),
            );
          },
        ),
      ),
    );
  }
}

class _NavigationDock extends StatelessWidget {
  const _NavigationDock({required this.index, required this.select});

  final int index;
  final ValueChanged<int> select;

  @override
  Widget build(BuildContext context) {
    const icons = [
      (Icons.home_outlined, Icons.home_rounded),
      (Icons.queue_music_rounded, Icons.queue_music_rounded),
      (Icons.library_music_outlined, Icons.library_music),
    ];
    final colors = _colors(context);
    return Padding(
      padding: const EdgeInsets.all(4),
      child: Row(
        children: [
          for (
            var destination = 0;
            destination < _MobileTab.values.length;
            ++destination
          )
            Expanded(
              child: Semantics(
                key: destination == 1 ? const ValueKey('queue-tab') : null,
                button: true,
                selected: index == destination,
                child: Ink(
                  decoration: index == destination
                      ? BoxDecoration(
                          color: colors.primaryContainer,
                          borderRadius: BorderRadius.circular(17),
                        )
                      : null,
                  child: InkWell(
                    borderRadius: BorderRadius.circular(17),
                    onTap: () => select(destination),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        horizontal: 5,
                        vertical: 7,
                      ),
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          ExcludeSemantics(
                            child: Icon(
                              index == destination
                                  ? icons[destination].$2
                                  : icons[destination].$1,
                              size: 21,
                              color: index == destination
                                  ? colors.primary
                                  : colors.onSurfaceVariant,
                            ),
                          ),
                          const SizedBox(height: 2),
                          Text(
                            _MobileTab.values[destination].title(context),
                            textAlign: TextAlign.center,
                            style: TextStyle(
                              color: index == destination
                                  ? colors.primary
                                  : colors.onSurfaceVariant,
                              fontSize: 11,
                              height: 1.2,
                              fontWeight: index == destination
                                  ? FontWeight.w700
                                  : FontWeight.w600,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

class _MiniPlayer extends StatelessWidget {
  const _MiniPlayer(this.controller, this.entry);

  final MusicController controller;
  final QueueEntry entry;

  @override
  Widget build(BuildContext context) {
    final track = entry.track;
    final colors = _colors(context);
    final mode = controller.snapshot.value.mode;
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        Padding(
          padding: const EdgeInsets.only(right: 5),
          child: Row(
            children: [
              Expanded(
                child: Tooltip(
                  message: context.tr('打开正在播放', 'Open now playing'),
                  child: InkWell(
                    onTap: () => context.push('/playing'),
                    child: Padding(
                      padding: const EdgeInsets.fromLTRB(10, 8, 4, 8),
                      child: Row(
                        children: [
                          CoverArt(track.cover, size: 42),
                          const SizedBox(width: 10),
                          Expanded(child: _TrackLabel(track)),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
              _PlayButton(controller, large: false),
              IconButton(
                tooltip: _playModeLabel(context, mode),
                color: colors.primary,
                onPressed: controller.cycleMode,
                icon: Icon(_playModeIcon(mode), size: 23),
              ),
            ],
          ),
        ),
        SignalBuilder(
          builder: (context) => LinearProgressIndicator(
            minHeight: 3,
            value: track.duration <= 0
                ? 0
                : (controller.position.value / track.duration).clamp(0, 1),
          ),
        ),
      ],
    );
  }
}

class HomePage extends StatelessWidget {
  const HomePage(this.controller, {super.key});

  final MusicController controller;

  @override
  Widget build(BuildContext context) => SignalBuilder(
    builder: (context) {
      final state = controller.snapshot.value;
      final track = state.current?.track;
      final colors = _colors(context);
      final playlist = track == null
          ? null
          : state.playlists
                .where((list) => list.id != 1 && list.tracks.any(track.sameAs))
                .firstOrNull;
      final playing = controller.status.value == 'playing';
      return ListView(
        padding: _pageInsets(context),
        children: [
          SurfacePanel(
            radius: 15,
            child: ListTile(
              contentPadding: const EdgeInsets.symmetric(horizontal: 14),
              minTileHeight: 51,
              leading: Icon(
                Icons.search_rounded,
                color: colors.primary,
                size: 21,
              ),
              title: Text(
                context.tr('搜索音乐或粘贴链接', 'Search music or paste a link'),
                style: TextStyle(
                  color: colors.onSurfaceVariant,
                  fontWeight: FontWeight.w600,
                ),
              ),
              trailing: Icon(
                Icons.arrow_forward_rounded,
                color: colors.primary,
                size: 19,
              ),
              onTap: () => context.push('/search'),
            ),
          ),
          const SizedBox(height: 16),
          if (controller.loading.value)
            const LinearProgressIndicator()
          else if (track == null)
            _HomeHero(
              title: context.tr('开始听歌', 'Start listening'),
              detail: context.tr(
                '搜索播放列表和 B 站，或粘贴视频链接。',
                'Search your queue and Bilibili, or paste a video link.',
              ),
              icon: Icons.search_rounded,
              action: context.tr('搜索音乐', 'Search music'),
              onPressed: () => context.push('/search'),
            )
          else
            _HomeHero(
              title: playlist?.name ?? track.title,
              detail: [
                if (playlist != null) track.title,
                track.artist,
              ].where((part) => part.isNotEmpty).join(' · '),
              cover: track.cover,
              icon: playing
                  ? Icons.music_note_rounded
                  : Icons.play_arrow_rounded,
              action: playing
                  ? (playlist == null
                        ? context.tr('正在播放', 'Now playing')
                        : context.tr('查看歌单', 'View playlist'))
                  : context.tr('继续播放', 'Resume playback'),
              onPressed: playing
                  ? () => playlist == null
                        ? context.push('/playing')
                        : showPlaylist(context, controller, playlist.id)
                  : () => controller.command('play'),
            ),
          if (controller.error.value case final message?) ...[
            const SizedBox(height: 12),
            _ErrorPanel(
              message,
              retry: controller.loading.value
                  ? null
                  : controller.status.value == 'error'
                  ? () => controller.command('play')
                  : controller.initialize,
            ),
          ],
          const SizedBox(height: 21),
          Row(
            children: [
              Expanded(
                child: Text(
                  context.tr('最近播放', 'Recently played'),
                  style: Theme.of(context).textTheme.titleLarge,
                ),
              ),
              if (state.history.isNotEmpty)
                TextButton(
                  onPressed: () => showHistory(context, controller),
                  child: Text(context.tr('查看全部', 'See all')),
                ),
            ],
          ),
          const SizedBox(height: 8),
          if (state.history.isEmpty)
            _EmptyCard(
              icon: Icons.history_rounded,
              message: context.tr(
                '收听过的曲目会显示在这里。',
                'Tracks you listen to will appear here.',
              ),
            )
          else
            SurfacePanel(
              child: Column(
                children: [
                  for (final (index, track)
                      in state.history.take(3).indexed) ...[
                    if (index > 0) const _TrackDivider(),
                    TrackRow(
                      track,
                      onTap: () => controller.play(track),
                      onMore: () =>
                          showTrackActions(context, controller, track),
                    ),
                  ],
                ],
              ),
            ),
        ],
      );
    },
  );
}

class _HomeHero extends StatelessWidget {
  const _HomeHero({
    required this.title,
    required this.detail,
    required this.icon,
    required this.action,
    required this.onPressed,
    this.cover,
  });

  final String title;
  final String detail;
  final String? cover;
  final IconData icon;
  final String action;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    final colors = _colors(context);
    final hasTrack = cover != null;
    final highContrast = MediaQuery.highContrastOf(context);
    return SurfacePanel(
      radius: 24,
      color: colors.primaryContainer,
      gradient: _featureGradient(context),
      floating: true,
      child: LayoutBuilder(
        builder: (context, constraints) {
          final roomForArt =
              MediaQuery.textScalerOf(context).scale(14) < 21 &&
              constraints.maxWidth >= 258;
          final artSize = (constraints.maxWidth * .35).clamp(88.0, 126.0);
          return Stack(
            alignment: Alignment.centerRight,
            children: [
              if (roomForArt && !highContrast)
                Positioned.fill(
                  child: DecoratedBox(
                    decoration: BoxDecoration(
                      gradient: RadialGradient(
                        center: const Alignment(.83, -.24),
                        radius: .76,
                        colors: _isLight(context)
                            ? const [Color(0xffa9d8dc), Color(0x00d2eeea)]
                            : const [Color(0xff295b65), Color(0x00295b65)],
                      ),
                    ),
                  ),
                ),
              Padding(
                padding: const EdgeInsets.all(16),
                child: Row(
                  children: [
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          if (hasTrack) ...[
                            Text(
                              context.tr('继续收听', 'Continue listening'),
                              style: TextStyle(
                                color: colors.primary,
                                fontSize: 13,
                                fontWeight: FontWeight.w700,
                              ),
                            ),
                            const SizedBox(height: 6),
                          ],
                          Text(
                            title,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                            style: Theme.of(context).textTheme.headlineSmall,
                          ),
                          const SizedBox(height: 6),
                          if (detail.isNotEmpty)
                            Text(
                              detail,
                              maxLines: 3,
                              overflow: TextOverflow.ellipsis,
                              style: TextStyle(
                                height: 1.42,
                                color: colors.onSurfaceVariant,
                              ),
                            ),
                          const SizedBox(height: 11),
                          _PrimaryAction(
                            icon: icon,
                            label: action,
                            onPressed: onPressed,
                          ),
                        ],
                      ),
                    ),
                    if (roomForArt) ...[
                      const SizedBox(width: 12),
                      if (hasTrack)
                        CoverArt(cover!, size: artSize, radius: 18, lit: true)
                      else
                        _RecordMark(size: artSize),
                    ],
                  ],
                ),
              ),
            ],
          );
        },
      ),
    );
  }
}

class _TrackDivider extends StatelessWidget {
  const _TrackDivider();

  @override
  Widget build(BuildContext context) => Divider(
    indent: 12,
    endIndent: 12,
    height: 1,
    color: _colors(context).outlineVariant,
  );
}

class SearchPage extends HookWidget {
  const SearchPage(this.controller, {super.key});

  final MusicController controller;

  @override
  Widget build(BuildContext context) {
    final field = useTextEditingController(text: controller.query.value);
    final focus = useFocusNode();
    final focused = useListenableSelector(focus, () => focus.hasFocus);
    final generation = useRef(0);
    final opening = useState(false);
    final detailError = useState<String?>(null);

    Future<void> open(String input, {Track? playResult}) async {
      final request = ++generation.value;
      opening.value = true;
      detailError.value = null;
      try {
        if (playResult == null) {
          final detail = await controller.detail(input);
          if (context.mounted && request == generation.value) {
            opening.value = false;
            await showDetail(context, controller, detail);
          }
        } else {
          final track = await controller.resolveSearchTrack(playResult);
          if (!context.mounted || request != generation.value) return;
          final played = await controller.play(track);
          if (!played && context.mounted && request == generation.value) {
            detailError.value = controller.error.value;
          }
        }
      } catch (failure) {
        if (context.mounted && request == generation.value) {
          detailError.value = failure.toString();
        }
      } finally {
        if (context.mounted && request == generation.value) {
          opening.value = false;
        }
      }
    }

    Future<void> addResult(Track result) async {
      try {
        final track = await controller.resolveSearchTrack(result);
        final added = await controller.addToQueue(track);
        if (!added && context.mounted) {
          detailError.value = controller.error.value;
        }
      } catch (failure) {
        if (context.mounted) detailError.value = failure.toString();
      }
    }

    Future<void> submit(String value) {
      FocusScope.of(context).unfocus();
      ++generation.value;
      opening.value = false;
      detailError.value = null;
      return controller.search(value, openLink: open);
    }

    final searchContent = SignalBuilder(
      builder: (context) {
        final queued = controller.queueResults.value;
        final results = controller.results.value;
        final colors = _colors(context);
        final message = detailError.value ?? controller.resultError.value;
        Widget resultRow(
          Track track,
          VoidCallback onTap, {
          bool online = false,
        }) => TrackRow(
          track,
          onTap: onTap,
          action: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (track.canCacheAudio)
                _CacheAudioButton(
                  status: controller.audioCacheStatus(track),
                  onPressed: () =>
                      _cacheAudioWithFeedback(context, controller, track),
                ),
              if (online)
                PopupMenuButton<bool>(
                  tooltip: context.tr('曲目操作', 'Track actions'),
                  onSelected: (add) =>
                      add ? addResult(track) : open(track.bvid),
                  itemBuilder: (context) => [
                    PopupMenuItem(
                      value: true,
                      child: Text(context.tr('加入播放列表', 'Add to queue')),
                    ),
                    PopupMenuItem(
                      value: false,
                      child: Text(context.tr('查看分段', 'View parts')),
                    ),
                  ],
                ),
            ],
          ),
        );

        return ListView(
          padding: _pageInsets(context, top: 8),
          children: [
            SurfacePanel(
              radius: 15,
              emphasized: focused,
              child: ShadInput(
                controller: field,
                focusNode: focus,
                decoration: ShadDecoration.none,
                cursorColor: colors.primary,
                padding: const EdgeInsets.fromLTRB(14, 0, 3, 0),
                placeholder: Text(
                  context.tr('搜索音乐或粘贴链接', 'Search music or paste a link'),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
                placeholderStyle: TextStyle(
                  color: colors.onSurfaceVariant,
                  fontWeight: FontWeight.w600,
                ),
                style: TextStyle(color: colors.onSurface),
                leading: Icon(
                  Icons.search_rounded,
                  color: colors.primary,
                  size: 21,
                ),
                minLines: 1,
                autocorrect: false,
                textInputAction: TextInputAction.search,
                onSubmitted: submit,
                trailing: IconButton(
                  tooltip: context.tr('提交搜索', 'Submit search'),
                  color: colors.primary,
                  onPressed: () => submit(field.text),
                  icon: const Icon(Icons.arrow_forward_rounded, size: 20),
                ),
              ),
            ),
            const SizedBox(height: 14),
            if (opening.value || controller.searching.value)
              const LinearProgressIndicator(),
            if (message != null)
              _ErrorPanel(message, retry: () => submit(field.text)),
            if (queued.isEmpty &&
                results.isEmpty &&
                message == null &&
                !controller.searching.value &&
                !opening.value)
              _EmptyCard(
                icon: Icons.travel_explore_rounded,
                message: controller.query.value.isEmpty
                    ? context.tr(
                        '输入歌名、歌手或 B 站视频链接。',
                        'Enter a track title, artist, or Bilibili video link.',
                      )
                    : context.tr('没有找到符合条件的内容。', 'No results found.'),
              ),
            if (queued.isNotEmpty || results.isNotEmpty) ...[
              Text(
                queued.isNotEmpty
                    ? context.tr('播放列表中的歌曲', 'Matches in your queue')
                    : context.tr('B 站搜索结果', 'Bilibili results'),
                style: Theme.of(context).textTheme.titleSmall,
              ),
              const SizedBox(height: 8),
              SurfacePanel(
                child: Column(
                  children: [
                    for (final (index, entry) in queued.indexed) ...[
                      if (index > 0) const _TrackDivider(),
                      resultRow(
                        entry.track,
                        () => controller.command('select', {'id': entry.id}),
                      ),
                    ],
                    for (final (index, track) in results.indexed) ...[
                      if (index > 0) const _TrackDivider(),
                      resultRow(
                        track,
                        () => open(track.bvid, playResult: track),
                        online: true,
                      ),
                    ],
                  ],
                ),
              ),
            ],
            if (controller.hasMore.value && !controller.searching.value)
              TextButton(
                onPressed: () =>
                    controller.search(controller.query.value, append: true),
                child: Text(context.tr('加载更多', 'Load more')),
              ),
          ],
        );
      },
    );
    return _Atmosphere(
      child: Scaffold(
        backgroundColor: Colors.transparent,
        body: SafeArea(
          child: Column(
            children: [
              _ModalHeader(
                title: context.tr('搜索', 'Search'),
                label: context.tr('返回', 'Back'),
              ),
              Expanded(child: searchContent),
            ],
          ),
        ),
      ),
    );
  }
}

class LibraryPage extends StatelessWidget {
  const LibraryPage(this.controller, {super.key});

  final MusicController controller;

  @override
  Widget build(BuildContext context) => SignalBuilder(
    builder: (context) {
      final state = controller.snapshot.value;
      final liked = state.playlists.where((list) => list.id == 1).firstOrNull;
      final lists = state.playlists.where((list) => list.id != 1).toList();
      return ListView(
        padding: _pageInsets(context),
        children: [
          if (liked != null) ...[
            SurfacePanel(
              color: _colors(context).primaryContainer,
              gradient: _featureGradient(context),
              child: _LibraryTile(
                icon: Icons.favorite_border_rounded,
                title: context.tr('喜欢', 'Favorites'),
                subtitle: context.trackCount(liked.tracks.length),
                onTap: () => showPlaylist(context, controller, liked.id),
              ),
            ),
            const SizedBox(height: 10),
          ],
          SurfacePanel(
            child: _LibraryTile(
              icon: Icons.download_done_rounded,
              title: context.tr('已缓存', 'Cached'),
              onTap: () => context.push('/audio-cache'),
            ),
          ),
          const SizedBox(height: 21),
          Text(
            context.tr('我的歌单', 'My playlists'),
            style: Theme.of(context).textTheme.titleLarge,
          ),
          const SizedBox(height: 8),
          if (lists.isEmpty)
            _EmptyCard(
              icon: Icons.library_music_outlined,
              message: context.tr('还没有自建歌单。', 'You have no playlists yet.'),
            )
          else
            SurfacePanel(
              child: Column(
                children: [
                  for (final (index, list) in lists.indexed) ...[
                    if (index > 0) const _TrackDivider(),
                    _LibraryTile(
                      icon: Icons.library_music_outlined,
                      title: list.name,
                      subtitle: context.trackCount(list.tracks.length),
                      onTap: () => showPlaylist(context, controller, list.id),
                    ),
                  ],
                ],
              ),
            ),
          const SizedBox(height: 21),
          SurfacePanel(
            child: _LibraryTile(
              icon: Icons.history_rounded,
              title: context.tr('播放历史', 'Listening history'),
              subtitle: context.trackCount(state.history.length),
              onTap: () => showHistory(context, controller),
            ),
          ),
          const SizedBox(height: 21),
          Text(
            context.tr('哔哩哔哩', 'Bilibili'),
            style: Theme.of(context).textTheme.titleLarge,
          ),
          const SizedBox(height: 8),
          SurfacePanel(
            child: Column(
              children: [
                for (final (index, source)
                    in RemoteLibrarySource.values.indexed) ...[
                  if (index > 0) const _TrackDivider(),
                  _LibraryTile(
                    icon: source.icon,
                    title: source.title(context),
                    onTap: () =>
                        context.push('/bilibili-library/${source.name}'),
                  ),
                ],
              ],
            ),
          ),
          if (controller.error.value case final message?) ...[
            const SizedBox(height: 12),
            _ErrorPanel(message),
          ],
        ],
      );
    },
  );
}

class _LibraryTile extends StatelessWidget {
  const _LibraryTile({
    required this.icon,
    required this.title,
    this.subtitle,
    this.onTap,
    this.trailing,
    this.selected = false,
  });

  final IconData icon;
  final String title;
  final String? subtitle;
  final VoidCallback? onTap;
  final Widget? trailing;
  final bool selected;

  @override
  Widget build(BuildContext context) => ListTile(
    contentPadding: const EdgeInsets.symmetric(horizontal: 12),
    minTileHeight: 61,
    horizontalTitleGap: 10,
    minLeadingWidth: 38,
    leading: _IconTile(icon, selected: selected),
    title: Text(
      title,
      maxLines: 2,
      overflow: TextOverflow.ellipsis,
      style: const TextStyle(fontWeight: FontWeight.w700),
    ),
    subtitle: subtitle == null
        ? null
        : Text(
            subtitle!,
            style: TextStyle(color: _colors(context).onSurfaceVariant),
          ),
    trailing:
        trailing ??
        (onTap == null ? null : const Icon(Icons.chevron_right_rounded)),
    onTap: onTap,
    selected: selected,
  );
}

class _ModalHeader extends StatelessWidget {
  const _ModalHeader({
    required this.title,
    required this.label,
    this.icon = Icons.arrow_back_rounded,
    this.trailing,
    this.onBack,
  });

  final String title;
  final String label;
  final IconData icon;
  final Widget? trailing;
  final VoidCallback? onBack;

  @override
  Widget build(BuildContext context) => Padding(
    padding: _pageInsets(context, top: 4, bottom: 7),
    child: Row(
      children: [
        _IconControl(
          label: label,
          icon: icon,
          onPressed:
              onBack ??
              () => context.canPop() ? context.pop() : context.go('/'),
        ),
        const SizedBox(width: 8),
        Expanded(
          child: Text(
            title,
            style: Theme.of(context).textTheme.titleMedium,
            textAlign: TextAlign.center,
            maxLines: 2,
            overflow: TextOverflow.ellipsis,
          ),
        ),
        const SizedBox(width: 8),
        trailing ?? const SizedBox(width: 48),
      ],
    ),
  );
}

class SettingsPage extends StatelessWidget {
  const SettingsPage(this.controller, {super.key});
  final MusicController controller;

  @override
  Widget build(BuildContext context) => _Atmosphere(
    child: Scaffold(
      backgroundColor: Colors.transparent,
      body: SafeArea(
        child: Column(
          children: [
            _ModalHeader(
              title: context.tr('设置', 'Settings'),
              label: context.tr('返回', 'Back'),
            ),
            Expanded(
              child: SignalBuilder(
                builder: (context) {
                  final snapshot = controller.snapshot.value;
                  final theme = snapshot.theme;
                  final accent = ThemeAccent.fromName(snapshot.themeAccent);
                  final options = [
                    (
                      'system',
                      context.tr('跟随系统', 'System'),
                      Icons.settings_suggest_outlined,
                    ),
                    (
                      'light',
                      context.tr('浅色', 'Light'),
                      Icons.light_mode_outlined,
                    ),
                    (
                      'dark',
                      context.tr('深色', 'Dark'),
                      Icons.dark_mode_outlined,
                    ),
                  ];
                  return ListView(
                    padding: _pageInsets(context, top: 13),
                    children: [
                      Text(
                        context.tr('哔哩哔哩账号', 'Bilibili account'),
                        style: Theme.of(context).textTheme.titleLarge,
                      ),
                      const SizedBox(height: 9),
                      _AccountSettings(controller),
                      const SizedBox(height: 22),
                      Text(
                        context.tr('界面语言', 'Interface language'),
                        style: Theme.of(context).textTheme.titleLarge,
                      ),
                      const SizedBox(height: 9),
                      SurfacePanel(
                        child: Padding(
                          padding: const EdgeInsets.all(12),
                          child: Wrap(
                            spacing: 8,
                            runSpacing: 6,
                            children: [
                              for (final language in UiLanguage.values)
                                ChoiceChip(
                                  label: Text(language.label),
                                  selected: snapshot.uiLanguage == language,
                                  onSelected: (selected) {
                                    if (!selected) return;
                                    unawaited(
                                      controller.command('set_ui_language', {
                                        'language': language.id,
                                      }),
                                    );
                                  },
                                ),
                            ],
                          ),
                        ),
                      ),
                      const SizedBox(height: 22),
                      Text(
                        context.tr('外观', 'Appearance'),
                        style: Theme.of(context).textTheme.titleLarge,
                      ),
                      const SizedBox(height: 9),
                      SurfacePanel(
                        key: const ValueKey('appearance-mode-card'),
                        child: Column(
                          children: [
                            for (final (index, item) in options.indexed) ...[
                              if (index > 0) const _TrackDivider(),
                              _LibraryTile(
                                icon: item.$3,
                                title: item.$2,
                                selected: item.$1 == theme,
                                trailing: item.$1 == theme
                                    ? const Icon(Icons.check_circle_rounded)
                                    : const SizedBox(width: 24),
                                onTap: () => controller.command('set_theme', {
                                  'theme': item.$1,
                                }),
                              ),
                            ],
                          ],
                        ),
                      ),
                      const SizedBox(height: 13),
                      _ThemeAccentPicker(
                        selected: accent,
                        onSelect: (option) => unawaited(
                          controller.command('set_theme_accent', {
                            'accent': option.name,
                          }),
                        ),
                      ),
                      const SizedBox(height: 22),
                      SurfacePanel(
                        child: _LibraryTile(
                          icon: Icons.sync_rounded,
                          title: context.tr('局域网同步', 'LAN sync'),
                          subtitle: context.tr(
                            '与电脑配对，同步歌单和播放列表',
                            'Pair with a computer to sync playlists and the queue',
                          ),
                          trailing: const Icon(Icons.chevron_right_rounded),
                          onTap: () => context.push('/lan-sync'),
                        ),
                      ),
                      const SizedBox(height: 22),
                      Text(
                        context.tr('播放', 'Playback'),
                        style: Theme.of(context).textTheme.titleLarge,
                      ),
                      const SizedBox(height: 9),
                      SurfacePanel(
                        child: _LibraryTile(
                          icon: Icons.download_rounded,
                          title: context.tr('缓存管理', 'Audio cache'),
                          onTap: () => context.push('/audio-cache'),
                        ),
                      ),
                      const SizedBox(height: 8),
                      SurfacePanel(
                        child: _LibraryTile(
                          icon: Icons.graphic_eq_rounded,
                          title: context.tr('自动音质', 'Automatic audio quality'),
                          subtitle: context.tr(
                            '根据账号权限和设备自动选择音质',
                            'Choose audio quality based on your account and device',
                          ),
                        ),
                      ),
                      const SizedBox(height: 22),
                      Text(
                        context.tr('关于 BiliMusic', 'About BiliMusic'),
                        style: Theme.of(context).textTheme.titleLarge,
                      ),
                      const SizedBox(height: 9),
                      SurfacePanel(
                        child: Padding(
                          padding: EdgeInsets.all(14),
                          child: Text(
                            context.tr(
                              '非 B 站官方产品，仅供个人学习和交流。',
                              'An unofficial Bilibili app for personal learning and discussion.',
                            ),
                          ),
                        ),
                      ),
                      const SizedBox(height: 9),
                      const _SupportCard(),
                      if (controller.error.value case final message?) ...[
                        const SizedBox(height: 12),
                        _ErrorPanel(message),
                      ],
                    ],
                  );
                },
              ),
            ),
          ],
        ),
      ),
    ),
  );
}

class _ThemeAccentPicker extends StatelessWidget {
  const _ThemeAccentPicker({required this.selected, required this.onSelect});

  final ThemeAccent selected;
  final ValueChanged<ThemeAccent> onSelect;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final colors = theme.colorScheme;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Wrap(
          spacing: 10,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            Text(
              context.tr('界面主题', 'Interface theme'),
              style: theme.textTheme.titleMedium,
            ),
            Text(
              selected.label(context),
              style: theme.textTheme.bodyMedium?.copyWith(
                color: colors.onSurfaceVariant,
              ),
            ),
          ],
        ),
        const SizedBox(height: 8),
        SurfacePanel(
          key: const ValueKey('theme-accent-card'),
          child: Padding(
            padding: const EdgeInsets.all(10),
            child: LayoutBuilder(
              builder: (context, constraints) {
                const gap = 5.0;
                final columns = ((constraints.maxWidth + gap) / (68 + gap))
                    .floor()
                    .clamp(1, ThemeAccent.values.length);
                final width =
                    (constraints.maxWidth - gap * (columns - 1)) / columns;
                return Wrap(
                  spacing: gap,
                  runSpacing: gap,
                  children: [
                    for (final option in ThemeAccent.values)
                      Semantics(
                        button: true,
                        selected: option == selected,
                        child: InkWell(
                          borderRadius: BorderRadius.circular(10),
                          onTap: () {
                            if (option != selected) onSelect(option);
                          },
                          child: SizedBox(
                            width: width,
                            child: Padding(
                              padding: const EdgeInsets.symmetric(
                                horizontal: 5,
                                vertical: 5,
                              ),
                              child: Column(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  DecoratedBox(
                                    decoration: BoxDecoration(
                                      borderRadius: BorderRadius.circular(10),
                                      border: Border.all(
                                        color: option == selected
                                            ? colors.primary
                                            : Colors.transparent,
                                        width: 2,
                                      ),
                                    ),
                                    child: Padding(
                                      padding: const EdgeInsets.all(3),
                                      child: DecoratedBox(
                                        decoration: BoxDecoration(
                                          color: option.color,
                                          borderRadius: BorderRadius.circular(
                                            6,
                                          ),
                                        ),
                                        child: SizedBox.square(
                                          dimension: 36,
                                          child: option == selected
                                              ? Icon(
                                                  Icons.check_rounded,
                                                  size: 20,
                                                  color:
                                                      ThemeData.estimateBrightnessForColor(
                                                            option.color,
                                                          ) ==
                                                          Brightness.dark
                                                      ? Colors.white
                                                      : Colors.black,
                                                )
                                              : null,
                                        ),
                                      ),
                                    ),
                                  ),
                                  const SizedBox(height: 4),
                                  Text(
                                    option.label(context),
                                    style: theme.textTheme.labelMedium,
                                    textAlign: TextAlign.center,
                                  ),
                                ],
                              ),
                            ),
                          ),
                        ),
                      ),
                  ],
                );
              },
            ),
          ),
        ),
      ],
    );
  }
}

class _SupportCard extends StatelessWidget {
  const _SupportCard();

  @override
  Widget build(BuildContext context) => SurfacePanel(
    child: Padding(
      padding: const EdgeInsets.all(14),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(
            context.tr('支持创作', 'Support development'),
            style: Theme.of(context).textTheme.titleMedium,
          ),
          const SizedBox(height: 6),
          Text(
            context.tr(
              '如果 BiliMusic 对你有帮助，欢迎使用微信或支付宝扫码赞赏，支持后续开发。',
              'If BiliMusic is useful to you, scan a WeChat or Alipay code to support its development.',
            ),
          ),
          const SizedBox(height: 12),
          LayoutBuilder(
            builder: (context, constraints) {
              const gap = 12.0;
              final available = constraints.maxWidth;
              final width =
                  (available >= 300 ? (available - gap) / 2 : available)
                      .clamp(0.0, 210.0)
                      .toDouble();
              return Align(
                child: Wrap(
                  alignment: WrapAlignment.center,
                  spacing: gap,
                  runSpacing: gap,
                  children: [
                    for (final (label, asset) in [
                      (context.tr('微信', 'WeChat'), 'assets/support/wechat.jpg'),
                      (
                        context.tr('支付宝', 'Alipay'),
                        'assets/support/alipay.jpg',
                      ),
                    ])
                      SizedBox(
                        width: width,
                        child: Column(
                          children: [
                            Image.asset(
                              asset,
                              width: width,
                              height: width * 1.38,
                              fit: BoxFit.contain,
                              semanticLabel: context.tr(
                                '$label赞赏二维码',
                                '$label donation QR code',
                              ),
                            ),
                            const SizedBox(height: 6),
                            Text(label, textAlign: TextAlign.center),
                          ],
                        ),
                      ),
                  ],
                ),
              );
            },
          ),
        ],
      ),
    ),
  );
}

class TrackRow extends StatelessWidget {
  const TrackRow(
    this.track, {
    super.key,
    this.onTap,
    this.onMore,
    this.current = false,
    this.trailing,
    this.action,
  });
  final Track track;
  final VoidCallback? onTap;
  final VoidCallback? onMore;
  final bool current;
  final Widget? trailing;
  final Widget? action;

  @override
  Widget build(BuildContext context) => _trackPressFeedback(
    context,
    ListTile(
      minTileHeight: 62,
      minLeadingWidth: 42,
      horizontalTitleGap: 10,
      selected: current,
      selectedTileColor: _colors(context).primaryContainer,
      selectedColor: _colors(context).primary,
      contentPadding: const EdgeInsets.fromLTRB(12, 0, 6, 0),
      onTap: onTap,
      leading: CoverArt(track.cover, size: 42),
      title: Text(
        track.title,
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: const TextStyle(fontWeight: FontWeight.w700),
      ),
      subtitle: Text(
        track.artist,
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: TextStyle(color: _colors(context).onSurfaceVariant),
      ),
      trailing:
          trailing ??
          Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (current)
                const Padding(
                  padding: EdgeInsets.only(right: 7),
                  child: Icon(Icons.graphic_eq_rounded, size: 16),
                ),
              if (track.duration > 0 &&
                  MediaQuery.textScalerOf(context).scale(14) < 25)
                Text(
                  timeLabel(track.duration),
                  textAlign: TextAlign.end,
                  style: TextStyle(
                    color: _colors(context).onSurfaceVariant,
                    fontFeatures: const [FontFeature.tabularFigures()],
                    fontSize: 12,
                  ),
                ),
              if (onMore != null)
                IconButton(
                  tooltip: context.tr('曲目操作', 'Track actions'),
                  icon: const Icon(Icons.more_horiz_rounded),
                  onPressed: onMore,
                ),
              ?action,
            ],
          ),
    ),
  );
}

class _CacheAudioButton extends StatelessWidget {
  const _CacheAudioButton({required this.status, required this.onPressed});

  final AudioCacheStatus status;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) => IconButton(
    tooltip: status.label(context),
    onPressed: status == AudioCacheStatus.available ? onPressed : null,
    icon: status == AudioCacheStatus.caching
        ? const SizedBox.square(
            dimension: 18,
            child: CircularProgressIndicator(strokeWidth: 2),
          )
        : Icon(status.icon),
  );
}

class _TrackLabel extends StatelessWidget {
  const _TrackLabel(this.track);
  final Track track;

  @override
  Widget build(BuildContext context) => Column(
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Text(
        track.title,
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: const TextStyle(fontWeight: FontWeight.w700),
      ),
      Text(
        track.artist,
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
        style: TextStyle(
          fontSize: 12,
          color: _colors(context).onSurfaceVariant,
        ),
      ),
    ],
  );
}

class _ErrorPanel extends StatelessWidget {
  const _ErrorPanel(this.message, {this.retry});
  final String message;
  final VoidCallback? retry;

  @override
  Widget build(BuildContext context) => SurfacePanel(
    child: ListTile(
      leading: Icon(Icons.info_outline, color: _colors(context).error),
      title: Text(context.serviceError(message)),
      trailing: retry == null
          ? null
          : TextButton(
              onPressed: retry,
              child: Text(context.tr('重试', 'Retry')),
            ),
    ),
  );
}
