part of 'mobile_pages.dart';

class _PlayButton extends StatelessWidget {
  const _PlayButton(this.controller, {required this.large});
  final MusicController controller;
  final bool large;

  @override
  Widget build(BuildContext context) => SignalBuilder(
    builder: (context) {
      final colors = _colors(context);
      final highContrast = MediaQuery.highContrastOf(context);
      final active = {'playing', 'buffering'}.contains(controller.status.value);
      final foreground = large
          ? (highContrast ? colors.onPrimary : Colors.white)
          : colors.primary;
      final icon = Icon(
        active ? Icons.pause_rounded : Icons.play_arrow_rounded,
        size: large ? 35 : 23,
        color: foreground,
      );
      final button = IconButton(
        tooltip: active ? '暂停' : '播放',
        style: IconButton.styleFrom(
          fixedSize: Size.square(large ? 66 : 48),
          backgroundColor: large && !highContrast
              ? Colors.transparent
              : large
              ? colors.primary
              : colors.primaryContainer,
          foregroundColor: foreground,
        ),
        onPressed: controller.toggle,
        icon: icon,
      );
      if (!large || highContrast) return button;
      return DecoratedBox(
        decoration: const BoxDecoration(
          shape: BoxShape.circle,
          boxShadow: [
            BoxShadow(
              color: Color(0x33135057),
              blurRadius: 18,
              offset: Offset(0, 7),
            ),
          ],
        ),
        child: Material(
          type: MaterialType.transparency,
          shape: const CircleBorder(),
          clipBehavior: Clip.antiAlias,
          child: Ink(
            decoration: BoxDecoration(
              shape: BoxShape.circle,
              gradient: _actionGradient(context),
            ),
            child: button,
          ),
        ),
      );
    },
  );
}

class NowPlayingPage extends StatelessWidget {
  const NowPlayingPage(this.controller, {super.key});
  final MusicController controller;

  @override
  Widget build(BuildContext context) => _Atmosphere(
    player: true,
    child: Scaffold(
      backgroundColor: Colors.transparent,
      body: SafeArea(
        child: SignalBuilder(
          builder: (context) {
            final snapshot = controller.snapshot.value;
            final track = snapshot.current?.track;
            return Column(
              children: [
                _ModalHeader(
                  title: '正在播放',
                  label: '收起正在播放',
                  icon: Icons.keyboard_arrow_down_rounded,
                  trailing: track == null
                      ? null
                      : _IconControl(
                          label: '更多播放操作',
                          icon: Icons.more_horiz_rounded,
                          onPressed: () =>
                              showTrackActions(context, controller, track),
                        ),
                ),
                Expanded(
                  child: track == null
                      ? Center(
                          child: TextButton(
                            onPressed: () => showQueue(context, controller),
                            child: const Text('打开播放列表'),
                          ),
                        )
                      : _PlayerBody(
                          controller: controller,
                          track: track,
                          snapshot: snapshot,
                        ),
                ),
              ],
            );
          },
        ),
      ),
    ),
  );
}

class _PlayerBody extends StatelessWidget {
  const _PlayerBody({
    required this.controller,
    required this.track,
    required this.snapshot,
  });

  final MusicController controller;
  final Track track;
  final MusicSnapshot snapshot;

