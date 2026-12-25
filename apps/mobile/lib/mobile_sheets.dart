part of 'mobile_pages.dart';

Future<T?> _surfaceSheet<T>(
  BuildContext context,
  WidgetBuilder builder, {
  EdgeInsets margin = EdgeInsets.zero,
  Key? panelKey,
}) {
  final flushToEdge = margin == EdgeInsets.zero;
  const radius = Radius.circular(26);
  final borderRadius = flushToEdge
      ? const BorderRadius.vertical(top: radius)
      : const BorderRadius.all(radius);
  return showModalBottomSheet<T>(
    context: context,
    useSafeArea: true,
    isScrollControlled: true,
    showDragHandle: false,
    backgroundColor: Colors.transparent,
    elevation: 0,
    barrierColor: const Color(0x71101f29),
    shape: flushToEdge
        ? RoundedRectangleBorder(
            borderRadius: borderRadius,
            side: BorderSide(color: _colors(context).outlineVariant),
          )
        : null,
    clipBehavior: flushToEdge ? Clip.antiAlias : Clip.none,
    builder: (context) => Padding(
      padding: margin,
      child: SurfacePanel(
        key: panelKey,
        borderRadius: borderRadius,
        glass: true,
        child: SafeArea(
          top: false,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const _SheetGrabber(),
              Flexible(child: builder(context)),
            ],
          ),
        ),
      ),
    ),
  );
}

class _SheetGrabber extends StatelessWidget {
  const _SheetGrabber();

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: Center(
      child: Container(
        width: 34,
        height: 4,
        margin: const EdgeInsets.only(top: 10, bottom: 12),
        decoration: BoxDecoration(
          color: _colors(context).onSurfaceVariant.withValues(alpha: .55),
          borderRadius: BorderRadius.circular(2),
        ),
      ),
    ),
  );
}

Future<void> _sheet(BuildContext context, WidgetBuilder build) =>
    _surfaceSheet<void>(
      context,
      (context) =>
          FractionallySizedBox(heightFactor: .74, child: build(context)),
    );

Widget _sheetTitle(BuildContext context, String title, {Widget? action}) =>
    Padding(
      padding: const EdgeInsets.fromLTRB(20, 0, 14, 8),
      child: Row(
        children: [
          Expanded(
            child: Text(
              title,
              style: Theme.of(context).textTheme.titleLarge
                  ?.copyWith(fontWeight: FontWeight.w800),
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
            ),
          ),
          ?action,
        ],
      ),
    );

Future<void> showQueue(BuildContext context, MusicController controller) =>
    _sheet(context, (_) => QueuePage(controller));

class _QueueActions extends StatelessWidget {
  const _QueueActions(this.controller);

  final MusicController controller;

  @override
  Widget build(BuildContext context) => Row(
    mainAxisSize: MainAxisSize.min,
    children: [
      IconButton(
        tooltip: context.tr('搜索音乐', 'Search music'),
        icon: const Icon(Icons.search_rounded),
        onPressed: () => context.push('/search'),
      ),
      SignalBuilder(
        builder: (context) => TextButton(
          onPressed: controller.snapshot.value.queue.isEmpty
              ? null
              : () async {
                  if (await _confirm(
                    context,
                    context.tr('清空播放列表？', 'Clear the queue?'),
                  )) {
                    await controller.command('clear_queue');
                  }
                },
          child: Text(context.tr('清空', 'Clear')),
        ),
      ),
    ],
  );
}

class QueuePage extends StatelessWidget {
  const QueuePage(this.controller, {super.key, this.showHeader = true});

  final MusicController controller;
  final bool showHeader;

