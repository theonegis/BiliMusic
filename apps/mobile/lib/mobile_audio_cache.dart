part of 'mobile_pages.dart';

class AudioCachePage extends StatefulWidget {
  const AudioCachePage(this.controller, {super.key});

  final MusicController controller;

  @override
  State<AudioCachePage> createState() => _AudioCachePageState();
}

class _AudioCachePageState extends State<AudioCachePage> {
  List<CachedSong> _entries = const [];
  final Set<String> _selected = {};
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
      final remaining = entries.map((entry) => entry.track.bvid).toSet();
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
    if ((await _confirm(context, '清空全部歌曲缓存？')) && mounted) {
      await _update(() => widget.controller.clearAudioCache(null));
    }
  }

  @override
  Widget build(BuildContext context) => _Atmosphere(
    child: Scaffold(
      backgroundColor: Colors.transparent,
      body: SafeArea(
        child: Column(
          children: [
            const _ModalHeader(title: '缓存管理', label: '返回'),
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
                          Text('${_entries.length} 首 · ${_cacheSize(bytes)}'),
                          if (_error case final message?)
                            _ErrorPanel(
                              message,
                              retry: () =>
                                  _update(widget.controller.listAudioCache),
                            )
                          else if (!_busy && _entries.isEmpty)
                            const Padding(
                              padding: EdgeInsets.only(top: 12),
                              child: Text('暂无缓存的歌曲。'),
                            ),
                        ],
                      ),
                    );
                  }
                  final song = _entries[index - 1];
                  final id = song.track.bvid;
                  return CheckboxListTile(
                    controlAffinity: ListTileControlAffinity.leading,
                    value: _selected.contains(id),
                    title: Text(
                      song.track.title,
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                    ),
                    subtitle: Text(
                      [
                        song.track.artist,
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
                      child: Text('清理所选（${_selected.length}）'),
                    ),
                    TextButton(
                      onPressed: _busy ? null : _clearAll,
                      child: const Text('清空全部'),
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
