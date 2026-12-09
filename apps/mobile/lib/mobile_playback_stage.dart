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
    final lyrics = FutureBuilder<Json>(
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
            return _LyricLines(lines, active, result.data?['online'] == true);
          },
        );
      },
    );
    return SizedBox(
      height: 226,
      child: SignalBuilder(
        builder: (context) => _LyricAtmosphere(
          playing: controller.status.value == 'playing',
          child: lyrics,
        ),
      ),
    );
  }
}

class _LyricAtmosphere extends HookWidget {
  const _LyricAtmosphere({required this.playing, required this.child});

  final bool playing;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final highContrast = MediaQuery.highContrastOf(context);
    final animate =
        playing &&
        !highContrast &&
        !MediaQuery.disableAnimationsOf(context) &&
        !MediaQuery.accessibleNavigationOf(context);
    final drift = useAnimationController(
      duration: const Duration(seconds: 18),
      initialValue: .5,
    );
    useEffect(() {
      if (animate) {
        drift.repeat(reverse: true);
      } else {
        drift.stop();
      }
      return null;
    }, [animate]);

    if (highContrast) return SurfacePanel(child: child);

    final colors = _colors(context);
    final light = _isLight(context);
    final sun = light ? const Color(0xffffd993) : const Color(0xffe7ae60);
    return Stack(
      fit: StackFit.expand,
      children: [
        IgnorePointer(
          child: RepaintBoundary(
            child: AnimatedBuilder(
              animation: drift,
              builder: (context, _) {
                final phase = Curves.easeInOutSine.transform(drift.value);
                return DecoratedBox(
                  decoration: BoxDecoration(
                    gradient: RadialGradient(
                      center: Alignment(.24 + .20 * phase, -.32 + .14 * phase),
                      radius: .68,
                      colors: [
                        sun.withValues(alpha: light ? .57 : .25),
                        Color.lerp(
                          sun,
                          colors.primaryContainer,
                          .47,
                        )!.withValues(alpha: light ? .21 : .15),
                        sun.withValues(alpha: 0),
                      ],
                      stops: const [0, .31, .86],
                    ),
                  ),
                );
              },
            ),
          ),
        ),
        child,
      ],
    );
  }
}

class _TimedLine {
  _TimedLine(Json json)
    : time = json['time_ms'] as int,
      text = json['text'] as String,
      simplifiedText = json['simplified_text'] as String?;

  final int time;
  final String text;
  final String? simplifiedText;
}

class _LyricLines extends HookWidget {
  const _LyricLines(this.lines, this.active, this.online);

  final List<_TimedLine> lines;
  final int active;
  final bool online;

  @override
  Widget build(BuildContext context) {
    final extent = MediaQuery.textScalerOf(context).scale(18) * 2.9;
    final reduceMotion =
        MediaQuery.disableAnimationsOf(context) ||
        MediaQuery.accessibleNavigationOf(context);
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
        if (scroll.offset == position) return;
        if (reduceMotion) {
          scroll.jumpTo(position);
        } else {
          scroll.animateTo(
            position,
            duration: const Duration(milliseconds: 200),
            curve: Curves.easeOut,
          );
        }
      });
      return () => mounted = false;
    }, [active, extent, reduceMotion]);

    final colors = _colors(context);
    final highContrast = MediaQuery.highContrastOf(context);
    final light = _isLight(context);
    final simplified = UiLanguage.of(context) == UiLanguage.simplifiedChinese;
    final style = Theme.of(context).textTheme.titleMedium;
    return Column(
      children: [
        Expanded(
          child: ListView.builder(
            controller: scroll,
            padding: EdgeInsets.zero,
            itemCount: lines.length,
            itemExtent: extent,
            itemBuilder: (context, index) {
              final line = lines[index];
              final selected = index == active;
              final text = simplified
                  ? line.simplifiedText ?? line.text
                  : line.text;
              return Center(
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 16),
                  child: Text(
                    text,
                    textAlign: TextAlign.center,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: style?.copyWith(
                      color: selected
                          ? colors.primary
                          : highContrast
                          ? colors.onSurface
                          : colors.onSurfaceVariant,
                      fontSize: selected ? 18 : 15,
                      fontWeight: selected ? FontWeight.w700 : FontWeight.w500,
                      height: 1.3,
                      shadows: selected && !highContrast
                          ? [
                              Shadow(
                                color: light
                                    ? const Color(0xa6fff1d3)
                                    : const Color(0x59efad70),
                                blurRadius: 10,
                              ),
                            ]
                          : null,
                    ),
                  ),
                ),
              );
            },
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