  @override
  Widget build(BuildContext context) => SignalBuilder(
    builder: (context) {
      final state = controller.snapshot.value;
      final rows = state.queue;
      return Column(
        children: [
          if (showHeader)
            _sheetTitle(
              context,
              context.tr('播放列表', 'Queue'),
              action: _QueueActions(controller),
            ),
          if (showHeader || state.current == null)
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: Padding(
                padding: const EdgeInsetsDirectional.only(start: 14, bottom: 8),
                child: PopupMenuButton<String>(
                  tooltip: context.tr('播放模式', 'Playback mode'),
                  initialValue: state.mode,
                  position: PopupMenuPosition.under,
                  onSelected: controller.setMode,
                  itemBuilder: (context) => [
                    for (final mode in ['repeat_one', 'order', 'shuffle'])
                      CheckedPopupMenuItem(
                        value: mode,
                        checked: state.mode == mode,
                        child: Text(_playModeLabel(context, mode)),
                      ),
                  ],
                  child: Padding(
                    padding: const EdgeInsets.fromLTRB(8, 8, 4, 8),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Text(_playModeLabel(context, state.mode)),
                        const Icon(Icons.expand_more_rounded),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          if (state.current case final current?) ...[
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: Padding(
                padding: const EdgeInsetsDirectional.only(start: 14, bottom: 4),
                child: Text(
                  controller.status.value == 'playing'
                      ? context.tr('正在播放', 'Now playing')
                      : context.tr('当前曲目', 'Current track'),
                ),
              ),
            ),
            TrackRow(
              current.track,
              current: true,
              onMore: () =>
                  showTrackActions(context, controller, current.track),
            ),
          ],
          if (state.queue.isEmpty)
            Padding(
              padding: EdgeInsets.all(20),
              child: Text(context.tr('播放列表为空。', 'The queue is empty.')),
            )
          else ...[
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: Padding(
                padding: EdgeInsetsDirectional.fromSTEB(14, 10, 0, 4),
                child: Text(context.tr('列表中的歌曲', 'Tracks in the queue')),
              ),
            ),
            Expanded(
              child: ReorderableListView.builder(
                buildDefaultDragHandles: false,
                itemCount: rows.length,
                onReorderItem: (from, to) => controller.command('move', {
                  'id': rows[from].id,
                  'index': to,
                }),
                itemBuilder: (_, index) {
                  final entry = rows[index];
                  return TrackRow(
                    entry.track,
                    key: ValueKey(entry.id),
                    current: entry.id == state.currentId,
                    onTap: () => controller.command('select', {'id': entry.id}),
                    trailing: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        PopupMenuButton<String>(
                          tooltip: context.tr('歌曲操作', 'Track actions'),
                          onSelected: (action) async {
                            switch (action) {
                              case 'cache_audio':
                                await _cacheAudioWithFeedback(
                                  context,
                                  controller,
                                  entry.track,
                                );
                              case 'remove':
                                await controller.command('remove', {
                                  'id': entry.id,
                                });
                              case 'up':
                              case 'down':
                                await controller.command('move', {
                                  'id': entry.id,
                                  'index': index + (action == 'up' ? -1 : 1),
                                });
                            }
                          },
                          itemBuilder: (context) {
                            final cacheStatus = controller.audioCacheStatus(
                              entry.track,
                            );
                            return [
                              if (entry.track.canCacheAudio)
                                PopupMenuItem(
                                  value: 'cache_audio',
                                  enabled:
                                      cacheStatus == AudioCacheStatus.available,
                                  child: Text(cacheStatus.label(context)),
                                ),
                              PopupMenuItem(
                                value: 'up',
                                enabled: index > 0,
                                child: Text(context.tr('上移', 'Move up')),
                              ),
                              PopupMenuItem(
                                value: 'down',
                                enabled: index + 1 < rows.length,
                                child: Text(context.tr('下移', 'Move down')),
                              ),
                              PopupMenuItem(
                                value: 'remove',
                                child: Text(
                                  context.tr('从播放列表移除', 'Remove from queue'),
                                ),
                              ),
                            ];
                          },
                        ),
                        ReorderableDragStartListener(
                          index: index,
                          child: const Padding(
                            padding: EdgeInsets.all(9),
                            child: Icon(Icons.drag_handle_rounded),
                          ),
                        ),
                      ],
                    ),
                  );
                },
              ),
            ),
          ],
        ],
      );
    },
  );
}

