part of 'mobile_pages.dart';

extension on AudioCacheStatus {
  String label(BuildContext context) => switch (this) {
    AudioCacheStatus.available => context.tr('缓存歌曲', 'Cache track'),
    AudioCacheStatus.caching => context.tr('正在缓存', 'Caching'),
    AudioCacheStatus.cached => context.tr('已缓存', 'Cached'),
  };

  IconData get icon => this == AudioCacheStatus.cached
      ? Icons.check_rounded
      : Icons.download_rounded;
}

Future<void> _cacheAudioWithFeedback(
  BuildContext context,
  MusicController controller,
  Track track,
) async {
  try {
    await controller.cacheAudio(track);
  } catch (failure) {
    if (!context.mounted) return;
    await showDialog<void>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(context.tr('缓存失败', 'Could not cache track')),
        content: Text(failure.toString()),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context),
            child: Text(context.tr('确定', 'OK')),
          ),
        ],
      ),
    );
  }
}

class AudioCachePage extends StatefulWidget {
  const AudioCachePage(this.controller, {super.key});

  final MusicController controller;

  @override
  State<AudioCachePage> createState() => _AudioCachePageState();
}

class _AudioCachePageState extends State<AudioCachePage> {
  List<CachedSong> _entries = const [];
  final Set<TrackId> _selected = {};
  bool _busy = true;
  String? _error;

  @override
  void initState() {
    super.initState();
    unawaited(_update(widget.controller.listAudioCache));
  }

  Future<void> _update(Future<List<CachedSong>> Function() operation) async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final entries = await operation();
      if (!mounted) return;
      final remaining = entries.map((entry) => entry.track.id).toSet();
      setState(() {
        _entries = entries;
        _selected.retainAll(remaining);
      });
    } catch (failure) {
      if (mounted) setState(() => _error = failure.toString());
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _clearAll() async {
    if ((await _confirm(
          context,
          context.tr('清空全部歌曲缓存？', 'Clear the entire audio cache?'),
        )) &&
        mounted) {
      await _update(() => widget.controller.clearAudioCache(null));
    }
  }

  Future<void> _play(Track track) async {
    setState(() => _busy = true);
    final controller = widget.controller;
    final played = await controller.play(track);
    if (!mounted) return;
    setState(() => _busy = false);
    if (ModalRoute.isCurrentOf(context) != true) return;
    if (played) {
      unawaited(context.push('/playing'));
    } else if (controller.error.value case final message?) {
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(context.serviceError(message))));
    }
  }

  @override
  Widget build(BuildContext context) => _Atmosphere(
    child: Scaffold(
      backgroundColor: Colors.transparent,
      body: SafeArea(
        child: Column(
          children: [
            _ModalHeader(
              title: context.tr('缓存管理', 'Audio cache'),
              label: context.tr('返回', 'Back'),
            ),
            if (_busy) const LinearProgressIndicator(),
            Expanded(
              child: ListView.builder(
                padding: _pageInsets(context, top: 8, bottom: 12),
                itemCount: _entries.length + 1,
                itemBuilder: (context, index) {
                  if (index == 0) {
                    final bytes = _entries.fold(
                      0,
                      (sum, song) => sum + song.size,
                    );
                    return Padding(
                      padding: const EdgeInsets.only(bottom: 10),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            context.tr(
                              '${_entries.length} 首 · ${_cacheSize(bytes)}',
                              '${context.trackCount(_entries.length)} · ${_cacheSize(bytes)}',
                            ),
                          ),
                          if (_error case final message?)
                            _ErrorPanel(
                              message,
                              retry: () =>
                                  _update(widget.controller.listAudioCache),
                            )
                          else if (!_busy && _entries.isEmpty)
                            Padding(
                              padding: EdgeInsets.only(top: 12),
                              child: Text(
                                context.tr('暂无缓存的歌曲。', 'No cached tracks.'),
                              ),
                            ),
                        ],
                      ),
                    );
                  }
                  final song = _entries[index - 1];
                  final track = song.track;
                  final id = track.id;
                  return Row(
                    key: ValueKey(id),
                    children: [
                      Expanded(
                        child: CheckboxListTile(
                          controlAffinity: ListTileControlAffinity.leading,
                          checkboxSemanticLabel: context.tr(
                            '选中以清理',
                            'Select to clear',
                          ),
                          value: _selected.contains(id),
                          title: Text(
                            track.title,
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                          ),
                          subtitle: Text(
                            [
                              track.artist,
                              _cacheSize(song.size),
                            ].where((value) => value.isNotEmpty).join(' · '),
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                          ),
                          onChanged: _busy
                              ? null
                              : (checked) => setState(() {
                                  if (checked == true) {
                                    _selected.add(id);
                                  } else {
                                    _selected.remove(id);
                                  }
                                }),
                        ),
                      ),
                      IconButton(
                        tooltip: context.tr(
                          '播放 ${track.title}',
                          'Play ${track.title}',
                        ),
                        onPressed: _busy ? null : () => _play(track),
                        style: IconButton.styleFrom(
                          foregroundColor: _colors(context).primary,
                          minimumSize: const Size.square(48),
                        ),
                        icon: const Icon(Icons.play_arrow_rounded),
                      ),
                    ],
                  );
                },
              ),
            ),
            if (_entries.isNotEmpty)
              Padding(
                padding: _pageInsets(context, bottom: 10),
                child: Wrap(
                  spacing: 10,
                  runSpacing: 4,
                  children: [
                    FilledButton(
                      onPressed: _busy || _selected.isEmpty
                          ? null
                          : () => _update(
                              () => widget.controller.clearAudioCache({
                                ..._selected,
                              }),
                            ),
                      child: Text(
                        context.tr(
                          '清理所选（${_selected.length}）',
                          'Clear selected (${_selected.length})',
                        ),
                      ),
                    ),
                    TextButton(
                      onPressed: _busy ? null : _clearAll,
                      child: Text(context.tr('清空全部', 'Clear all')),
                    ),
                  ],
                ),
              ),
          ],
        ),
      ),
    ),
  );
}

String _cacheSize(int bytes) {
  if (bytes == 0) return '0 MB';
  if (bytes < 1024 * 1024) return '${(bytes / 1024).ceil()} KB';
  if (bytes < 1024 * 1024 * 1024) {
    return '${(bytes / (1024 * 1024)).toStringAsFixed(1)} MB';
  }
  return '${(bytes / (1024 * 1024 * 1024)).toStringAsFixed(2)} GB';
}
