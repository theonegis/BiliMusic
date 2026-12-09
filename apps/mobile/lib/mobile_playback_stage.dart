part of 'mobile_pages.dart';

enum _PlaybackDisplay { lyrics, video }

class _PlaybackStage extends HookWidget {
  const _PlaybackStage(this.controller, this.track);

  final MusicController controller;
  final Track track;

  @override
  Widget build(BuildContext context) {
    final selection = useState(_PlaybackDisplay.lyrics);
    final video = track.hasVideo && selection.value == _PlaybackDisplay.video;
    final identity = (track.bvid, track.cid);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (track.hasVideo)
          Center(
            child: SegmentedButton<_PlaybackDisplay>(
              segments: [
                ButtonSegment(
                  value: _PlaybackDisplay.lyrics,
                  label: Text(context.tr('歌词', 'Lyrics')),
                ),
                ButtonSegment(
                  value: _PlaybackDisplay.video,
                  label: Text(context.tr('视频', 'Video')),
                ),
              ],
              showSelectedIcon: false,
              selected: {
                video ? _PlaybackDisplay.video : _PlaybackDisplay.lyrics,
              },
              onSelectionChanged: (modes) => selection.value = modes.single,
            ),
          )
        else
          Text(
            context.tr('歌词', 'Lyrics'),
            style: Theme.of(context).textTheme.titleMedium,
          ),
        const SizedBox(height: 12),
        if (video)
          _MusicVideo(track, key: ValueKey((identity, UiLanguage.of(context))))
        else
          _TimedLyrics(controller, track, key: ValueKey(identity)),
      ],
    );
  }
}

class _MusicVideo extends StatelessWidget {
  const _MusicVideo(this.track, {super.key});

  final Track track;

  @override
  Widget build(BuildContext context) {
    final args = {
      'bvid': track.bvid,
      'cid': track.cid,
      'loading': context.tr('正在加载视频…', 'Loading video…'),
      'retry': context.tr(
        '视频暂时无法播放，点按重试',
        'Video is unavailable. Tap to retry.',
      ),
    };
    final Widget content = switch (Theme.of(context).platform) {
      TargetPlatform.android => AndroidView(
        viewType: 'bilimusic/video',
        creationParams: args,
        creationParamsCodec: const StandardMessageCodec(),
      ),
      TargetPlatform.iOS => UiKitView(
        viewType: 'bilimusic/video',
        creationParams: args,
        creationParamsCodec: const StandardMessageCodec(),
      ),
      _ => Center(
        child: Text(
          context.tr('当前设备暂时无法显示视频', 'Video is unavailable on this device'),
        ),
      ),
    };
    return ClipRRect(
      borderRadius: BorderRadius.circular(16),
      child: AspectRatio(
        aspectRatio: 16 / 9,
        child: ColoredBox(color: Colors.black, child: content),
      ),
    );
  }
}

class _TimedLyrics extends HookWidget {
  const _TimedLyrics(this.controller, this.track, {super.key});

  final MusicController controller;
  final Track track;

  @override
  Widget build(BuildContext context) {
    final retry = useState(0);
    final request = useMemoized(() => controller.lyrics(track), [retry.value]);
    return SurfacePanel(
      child: SizedBox(
        height: 226,
        child: FutureBuilder<Json>(
          future: request,
          builder: (context, result) {
            if (result.connectionState != ConnectionState.done) {
              return const Center(child: CircularProgressIndicator());
            }
            if (result.hasError) {
              return Center(
                child: TextButton(
                  onPressed: () => retry.value++,
                  child: Text(
                    context.tr(
                      '歌词暂时无法获取，点按重试',
                      'Lyrics are unavailable. Tap to retry.',
                    ),
                  ),
                ),
              );
            }
            final lines = records(result.data?['lines'], _TimedLine.new);
            if (lines.isEmpty) {
              return Center(
                child: Text(context.tr('暂无同步歌词', 'No synchronized lyrics')),
              );
            }
            return SignalBuilder(
              builder: (context) {
                final position = controller.position.value;
                final active = lines.lastIndexWhere(
                  (line) => line.time <= position,
                );
                return _LyricLines(
                  lines,
                  active,
                  result.data?['online'] == true,
                );
              },
            );
          },
        ),
      ),
    );
  }
}

class _TimedLine {
  _TimedLine(Json json)
    : time = json['time_ms'] as int,
      text = json['text'] as String;

  final int time;
  final String text;
}

class _LyricLines extends HookWidget {
  const _LyricLines(this.lines, this.active, this.online);

  final List<_TimedLine> lines;
  final int active;
  final bool online;

  @override
  Widget build(BuildContext context) {
    const extent = 52.0;
    final scroll = useScrollController(
      initialScrollOffset: (active - 1).clamp(0, lines.length) * extent,
    );
    useEffect(() {
      var mounted = true;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted || !scroll.hasClients) return;
        final position = ((active - 1) * extent).clamp(
          0.0,
          scroll.position.maxScrollExtent,
        );
        scroll.animateTo(
          position,
          duration: const Duration(milliseconds: 200),
          curve: Curves.easeOut,
        );
      });
      return () => mounted = false;
    }, [active]);

    final colors = _colors(context);
    return Column(
      children: [
        Expanded(
          child: ListView.builder(
            controller: scroll,
            padding: EdgeInsets.zero,
            itemCount: lines.length,
            itemExtent: extent,
            itemBuilder: (context, index) => Center(
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 14),
                child: Text(
                  lines[index].text,
                  textAlign: TextAlign.center,
                  maxLines: 2,
                  overflow: TextOverflow.ellipsis,
                  style: TextStyle(
                    color: index == active
                        ? colors.primary
                        : colors.onSurfaceVariant,
                    fontWeight: index == active
                        ? FontWeight.w700
                        : FontWeight.w500,
                  ),
                ),
              ),
            ),
          ),
        ),
        if (online)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 4),
            child: Text(
              context.tr('歌词来源 · LRCLIB', 'Lyrics from LRCLIB'),
              style: Theme.of(context).textTheme.labelSmall,
            ),
          ),
      ],
    );
  }
}