Future<void> showDetail(
  BuildContext context,
  MusicController controller,
  TrackDetail detail,
) => _surfaceSheet<void>(
  context,
  (context) {
    final tracks = detail.tracks;
    final first = tracks.firstOrNull;
    final index = tracks.isEmpty
        ? 0
        : detail.selectedIndex.clamp(0, tracks.length - 1);
    return ListView(
      shrinkWrap: true,
      padding: const EdgeInsets.only(bottom: 10),
      children: [
        _sheetTitle(
          context,
          first?.title ?? context.tr('视频详情', 'Video details'),
          action: IconButton(
            tooltip: context.tr('关闭详情', 'Close details'),
            onPressed: () => Navigator.of(context).pop(),
            icon: const Icon(Icons.close_rounded),
          ),
        ),
        if (first == null)
          Padding(
            padding: EdgeInsets.all(20),
            child: Text(
              context.tr('这个视频没有可播放的分段。', 'This video has no playable parts.'),
            ),
          )
        else ...[
          Padding(
            padding: const EdgeInsets.fromLTRB(20, 0, 20, 9),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    first.artist,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
                FilledButton.icon(
                  onPressed: () => controller.play(tracks[index]),
                  icon: const Icon(Icons.play_arrow_rounded),
                  label: Text(context.tr('播放', 'Play')),
                ),
              ],
            ),
          ),
          for (final (i, track) in tracks.indexed)
            TrackRow(
              track,
              current: i == index,
              onTap: () => controller.play(track),
              onMore: () => showTrackActions(context, controller, track),
            ),
        ],
      ],
    );
  },
  margin: const EdgeInsets.fromLTRB(20, 0, 20, 12),
  panelKey: const ValueKey('search-detail-card'),
);

Future<void> showPlaylist(
  BuildContext context,
  MusicController controller,
  int id,
) => _sheet(
  context,
  (_) => SignalBuilder(
    builder: (context) {
      final list = controller.snapshot.value.playlists
          .where((item) => item.id == id)
          .firstOrNull;
      if (list == null) {
        return Center(
          child: Text(context.tr('该歌单已删除。', 'This playlist was deleted.')),
        );
      }
      return Column(
        children: [
          _sheetTitle(
            context,
            list.id == 1 ? context.tr('喜欢', 'Favorites') : list.name,
            action: id == 1
                ? null
                : PopupMenuButton<String>(
                    tooltip: context.tr('歌单操作', 'Playlist actions'),
                    onSelected: (action) async {
                      if (action == 'rename') {
                        await _editPlaylist(
                          context,
                          controller,
                          playlist: list,
                        );
                      } else if (await _confirm(
                        context,
                        context.tr(
                          '删除「${list.name}」？',
                          'Delete “${list.name}”?',
                        ),
                      )) {
                        if (await controller.command('delete_playlist', {
                              'id': id,
                            }) &&
                            context.mounted) {
                          Navigator.pop(context);
                        }
                      }
                    },
                    itemBuilder: (context) => [
                      PopupMenuItem(
                        value: 'rename',
                        child: Text(context.tr('重命名', 'Rename')),
                      ),
                      PopupMenuItem(
                        value: 'delete',
                        child: Text(context.tr('删除歌单', 'Delete playlist')),
                      ),
                    ],
                  ),
          ),
          if (list.creatorId != null && list.tracks.isNotEmpty)
            TextButton.icon(
              icon: const Icon(Icons.play_arrow_rounded),
              label: Text(context.tr('播放全部', 'Play all')),
              onPressed: () => controller.playPlaylist(list, 0),
            ),
          if (list.tracks.isEmpty)
            Padding(
              padding: EdgeInsets.all(20),
              child: Text(
                context.tr(
                  '可从搜索结果或播放页添加曲目。',
                  'Add tracks from search or Now playing.',
                ),
              ),
            )
          else
            Expanded(
              child: ReorderableListView.builder(
                buildDefaultDragHandles: false,
                itemCount: list.tracks.length,
                onReorderItem: (from, to) {
                  final track = list.tracks[from];
                  controller.command('playlist_move', {
                    'id': id,
                    'bvid': track.bvid,
                    'cid': track.cid,
                    'index': to,
                  });
                },
                itemBuilder: (context, index) {
                  final track = list.tracks[index];
                  return TrackRow(
                    track,
                    key: ValueKey((track.bvid, track.cid)),
                    onTap: () => controller.playPlaylist(list, index),
                    trailing: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        PopupMenuButton<String>(
                          tooltip: context.tr(
                            '歌单曲目操作',
                            'Playlist track actions',
                          ),
                          itemBuilder: (context) => [
                            PopupMenuItem(
                              value: 'more',
                              child: Text(
                                context.tr('播放操作', 'Playback actions'),
                              ),
                            ),
                            PopupMenuItem(
                              value: 'up',
                              enabled: index > 0,
                              child: Text(context.tr('上移', 'Move up')),
                            ),
                            PopupMenuItem(
                              value: 'down',
                              enabled: index + 1 < list.tracks.length,
                              child: Text(context.tr('下移', 'Move down')),
                            ),
                            PopupMenuItem(
                              value: 'remove',
                              child: Text(
                                context.tr('移出歌单', 'Remove from playlist'),
                              ),
                            ),
                          ],
                          onSelected: (action) async {
                            final target = {
                              'id': id,
                              'bvid': track.bvid,
                              'cid': track.cid,
                            };
                            if (action == 'more') {
                              await showTrackActions(
                                context,
                                controller,
                                track,
                              );
                            } else if (action == 'remove') {
                              await controller.command(
                                'playlist_remove',
                                target,
                              );
                            } else {
                              await controller.command('playlist_move', {
                                ...target,
                                'index': index + (action == 'up' ? -1 : 1),
                              });
                            }
                          },
                        ),
                        ReorderableDragStartListener(
                          index: index,
                          child: const Padding(
                            padding: EdgeInsets.all(9),
                            child: Icon(Icons.drag_handle_rounded),
                          ),
                        ),
                      ],
                    ),
                  );
                },
              ),
            ),
        ],
      );
    },
  ),
);

