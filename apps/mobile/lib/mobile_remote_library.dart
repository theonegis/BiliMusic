part of 'mobile_pages.dart';

enum RemoteLibrarySource {
  following('我关注的 UP 主', 'Following', Icons.people_outline_rounded),
  favorites('B 站收藏夹', 'Bilibili favorites', Icons.folder_special_outlined),
  watchLater('稍后再看', 'Watch later', Icons.watch_later_outlined),
  history('B 站观看历史', 'Bilibili watch history', Icons.history_rounded);

  const RemoteLibrarySource(this._chinese, this._english, this.icon);

  final String _chinese;
  final String _english;
  final IconData icon;

  String title(BuildContext context) => context.tr(_chinese, _english);
}

class _RemoteFolder {
  _RemoteFolder(Json json)
    : id = json['id'] as int,
      title = json['title'] as String,
      count = json['count'] as int,
      cover = json['cover_url'] as String? ?? '';

  final int id;
  final String title;
  final int count;
  final String cover;
}

class RemoteLibraryPage extends StatefulWidget {
  const RemoteLibraryPage(this.controller, this.source, {super.key});

  final MusicController controller;
  final RemoteLibrarySource source;

  @override
  State<RemoteLibraryPage> createState() => _RemoteLibraryPageState();
}

class _RemoteLibraryPageState extends State<RemoteLibraryPage> {
  _RemoteFolder? _folder;
  List<_RemoteFolder> _folders = [];
  List<Track> _items = [];
  int? _revision;
  Json? _cursor;
  int _page = 1;
  int _generation = 0;
  bool _hasMore = false;
  bool _truncated = false;
  bool _busy = false;
  bool _loaded = false;
  bool _accountNeeded = false;
  String? _error;
  ({int added, int skipped})? _queueResult;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  bool _active(int generation) => mounted && generation == _generation;

  Future<void> _run(Future<void> Function(int) run) async {
    if (_busy) return;
    final generation = ++_generation;
    setState(() {
      _busy = true;
      _error = null;
      _accountNeeded = false;
      _queueResult = null;
    });
    try {
      await run(generation);
    } catch (failure) {
      if (!_active(generation)) return;
      setState(() {
        _error = failure.toString();
        _accountNeeded =
            failure is MusicServiceException &&
            failure.code == 'account_required';
        if (_accountNeeded) {
          _folder = null;
          _folders = [];
          _items = [];
          _revision = null;
          _cursor = null;
          _hasMore = false;
          _truncated = false;
          _loaded = false;
        }
      });
    } finally {
      if (_active(generation)) setState(() => _busy = false);
    }
  }

  Future<void> _load({bool append = false}) => _run((generation) async {
    final page = append ? _page + 1 : 1;
    final request = switch (widget.source) {
      RemoteLibrarySource.following => {
        'op': 'remote_following',
        'page': page,
        if (append) 'revision': _revision,
      },
      RemoteLibrarySource.favorites =>
        _folder == null
            ? {'op': 'remote_favorite_folders'}
            : {
                'op': 'remote_favorite_items',
                'id': _folder!.id,
                'page': page,
                'revision': _revision,
              },
      final source => {
        'op': source == RemoteLibrarySource.watchLater
            ? 'remote_watch_later'
            : 'remote_history',
        if (append) 'cursor': _cursor,
        if (append) 'revision': _revision,
      },
    };
    final data = await widget.controller.remoteLibrary(request);
    if (!_active(generation)) return;
    final folders = records(data['folders'], _RemoteFolder.new);
    final items = records(data['items'], Track.fromJson);
    setState(() {
      _revision = data['revision'] as int;
      _folders = append ? [..._folders, ...folders] : folders;
      _items = append ? [..._items, ...items] : items;
      _page = page;
      _cursor = data['next_cursor'] is Map ? object(data['next_cursor']) : null;
      _hasMore = data['has_more'] == true || _cursor != null;
      _truncated = data['truncated'] == true;
      _loaded = true;
    });
  });

  Future<void> _saveCreator(_RemoteFolder folder) => _run((generation) async {
    final id = await widget.controller.saveCreator(
      folder.id,
      folder.title,
      revision: _revision,
    );
    if (mounted && _active(generation)) {
      unawaited(showPlaylist(context, widget.controller, id));
    }
  });