  @override
  Widget build(BuildContext context) {
    final colors = _colors(context);
    final upcoming = snapshot.upcoming?.track;
    final favorite = snapshot.favorite(track);
    return ListView(
      padding: _pageInsets(context, top: 17),
      children: [
        _AlbumStage(track.cover, key: ValueKey(track.cover)),
        const SizedBox(height: 21),
        Row(
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    track.title,
                    style: Theme.of(context).textTheme.headlineMedium,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                  ),
                  const SizedBox(height: 3),
                  Text(
                    track.artist,
                    maxLines: 2,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(color: colors.onSurfaceVariant),
                  ),
                ],
              ),
            ),
            const SizedBox(width: 8),
            _IconControl(
              label: favorite ? '移出喜欢' : '加入喜欢',
              icon: favorite
                  ? Icons.favorite_rounded
                  : Icons.favorite_border_rounded,
              selected: favorite,
              onPressed: () =>
                  controller.command('toggle_favorite', {'track': track.json}),
            ),
          ],
        ),
        SignalBuilder(
          builder: (context) => Column(
            children: [
              if (controller.status.value == 'buffering') ...[
                const SizedBox(height: 10),
                const LinearProgressIndicator(),
              ],
              if (controller.error.value case final message?) ...[
                const SizedBox(height: 8),
                _ErrorPanel(message, retry: () => controller.command('play')),
              ],
            ],
          ),
        ),
        const SizedBox(height: 4),
        _PlayerTimeline(
          key: ValueKey((track.bvid, track.cid)),
          controller: controller,
          duration: track.duration,
        ),
        const SizedBox(height: 17),
        _PlayerControls(controller: controller, mode: snapshot.mode),
        const SizedBox(height: 16),
        Wrap(
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            SurfacePanel(
              radius: 12,
              child: Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 12,
                  vertical: 8,
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Icon(
                      Icons.graphic_eq_rounded,
                      size: 17,
                      color: colors.primary,
                    ),
                    const SizedBox(width: 7),
                    Flexible(
                      child: SignalBuilder(
                        builder: (context) {
                          final quality = controller.quality.value;
                          return Text(
                            quality.isEmpty ? '自动音质' : '自动音质 · $quality',
                            style: TextStyle(
                              color: colors.onSurfaceVariant,
                              fontWeight: FontWeight.w600,
                            ),
                          );
                        },
                      ),
                    ),
                  ],
                ),
              ),
            ),
          ],
        ),
        if (upcoming != null) ...[
          const SizedBox(height: 12),
          SurfacePanel(
            child: ListTile(
              contentPadding: const EdgeInsets.symmetric(horizontal: 12),
              minLeadingWidth: 42,
              horizontalTitleGap: 10,
              leading: CoverArt(upcoming.cover, size: 42),
              title: Text(
                '接下来',
                style: TextStyle(color: colors.onSurfaceVariant),
              ),
              subtitle: Text(
                upcoming.title,
                maxLines: 2,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  color: colors.onSurface,
                  fontWeight: FontWeight.w700,
                ),
              ),
              trailing: Icon(
                Icons.chevron_right_rounded,
                color: colors.primary,
              ),
              onTap: () => showQueue(context, controller),
            ),
          ),
        ],
      ],
    );
  }
}

class _AlbumStage extends HookWidget {
  const _AlbumStage(this.cover, {super.key});

  final String cover;