Future<void> showHistory(BuildContext context, MusicController controller) =>
    _sheet(
      context,
      (_) => SignalBuilder(
        builder: (context) {
          final history = controller.snapshot.value.history;
          return Column(
            children: [
              _sheetTitle(
                context,
                context.tr('播放历史', 'Listening history'),
                action: TextButton(
                  onPressed: history.isEmpty
                      ? null
                      : () async {
                          if (await _confirm(
                            context,
                            context.tr('清空播放历史？', 'Clear listening history?'),
                          )) {
                            await controller.command('clear_history');
                          }
                        },
                  child: Text(context.tr('清空', 'Clear')),
                ),
              ),
              if (history.isEmpty)
                Padding(
                  padding: EdgeInsets.all(20),
                  child: Text(context.tr('暂无播放记录。', 'No listening history.')),
                )
              else
                Expanded(
                  child: ListView.builder(
                    itemCount: history.length,
                    itemBuilder: (context, index) {
                      final track = history[index];
                      return TrackRow(
                        track,
                        onTap: () => controller.play(track),
                        onMore: () => showTrackActions(
                          context,
                          controller,
                          track,
                          canRemoveHistory: true,
                        ),
                      );
                    },
                  ),
                ),
            ],
          );
        },
      ),
    );

Future<void> showTrackActions(
  BuildContext context,
  MusicController controller,
  Track track, {
  bool canRemoveHistory = false,
}) async {
  final queued = controller.snapshot.value.queue.any(
    (item) => item.track.sameAs(track),
  );
  final action = await _surfaceSheet<String>(
    context,
    (context) => FractionallySizedBox(
      heightFactor: .65,
      child: ListView(
        children: [
          _sheetTitle(context, track.title),
          if (track.canCacheAudio)
            SignalBuilder(
              builder: (context) {
                final status = controller.audioCacheStatus(track);
                return ListTile(
                  contentPadding: const EdgeInsets.symmetric(horizontal: 20),
                  leading: _IconTile(status.icon),
                  title: Text(status.label(context)),
                  enabled: status == AudioCacheStatus.available,
                  onTap: () => Navigator.pop(context, 'cache_audio'),
                );
              },
            ),
          for (final option in [
            (
              'play_next',
              context.tr('下一首播放', 'Play next'),
              Icons.playlist_play_rounded,
            ),
            (
              'append',
              queued
                  ? context.tr('已在播放列表', 'Already in queue')
                  : context.tr('加入播放列表', 'Add to queue'),
              Icons.queue_music_rounded,
            ),
            (
              'playlist',
              context.tr('加入歌单', 'Add to playlist'),
              Icons.library_music_outlined,
            ),
            (
              'toggle_favorite',
              controller.snapshot.value.favorite(track)
                  ? context.tr('移出喜欢', 'Remove from favorites')
                  : context.tr('加入喜欢', 'Add to favorites'),
              Icons.favorite_outline_rounded,
            ),
            if (canRemoveHistory)
              (
                'history_remove',
                context.tr('移出播放历史', 'Remove from listening history'),
                Icons.delete_outline_rounded,
              ),
          ])
            ListTile(
              contentPadding: const EdgeInsets.symmetric(horizontal: 20),
              leading: _IconTile(option.$3),
              title: Text(option.$2),
              enabled: option.$1 != 'append' || !queued,
              onTap: () => Navigator.pop(context, option.$1),
            ),
        ],
      ),
    ),
  );
  if (action == null || !context.mounted) return;
  if (action == 'playlist') {
    final id = await _surfaceSheet<int>(
      context,
      (context) => FractionallySizedBox(
        heightFactor: .66,
        child: ListView(
          shrinkWrap: true,
          children: [
            _sheetTitle(context, context.tr('加入歌单', 'Add to playlist')),
            for (final list in controller.snapshot.value.playlists)
              ListTile(
                contentPadding: const EdgeInsets.symmetric(horizontal: 20),
                leading: const _IconTile(Icons.library_music_outlined),
                title: Text(
                  list.id == 1 ? context.tr('喜欢', 'Favorites') : list.name,
                ),
                onTap: () => Navigator.pop(context, list.id),
              ),
          ],
        ),
      ),
    );
    if (id != null) {
      await controller.command('playlist_add', {'id': id, 'track': track.json});
    }
  } else if (action == 'cache_audio') {
    await _cacheAudioWithFeedback(context, controller, track);
  } else if (action == 'history_remove') {
    await controller.command(action, {'bvid': track.bvid, 'cid': track.cid});
  } else if (action == 'append') {
    await controller.addToQueue(track);
  } else {
    await controller.command(action, {'track': track.json});
  }
}

