part of 'mobile_pages.dart';

Future<T?> _surfaceSheet<T>(BuildContext context, WidgetBuilder builder) =>
    showModalBottomSheet<T>(
      context: context,
      useSafeArea: true,
      isScrollControlled: true,
      showDragHandle: false,
      backgroundColor: Colors.transparent,
      elevation: 0,
      barrierColor: const Color(0x71101f29),
      shape: RoundedRectangleBorder(
        borderRadius: const BorderRadius.vertical(top: Radius.circular(26)),
        side: BorderSide(color: _colors(context).outlineVariant),
      ),
      clipBehavior: Clip.antiAlias,
      builder: (context) => SurfacePanel(
        radius: 26,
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
    );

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

Future<void> showQueue(
  BuildContext context,
  MusicController controller,
) => _sheet(
  context,
  (_) => SignalBuilder(
    builder: (context) {
      final state = controller.snapshot.value;
      final rows = state.queue.indexed
          .where((item) => item.$2.id != state.currentId)
          .toList();
      return Column(
        children: [
          _sheetTitle(
            context,
            '播放列表',
            action: TextButton(
              onPressed: state.queue.isEmpty
                  ? null
                  : () async {
                      if (await _confirm(context, '清空播放列表？')) {
                        await controller.command('clear_queue');
                      }
                    },
              child: const Text('清空'),
            ),
          ),
          if (state.current case final current?) ...[
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: Padding(
                padding: const EdgeInsetsDirectional.only(start: 14, bottom: 4),
                child: Text(
                  controller.status.value == 'playing' ? '正在播放' : '当前曲目',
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
            const Padding(padding: EdgeInsets.all(20), child: Text('播放列表为空。'))
          else if (rows.isNotEmpty) ...[
            const Align(
              alignment: AlignmentDirectional.centerStart,
              child: Padding(
                padding: EdgeInsetsDirectional.fromSTEB(14, 10, 0, 4),
                child: Text('列表中的歌曲'),
              ),
            ),
            Expanded(
              child: ReorderableListView.builder(
                buildDefaultDragHandles: false,
                itemCount: rows.length,
                onReorderItem: (from, to) => controller.command('move', {
                  'id': rows[from].$2.id,
                  'index': rows[to].$1,
                }),
                itemBuilder: (context, index) {
                  final entry = rows[index].$2;
                  return TrackRow(
                    entry.track,
                    key: ValueKey(entry.id),
                    onTap: () => controller.command('select', {'id': entry.id}),
                    trailing: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        PopupMenuButton<String>(
                          tooltip: '歌曲操作',
                          onSelected: (action) => switch (action) {
                            'remove' => controller.command('remove', {
                              'id': entry.id,
                            }),
                            'up' => controller.command('move', {
                              'id': entry.id,
                              'index': rows[index - 1].$1,
                            }),
                            _ => controller.command('move', {
                              'id': entry.id,
                              'index': rows[index + 1].$1,
                            }),
                          },
                          itemBuilder: (context) => [
                            PopupMenuItem(
                              value: 'up',
                              enabled: index > 0,
                              child: const Text('上移'),
                            ),
                            PopupMenuItem(
                              value: 'down',
                              enabled: index + 1 < rows.length,
                              child: const Text('下移'),
                            ),
                            const PopupMenuItem(
                              value: 'remove',
                              child: Text('从播放列表移除'),
                            ),
                          ],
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
  ),
);

Future<void> showDetail(
  BuildContext context,
  MusicController controller,
  TrackDetail detail,
) => _sheet(context, (context) {
  final tracks = detail.tracks;
  final first = tracks.firstOrNull;
  final index = tracks.isEmpty
      ? 0
      : detail.selectedIndex.clamp(0, tracks.length - 1);
  return Column(
    children: [
      _sheetTitle(context, first?.title ?? '视频详情'),
      if (first == null)
        const Padding(padding: EdgeInsets.all(20), child: Text('这个视频没有可播放的分段。'))
      else ...[
        Padding(
          padding: const EdgeInsets.fromLTRB(20, 0, 20, 9),
          child: Row(
            children: [
              Expanded(child: Text(first.artist)),
              FilledButton.icon(
                onPressed: () => controller.play(tracks[index]),
                icon: const Icon(Icons.play_arrow_rounded),
                label: const Text('播放'),
              ),
            ],
          ),
        ),
        Expanded(
          child: ListView.builder(
            itemCount: tracks.length,
            itemBuilder: (context, i) => TrackRow(
              tracks[i],
              current: i == index,
              onTap: () => controller.play(tracks[i]),
              onMore: () => showTrackActions(context, controller, tracks[i]),
            ),
          ),
        ),
      ],
    ],
  );
});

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
      if (list == null) return const Center(child: Text('该歌单已删除。'));
      return Column(
        children: [
          _sheetTitle(
            context,
            list.name,
            action: id == 1
                ? null
                : PopupMenuButton<String>(
                    tooltip: '歌单操作',
                    onSelected: (action) async {
                      if (action == 'rename') {
                        await _editPlaylist(
                          context,
                          controller,
                          playlist: list,
                        );
                      } else if (await _confirm(context, '删除「${list.name}」？')) {
                        if (await controller.command('delete_playlist', {
                              'id': id,
                            }) &&
                            context.mounted) {
                          Navigator.pop(context);
                        }
                      }
                    },
                    itemBuilder: (context) => const [
                      PopupMenuItem(value: 'rename', child: Text('重命名')),
                      PopupMenuItem(value: 'delete', child: Text('删除歌单')),
                    ],
                  ),
          ),
          if (list.tracks.isEmpty)
            const Padding(
              padding: EdgeInsets.all(20),
              child: Text('可从搜索结果或播放页添加曲目。'),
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
                    onTap: () =>
                        controller.playGroup(list.tracks.sublist(index)),
                    trailing: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        PopupMenuButton<String>(
                          tooltip: '歌单曲目操作',
                          itemBuilder: (context) => [
                            const PopupMenuItem(
                              value: 'more',
                              child: Text('播放操作'),
                            ),
                            PopupMenuItem(
                              value: 'up',
                              enabled: index > 0,
                              child: const Text('上移'),
                            ),
                            PopupMenuItem(
                              value: 'down',
                              enabled: index + 1 < list.tracks.length,
                              child: const Text('下移'),
                            ),
                            const PopupMenuItem(
                              value: 'remove',
                              child: Text('移出歌单'),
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
                '播放历史',
                action: TextButton(
                  onPressed: history.isEmpty
                      ? null
                      : () async {
                          if (await _confirm(context, '清空播放历史？')) {
                            await controller.command('clear_history');
                          }
                        },
                  child: const Text('清空'),
                ),
              ),
              if (history.isEmpty)
                const Padding(
                  padding: EdgeInsets.all(20),
                  child: Text('暂无播放记录。'),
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
          for (final option in [
            ('play_next', '下一首播放', Icons.playlist_play_rounded),
            ('append', queued ? '已在播放列表' : '加入播放列表', Icons.queue_music_rounded),
            ('playlist', '加入歌单', Icons.library_music_outlined),
            (
              'toggle_favorite',
              controller.snapshot.value.favorite(track) ? '移出喜欢' : '加入喜欢',
              Icons.favorite_outline_rounded,
            ),
            if (canRemoveHistory)
              ('history_remove', '移出播放历史', Icons.delete_outline_rounded),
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
            _sheetTitle(context, '加入歌单'),
            for (final list in controller.snapshot.value.playlists)
              ListTile(
                contentPadding: const EdgeInsets.symmetric(horizontal: 20),
                leading: const _IconTile(Icons.library_music_outlined),
                title: Text(list.name),
                onTap: () => Navigator.pop(context, list.id),
              ),
          ],
        ),
      ),
    );
    if (id != null) {
      await controller.command('playlist_add', {'id': id, 'track': track.json});
    }
  } else if (action == 'history_remove') {
    await controller.command(action, {'bvid': track.bvid, 'cid': track.cid});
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
            child: const Text('取消'),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(context, true),
            child: const Text('确认'),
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
      title: Text(previous == null ? '新建歌单' : '重命名歌单'),
      content: TextField(
        autofocus: true,
        controller: field,
        maxLength: 80,
        decoration: const InputDecoration(labelText: '歌单名称'),
        onSubmitted: (value) {
          if (value.trim().isNotEmpty) Navigator.pop(context, value.trim());
        },
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('取消'),
        ),
        FilledButton(
          onPressed: canSave
              ? () => Navigator.pop(context, field.text.trim())
              : null,
          child: const Text('保存'),
        ),
      ],
    );
  }
}