  void _openFolder(_RemoteFolder? folder) {
    _generation++;
    setState(() {
      _folder = folder;
      _folders = [];
      _items = [];
      _busy = false;
      _loaded = false;
      _cursor = null;
      _hasMore = false;
    });
    unawaited(_load());
  }

  Future<void> _play(Track item) => _run((generation) async {
    final controller = widget.controller;
    final data = await controller.remoteLibrary({
      'op': 'remote_resolve',
      'item': item.json,
      'revision': _revision,
    });
    if (!_active(generation)) return;
    await controller.updateRemoteQueue({
      'op': 'play_now',
      'track': object(data['track']),
      'position_ms': data['position_ms'],
      'revision': _revision,
    });
    if (mounted && _active(generation)) unawaited(context.push('/playing'));
  });

  Future<void> _appendFolder() => _run((generation) async {
    final controller = widget.controller;
    final data = await controller.remoteLibrary({
      'op': 'remote_favorite_tracks',
      'id': _folder!.id,
      'revision': _revision,
    });
    if (!_active(generation)) return;
    final tracks = records(data['tracks'], (json) => json);
    final skipped = data['skipped'] as int? ?? 0;
    if (tracks.isEmpty) {
      setState(() => _queueResult = (added: 0, skipped: 0));
      return;
    }
    await controller.updateRemoteQueue({
      'op': 'append_tracks',
      'tracks': tracks,
      'revision': _revision,
    });
    if (_active(generation)) {
      setState(() => _queueResult = (added: tracks.length, skipped: skipped));
    }
  });

  Future<void> _signIn() async {
    var refresh = false;
    await _run((generation) async {
      final status = await widget.controller.accountRequest('auth_status');
      if (!mounted || !_active(generation)) return;
      if (status['status'] != 'logged_in') {
        await context.push<void>('/bilibili-login');
      }
      refresh = _active(generation);
    });
    if (mounted && refresh) await _load();
  }

  @override
  Widget build(BuildContext context) => PopScope(
    canPop: _folder == null,
    onPopInvokedWithResult: (didPop, _) {
      if (didPop) {
        _generation++;
      } else if (_folder != null) {
        _openFolder(null);
      }
    },
    child: _Atmosphere(
      child: Scaffold(
        backgroundColor: Colors.transparent,
        body: SafeArea(
          child: Column(
            children: [
              _ModalHeader(
                title: _folder?.title ?? widget.source.title(context),
                label: context.tr('返回', 'Back'),
                onBack: _folder == null ? null : () => _openFolder(null),
              ),
              Expanded(
                child: ListView.builder(
                  key: ValueKey(_folder?.id),
                  padding: _pageInsets(context),
                  itemCount: _folders.length + _items.length + 2,
                  itemBuilder: (context, index) {
                    if (index == 0) return _actions();
                    if (index <= _folders.length) {
                      final folder = _folders[index - 1];
                      if (widget.source == RemoteLibrarySource.following) {
                        final saved = widget.controller.snapshot.value.playlists
                            .any((l) => l.creatorId == folder.id);
                        return _row(
                          cover: folder.cover,
                          title: folder.title,
                          subtitle: saved
                              ? context.tr('更新歌单', 'Update playlist')
                              : context.tr('保存为歌单', 'Save as playlist'),
                          icon: saved
                              ? Icons.refresh_rounded
                              : Icons.playlist_add_rounded,
                          onTap: _busy ? null : () => _saveCreator(folder),
                        );
                      }
                      return _row(
                        cover: folder.cover,
                        title: folder.title,
                        subtitle: context.tr(
                          '${folder.count} 项',
                          '${folder.count} ${folder.count == 1 ? 'item' : 'items'}',
                        ),
                        icon: Icons.chevron_right_rounded,
                        onTap: _busy ? null : () => _openFolder(folder),
                      );
                    }
                    final itemIndex = index - _folders.length - 1;
                    if (itemIndex < _items.length) {
                      final item = _items[itemIndex];
                      final position = item.json['position_ms'] as int? ?? 0;
                      return _row(
                        cover: item.cover,
                        title: item.title,
                        subtitle: position > 0
                            ? context.tr(
                                '继续播放 · ${timeLabel(position)}',
                                'Resume playback · ${timeLabel(position)}',
                              )
                            : item.artist,
                        icon: Icons.play_arrow_rounded,
                        onTap: _busy ? null : () => unawaited(_play(item)),
                        isTrack: true,
                      );
                    }
                    return _footer();
                  },
                ),
              ),
            ],
          ),
        ),
      ),
    ),
  );