Future<bool> _confirm(BuildContext context, String title) async =>
    await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(title),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: Text(context.tr('取消', 'Cancel')),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(context, true),
            child: Text(context.tr('确认', 'Confirm')),
          ),
        ],
      ),
    ) ??
    false;

Future<void> _editPlaylist(
  BuildContext context,
  MusicController controller, {
  Playlist? playlist,
}) async {
  final name = await showDialog<String>(
    context: context,
    builder: (context) => _PlaylistEditor(playlist?.name),
  );
  if (name == null) return;
  await controller.command(
    playlist == null ? 'create_playlist' : 'rename_playlist',
    {'name': name, if (playlist != null) 'id': playlist.id},
  );
}

class _PlaylistEditor extends HookWidget {
  const _PlaylistEditor(this.previous);
  final String? previous;

  @override
  Widget build(BuildContext context) {
    final field = useTextEditingController(text: previous);
    final canSave = useListenableSelector(
      field,
      () => field.text.trim().isNotEmpty,
    );
    return AlertDialog(
      title: Text(
        previous == null
            ? context.tr('新建歌单', 'New playlist')
            : context.tr('重命名歌单', 'Rename playlist'),
      ),
      content: TextField(
        autofocus: true,
        controller: field,
        maxLength: 80,
        decoration: InputDecoration(
          labelText: context.tr('歌单名称', 'Playlist name'),
        ),
        onSubmitted: (value) {
          if (value.trim().isNotEmpty) Navigator.pop(context, value.trim());
        },
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(context.tr('取消', 'Cancel')),
        ),
        FilledButton(
          onPressed: canSave
              ? () => Navigator.pop(context, field.text.trim())
              : null,
          child: Text(context.tr('保存', 'Save')),
        ),
      ],
    );
  }
}
