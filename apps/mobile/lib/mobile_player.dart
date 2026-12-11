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
        tooltip: active ? context.tr('暂停', 'Pause') : context.tr('播放', 'Play'),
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

class NowPlayingPage extends HookWidget {
  const NowPlayingPage(this.controller, {super.key});
  final MusicController controller;

  @override
  Widget build(BuildContext context) {
    final display = useState(_PlaybackDisplay.lyrics);
    final fullscreenTrack = useState<TrackId?>(null);
    final videoKey = useMemoized(() => GlobalKey());
    return SignalBuilder(
      builder: (context) {
        final snapshot = controller.snapshot.value;
        final track = snapshot.current?.track;
        final fullscreenTarget = fullscreenTrack.value;
        final fullscreen =
            fullscreenTarget != null && track?.id == fullscreenTarget;
        if (fullscreenTarget != null && !fullscreen) {
          WidgetsBinding.instance.addPostFrameCallback((_) {
            if (context.mounted && fullscreenTrack.value == fullscreenTarget) {
              fullscreenTrack.value = null;
            }
          });
        }
        final video =
            track != null &&
                track.hasVideo &&
                display.value == _PlaybackDisplay.video
            ? KeyedSubtree(
                key: videoKey,
                child: _MusicVideo(
                  track,
                  key: ValueKey((track.id, UiLanguage.of(context))),
                  fullscreen: fullscreen,
                  onTogglePlayback: controller.toggle,
                  onToggleFullscreen: () =>
                      fullscreenTrack.value = fullscreen ? null : track.id,
                ),
              )
            : null;
        if (fullscreen && video != null) {
          return _FullscreenMusicVideo(
            video: video,
            onExit: () => fullscreenTrack.value = null,
          );
        }
        return _Atmosphere(
          player: true,
          child: Scaffold(
            backgroundColor: Colors.transparent,
            body: SafeArea(
              child: Column(
                children: [
                  _ModalHeader(
                    title: context.tr('正在播放', 'Now playing'),
                    label: context.tr('收起正在播放', 'Close now playing'),
                    icon: Icons.keyboard_arrow_down_rounded,
                    trailing: track == null
                        ? null
                        : _IconControl(
                            label: context.tr(
                              '更多播放操作',
                              'More playback actions',
                            ),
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
                              child: Text(context.tr('打开播放列表', 'Open queue')),
                            ),
                          )
                        : _PlayerBody(
                            controller: controller,
                            track: track,
                            snapshot: snapshot,
                            video: video,
                            onDisplayChanged: (value) {
                              display.value = value;
                              fullscreenTrack.value = null;
                            },
                          ),
                  ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }
}

class _PlayerBody extends StatelessWidget {
  const _PlayerBody({
    required this.controller,
    required this.track,
    required this.snapshot,
    required this.video,
    required this.onDisplayChanged,
  });

  final MusicController controller;
  final Track track;
  final MusicSnapshot snapshot;
  final Widget? video;
  final ValueChanged<_PlaybackDisplay> onDisplayChanged;

  @override
  Widget build(BuildContext context) {
    final colors = _colors(context);
    final upcoming = snapshot.upcoming?.track;
    final favorite = snapshot.favorite(track);
    return ListView(
      padding: _pageInsets(context, top: 17),
      children: [
        _PlaybackStage(
          controller,
          track,
          video: video,
          onDisplayChanged: onDisplayChanged,
        ),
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
              label: favorite
                  ? context.tr('移出喜欢', 'Remove from favorites')
                  : context.tr('加入喜欢', 'Add to favorites'),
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
                            quality.isEmpty
                                ? context.tr('自动音质', 'Automatic audio quality')
                                : context.tr(
                                    '自动音质 · $quality',
                                    'Auto quality · ${quality == '本机' ? 'Local' : quality}',
                                  ),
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
                context.tr('接下来', 'Up next'),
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
          label: _playModeLabel(context, mode),
          icon: _playModeIcon(mode),
          selected: mode != 'order',
          onPressed: controller.cycleMode,
        ),
        IconButton(
          tooltip: context.tr('上一首', 'Previous track'),
          icon: const Icon(Icons.skip_previous_rounded, size: 29),
          color: _colors(context).primary,
          onPressed: () => controller.command('previous'),
        ),
        _PlayButton(controller, large: true),
        IconButton(
          tooltip: context.tr('下一首', 'Next track'),
          color: _colors(context).primary,
          icon: const Icon(Icons.skip_next_rounded, size: 29),
          onPressed: () => controller.command('next'),
        ),
        _IconControl(
          label: context.tr('播放列表', 'Queue'),
          icon: Icons.queue_music_rounded,
          onPressed: () => showQueue(context, controller),
        ),
      ],
    ),
  );
}

String _playModeLabel(BuildContext context, String mode) => switch (mode) {
  'repeat_one' => context.tr('单曲循环', 'Repeat one'),
  'repeat_all' => context.tr('列表循环', 'Repeat all'),
  'shuffle' => context.tr('列表随机播放', 'Shuffle'),
  _ => context.tr('列表顺序播放', 'Play in order'),
};

IconData _playModeIcon(String mode) => switch (mode) {
  'repeat_one' => Icons.repeat_one_rounded,
  'repeat_all' => Icons.repeat_rounded,
  'shuffle' => Icons.shuffle_rounded,
  _ => Icons.format_list_numbered_rounded,
};