  Widget _actions() => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      if (widget.source == RemoteLibrarySource.following)
        Padding(
          padding: const EdgeInsets.only(bottom: 10),
          child: Text(
            context.tr(
              '播放歌单时自动检查新投稿，不自动缓存音频。',
              'Checks for new uploads on playback. Audio is not downloaded.',
            ),
          ),
        ),
      if (_folder != null)
        Padding(
          padding: const EdgeInsets.only(bottom: 10),
          child: FilledButton.icon(
            onPressed: _busy || !_loaded || (_items.isEmpty && !_hasMore)
                ? null
                : _appendFolder,
            icon: const Icon(Icons.queue_music_rounded),
            label: Text(context.tr('全部加入播放列表', 'Add all to queue')),
          ),
        ),
      if (_error case final error?) ...[
        _ErrorPanel(error, retry: _loaded || _busy ? null : _load),
        if (_accountNeeded)
          TextButton(
            onPressed: _signIn,
            child: Text(context.tr('哔哩哔哩登录', 'Sign in to Bilibili')),
          ),
        const SizedBox(height: 10),
      ],
      if (_queueResult case final result?)
        Padding(
          padding: const EdgeInsets.only(bottom: 10),
          child: Semantics(
            liveRegion: true,
            child: Text(
              result.added == 0
                  ? context.tr(
                      '收藏夹里没有可加入播放列表的视频。',
                      'There are no videos to queue in this folder.',
                    )
                  : result.skipped == 0
                  ? context.tr(
                      '已加入 ${result.added} 首',
                      'Added ${context.trackCount(result.added)}',
                    )
                  : context.tr(
                      '已加入 ${result.added} 首，跳过 ${result.skipped} 项',
                      'Added ${context.trackCount(result.added)}, skipped ${result.skipped}',
                    ),
            ),
          ),
        ),
      if (_loaded && _folders.isEmpty && _items.isEmpty && !_hasMore)
        _EmptyCard(
          icon: Icons.library_music_outlined,
          message: context.tr(
            '此列表暂无可播放的视频。',
            'There are no playable videos here.',
          ),
        ),
      if (_truncated)
        Text(
          context.tr(
            '哔哩哔哩只返回了部分稍后再看条目。',
            'Bilibili returned only part of your Watch later list.',
          ),
        ),
    ],
  );

  Widget _footer() {
    if (_busy) {
      return Padding(
        padding: EdgeInsets.all(16),
        child: Center(
          child: CircularProgressIndicator(
            semanticsLabel: context.tr('正在读取 B 站', 'Loading Bilibili videos'),
          ),
        ),
      );
    }
    return _hasMore
        ? TextButton(
            onPressed: () => unawaited(_load(append: true)),
            child: Text(context.tr('加载更多', 'Load more')),
          )
        : const SizedBox.shrink();
  }

  Widget _row({
    required String cover,
    required String title,
    required String subtitle,
    required IconData icon,
    required VoidCallback? onTap,
    bool isTrack = false,
  }) {
    final tile = ListTile(
      contentPadding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
      leading: CoverArt(cover, size: 44),
      title: Text(title, maxLines: 2, overflow: TextOverflow.ellipsis),
      subtitle: subtitle.isEmpty
          ? null
          : Text(subtitle, maxLines: 1, overflow: TextOverflow.ellipsis),
      trailing: Icon(icon, size: 20),
      onTap: onTap,
    );
    return Padding(
      padding: const EdgeInsets.only(bottom: 5),
      child: SurfacePanel(
        child: isTrack ? _trackPressFeedback(context, tile) : tile,
      ),
    );
  }
}
