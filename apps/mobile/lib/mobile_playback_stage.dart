part of 'mobile_pages.dart';

enum _PlaybackDisplay { lyrics, video }

class _PlaybackStage extends StatelessWidget {
  const _PlaybackStage(
    this.controller,
    this.track, {
    required this.video,
    required this.onDisplayChanged,
  });

  final MusicController controller;
  final Track track;
  final Widget? video;
  final ValueChanged<_PlaybackDisplay> onDisplayChanged;

  @override
  Widget build(BuildContext context) {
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
                video != null
                    ? _PlaybackDisplay.video
                    : _PlaybackDisplay.lyrics,
              },
              onSelectionChanged: (modes) => onDisplayChanged(modes.single),
            ),
          )
        else
          Text(
            context.tr('歌词', 'Lyrics'),
            style: Theme.of(context).textTheme.titleMedium,
          ),
        const SizedBox(height: 12),
        video ?? _TimedLyrics(controller, track, key: ValueKey(identity)),
      ],
    );
  }
}

class _FullscreenMusicVideo extends HookWidget {
  const _FullscreenMusicVideo({required this.video, required this.onExit});

  final Widget video;
  final VoidCallback onExit;

  @override
  Widget build(BuildContext context) {
    final platform = Theme.of(context).platform;
    useEffect(() {
      unawaited(_setVideoFullscreen(platform, true));
      return () => unawaited(_setVideoFullscreen(platform, false));
    }, [platform]);
    return PopScope<void>(
      canPop: false,
      onPopInvokedWithResult: (popped, _) {
        if (!popped) onExit();
      },
      child: Scaffold(
        backgroundColor: Colors.black,
        body: Stack(
          fit: StackFit.expand,
          children: [
            video,
            SafeArea(
              child: Align(
                alignment: AlignmentDirectional.topEnd,
                child: IconButton(
                  tooltip: context.tr('退出全屏', 'Exit fullscreen'),
                  onPressed: onExit,
                  color: Colors.white,
                  icon: const Icon(Icons.fullscreen_exit_rounded),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

Future<void> _setVideoFullscreen(
  TargetPlatform platform,
  bool fullscreen,
) async {
  try {
    if (platform == TargetPlatform.android) {
      await const MethodChannel('bilimusic/window')
          .invokeMethod<void>('setVideoFullscreen', fullscreen);
    } else if (platform == TargetPlatform.iOS) {
      await SystemChrome.setEnabledSystemUIMode(
        fullscreen ? SystemUiMode.immersiveSticky : SystemUiMode.edgeToEdge,
      );
    }
  } on PlatformException {
    // The player still fills the Flutter view when the OS controls system bars.
  } on MissingPluginException {
    // The player still fills the Flutter view when the channel is unavailable.
  }
}

class _MusicVideo extends HookWidget {
  const _MusicVideo(
    this.track, {
    super.key,
    required this.fullscreen,
    required this.onTogglePlayback,
    required this.onToggleFullscreen,
  });

  final Track track;
  final bool fullscreen;
  final VoidCallback onTogglePlayback;
  final VoidCallback onToggleFullscreen;

  @override
  Widget build(BuildContext context) {
    final viewId = useState<int?>(null);
    final aspectRatio = useState(16 / 9);
    final id = viewId.value;
    final channel = id == null ? null : MethodChannel('bilimusic/video/$id');
    useEffect(() {
      if (channel == null) return null;
      var active = true;
      var receivedUpdate = false;
      void applyRatio(Object? value) {
        if (active && value is num && value.isFinite && value > 0) {
          aspectRatio.value = value.toDouble();
        }
      }

      channel.setMethodCallHandler((call) async {
        if (call.method == 'aspectRatioChanged') {
          receivedUpdate = true;
          applyRatio(call.arguments);
        }
      });
      Future<void> readInitialRatio() async {
        try {
          final value = await channel.invokeMethod<num>('getAspectRatio');
          if (!receivedUpdate) applyRatio(value);
        } on PlatformException {
          // Keep the placeholder ratio until the native player reports it.
        } on MissingPluginException {
          // A detached platform view may disappear before this request arrives.
        }
      }

      unawaited(readInitialRatio());
      return () {
        active = false;
        channel.setMethodCallHandler(null);
      };
    }, [id]);

    Future<void> tapVideo() async {
      if (channel != null) {
        try {
          if (await channel.invokeMethod<bool>('retryIfNeeded') == true) return;
        } on PlatformException {
          // The audio session remains available if the video view has gone away.
        } on MissingPluginException {
          // Keep playback controls usable without the video channel.
        }
      }
      if (context.mounted) onTogglePlayback();
    }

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
        onPlatformViewCreated: (id) => viewId.value = id,
      ),
      TargetPlatform.iOS => UiKitView(
        viewType: 'bilimusic/video',
        creationParams: args,
        creationParamsCodec: const StandardMessageCodec(),
        onPlatformViewCreated: (id) => viewId.value = id,
      ),
      _ => Center(
        child: Text(
          context.tr('当前设备暂时无法显示视频', 'Video is unavailable on this device'),
          style: const TextStyle(color: Colors.white),
        ),
      ),
    };
    return Align(
      child: ConstrainedBox(
        constraints: fullscreen
            ? const BoxConstraints()
            : BoxConstraints(
                maxHeight: MediaQuery.sizeOf(context).height * .58,
              ),
        child: AspectRatio(
          aspectRatio: aspectRatio.value,
          child: ClipRRect(
            key: const ValueKey('music-video-frame'),
            borderRadius: fullscreen
                ? BorderRadius.zero
                : BorderRadius.circular(6),
            child: ColoredBox(
              color: Colors.black,
              child: Stack(
                fit: StackFit.expand,
                children: [
                  content,
                  GestureDetector(
                    behavior: HitTestBehavior.opaque,
                    onTap: tapVideo,
                    onDoubleTap: onToggleFullscreen,
                  ),
                ],
              ),
            ),
          ),
        ),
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
    return SizedBox(height: 226, child: _LyricAtmosphere(child: lyrics));
  }
}

class _LyricAtmosphere extends StatelessWidget {
  const _LyricAtmosphere({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    if (MediaQuery.highContrastOf(context)) return SurfacePanel(child: child);

    final light = _isLight(context);
    final color = light ? const Color(0xfffff3e4) : const Color(0xff9aabcb);
    final intensity = light ? .48 : .27;
    return Stack(
      fit: StackFit.expand,
      children: [
        IgnorePointer(
          child: DecoratedBox(
            key: const ValueKey('lyric-gradient'),
            decoration: BoxDecoration(
              gradient: RadialGradient(
                center: const Alignment(.28, -.04),
                radius: .53,
                colors: [
                  color.withValues(alpha: intensity),
                  color.withValues(alpha: intensity * .73),
                  color.withValues(alpha: intensity * .31),
                  color.withValues(alpha: intensity * .08),
                  color.withValues(alpha: 0),
                ],
                stops: const [0, .25, .57, .82, 1],
              ),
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