  @override
  Widget build(BuildContext context) {
    final uri = Uri.tryParse(cover);
    final hasLight =
        uri?.scheme == 'https' &&
        uri!.host.isNotEmpty &&
        !MediaQuery.highContrastOf(context);
    final sampled = useState<(Color, Color)?>(null);
    useEffect(() {
      if (!hasLight) return null;
      var visible = true;
      var received = false;
      final stream = ResizeImage(
        NetworkImage(cover),
        width: 24,
        height: 24,
      ).resolve(ImageConfiguration.empty);
      final listener = ImageStreamListener((artwork, _) async {
        try {
          if (received) return;
          received = true;
          final colors = await _sampleCover(artwork);
          if (visible && colors != null) sampled.value = colors;
        } finally {
          artwork.dispose();
        }
      }, onError: (_, _) {});
      stream.addListener(listener);
      return () {
        visible = false;
        stream.removeListener(listener);
      };
    }, [hasLight, cover]);

    return LayoutBuilder(
      builder: (context, constraints) {
        final size = constraints.maxWidth.clamp(
          0.0,
          (MediaQuery.sizeOf(context).height * .35).clamp(0.0, 340.0),
        );
        final lights = hasLight ? sampled.value : null;
        return SizedBox(
          height: size + 12,
          child: Stack(
            alignment: Alignment.center,
            clipBehavior: Clip.none,
            children: [
              if (lights != null)
                Positioned.fill(
                  left: -12,
                  right: -12,
                  top: -25,
                  bottom: -25,
                  child: IgnorePointer(
                    child: DecoratedBox(
                      decoration: BoxDecoration(
                        gradient: RadialGradient(
                          center: const Alignment(0, -.12),
                          radius: .43,
                          colors: [
                            lights.$1.withValues(alpha: .62),
                            lights.$1.withValues(alpha: 0),
                          ],
                        ),
                      ),
                      child: DecoratedBox(
                        decoration: BoxDecoration(
                          gradient: RadialGradient(
                            center: const Alignment(0, .12),
                            radius: .43,
                            colors: [
                              lights.$2.withValues(alpha: .48),
                              lights.$2.withValues(alpha: 0),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              CoverArt(cover, size: size, radius: 24, lit: true),
            ],
          ),
        );
      },
    );
  }
}

Future<(Color, Color)?> _sampleCover(ImageInfo artwork) async {
  final image = artwork.image;
  final bytes = await image.toByteData(format: ImageByteFormat.rawRgba);
  if (bytes == null) return null;
  final pixels = bytes.buffer.asUint8List(
    bytes.offsetInBytes,
    bytes.lengthInBytes,
  );

  Color average(int from, int to) {
    var red = 0;
    var green = 0;
    var blue = 0;
    var count = 0;
    for (var index = from; index < to; index += 4) {
      if (pixels[index + 3] < 200) continue;
      red += pixels[index];
      green += pixels[index + 1];
      blue += pixels[index + 2];
      count += 1;
    }
    return count == 0
        ? Colors.transparent
        : Color.fromARGB(255, red ~/ count, green ~/ count, blue ~/ count);
  }

  final middle = (image.height ~/ 2) * image.width * 4;
  return (average(0, middle), average(middle, pixels.length));
}

class _PlayerTimeline extends HookWidget {
  const _PlayerTimeline({
    super.key,
    required this.controller,
    required this.duration,
  });

  final MusicController controller;
  final int duration;

  @override
  Widget build(BuildContext context) {
    final dragging = useState<double?>(null);
    final maximum = duration > 0 ? duration.toDouble() : 1.0;
    final style = TextStyle(
      color: _colors(context).onSurfaceVariant,
      fontFeatures: const [FontFeature.tabularFigures()],
      fontSize: 12,
    );
    return SignalBuilder(
      builder: (context) {
        final progress =
            (dragging.value ?? controller.position.value.toDouble()).clamp(
              0.0,
              maximum,
            );
        return Column(
          children: [
            Slider(
              padding: EdgeInsets.zero,
              value: progress,
              max: maximum,
              label: timeLabel(progress.round()),
              semanticFormatterCallback: (value) => timeLabel(value.round()),
              onChanged: duration <= 0
                  ? null
                  : (value) => dragging.value = value,
              onChangeEnd: duration <= 0
                  ? null
                  : (value) {
                      dragging.value = null;
                      unawaited(
                        controller.command('seek', {
                          'position_ms': value.round(),
                        }),
                      );
                    },
            ),
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Expanded(
                  child: Text(timeLabel(progress.round()), style: style),
                ),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    timeLabel(duration),
                    style: style,
                    textAlign: TextAlign.end,
                  ),
                ),
              ],
            ),
          ],
        );
      },
    );
  }
}

class _PlayerControls extends StatelessWidget {
  const _PlayerControls({required this.controller, required this.mode});

  final MusicController controller;
  final String mode;

  @override
  Widget build(BuildContext context) => SizedBox(
    width: double.infinity,
    child: Wrap(
      alignment: WrapAlignment.spaceAround,
      crossAxisAlignment: WrapCrossAlignment.center,
      runSpacing: 8,
      children: [
        _IconControl(
          label: switch (mode) {
            'repeat_one' => '单曲循环',
            'repeat_all' => '列表循环',
            'shuffle' => '随机播放',
            _ => '顺序播放',
          },
          icon: switch (mode) {
            'repeat_one' => Icons.repeat_one_rounded,
            'repeat_all' => Icons.repeat_rounded,
            'shuffle' => Icons.shuffle_rounded,
            _ => Icons.format_list_numbered_rounded,
          },
          selected: mode != 'order',
          onPressed: controller.cycleMode,
        ),
        IconButton(
          tooltip: '上一首',
          icon: const Icon(Icons.skip_previous_rounded, size: 29),
          color: _colors(context).primary,
          onPressed: () => controller.command('previous'),
        ),
        _PlayButton(controller, large: true),
        IconButton(
          tooltip: '下一首',
          color: _colors(context).primary,
          icon: const Icon(Icons.skip_next_rounded, size: 29),
          onPressed: () => controller.command('next'),
        ),
        _IconControl(
          label: '播放列表',
          icon: Icons.queue_music_rounded,
          onPressed: () => showQueue(context, controller),
        ),
      ],
    ),
  );
}
