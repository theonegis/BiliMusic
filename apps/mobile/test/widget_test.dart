import 'dart:async';
import 'dart:ui' show Radius, TextDirection;

import 'package:bilimusic/main.dart';
import 'package:bilimusic/mobile_pages.dart';
import 'package:bilimusic/music_controller.dart';
import 'package:flutter/foundation.dart'
    show TargetPlatform, debugDefaultTargetPlatformOverride;
import 'package:flutter/services.dart'
    show MethodCall, MethodChannel, StandardMethodCodec, SystemChannels;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart'
    show
        AssetImage,
        BackdropFilter,
        BorderRadius,
        Brightness,
        Center,
        CheckedPopupMenuItem,
        ClipRRect,
        Colors,
        EditableText,
        BoxDecoration,
        DecoratedBox,
        RadialGradient,
        ListView,
        Material,
        MaterialApp,
        Offset,
        Scrollable,
        Size,
        SizedBox,
        Theme,
        ValueKey;

class FakeGateway implements MobileGateway {
  FakeGateway({this.snapshot = const {}});

  Json snapshot;
  final _events = StreamController<Json>.broadcast();
  final requests = <Json>[];
  final pendingSearch = <String, Completer<Json>>{};
  final cacheEntries = <Json>[];

  @override
  Stream<Json> get playback => _events.stream;

  @override
  Future<Json> call(Json request) async {
    requests.add(request);
    if (request['op'] == 'search') {
      final requestId = request['query']! as String;
      return pendingSearch.putIfAbsent(requestId, Completer<Json>.new).future;
    }
    if (request['op'] == 'detail') {
      return {
        'tracks': [coast],
      };
    }
    if (request['op'] == 'set_theme_accent') {
      snapshot = {...snapshot, 'theme_accent': request['accent']};
    }
    if (request['op'] == 'set_ui_language') {
      snapshot = {...snapshot, 'ui_language': request['language']};
    }
    if (request['op'] == 'set_mode') {
      snapshot = {...snapshot, 'mode': request['mode']};
    }
    if (request['op'] == 'lyrics') {
      return {
        'lyrics': {
          'lines': [
            {'time_ms': 100000, 'text': '这一行跟随播放进度'},
            {'time_ms': 105000, 'text': '午後的陽光', 'simplified_text': '午后的阳光'},
          ],
        },
      };
    }
    if (request['op'] == 'audio_cache_list') {
      return {
        'entries': [...cacheEntries],
      };
    }
    if (request['op'] == 'cache_audio') {
      return {
        'bvid': request['bvid'],
        'cid': request['cid'] ?? coast['cid'],
        'cached': true,
        'first_segment': (request['cid'] ?? coast['cid']) == coast['cid'],
      };
    }
    if (request['op'] == 'clear_audio_cache') {
      final bvids = request['bvids'] as List<Object?>?;
      final tracks = request['tracks'] as List<Json>?;
      cacheEntries.removeWhere((song) {
        final track = object(song['track']);
        if (tracks != null) {
          return tracks.any(
            (id) => id['bvid'] == track['bvid'] && id['cid'] == track['cid'],
          );
        }
        return bvids == null || bvids.contains(track['bvid']);
      });
      return {
        'entries': [...cacheEntries],
      };
    }
    return snapshot;
  }
}

const coast = {
  'bvid': 'BV1xx411c7mD',
  'cid': 3,
  'title': '海岸线',
  'artist': '雾岛 FM',
  'cover_url': '',
  'duration_ms': 256000,
};

void main() {
  testWidgets(
    'song row paints a theme highlight and keeps its action separate',
    (tester) async {
      final theme = musicTheme(Brightness.light, accent: ThemeAccent.blue);
      final pressedColor = theme.colorScheme.primary.withAlpha(46);
      const surfaceKey = ValueKey('track-press-surface');
      var plays = 0;
      var opens = 0;
      await tester.pumpWidget(
        MaterialApp(
          theme: theme,
          home: Material(
            key: surfaceKey,
            child: Center(
              child: SizedBox(
                width: 320,
                child: TrackRow(
                  Track.fromJson(coast),
                  onTap: () => plays++,
                  onMore: () => opens++,
                ),
              ),
            ),
          ),
        ),
      );
      final surface = find.byKey(surfaceKey);
      final paintsHighlight = paints
        ..rect(color: Colors.transparent)
        ..rect(color: pressedColor);
      final gesture = await tester.startGesture(
        tester.getCenter(find.text('海岸线')),
      );
      await tester.pump(const Duration(milliseconds: 150));
      await tester.pump(const Duration(milliseconds: 200));
      expect(surface, paintsHighlight);
      expect(plays, 0);
      await gesture.up();
      await tester.pumpAndSettle();
      expect(surface, isNot(paintsHighlight));
      expect(plays, 1);

      await tester.tap(find.byTooltip('Track actions'));
      await tester.pumpAndSettle();
      expect(plays, 1);
      expect(opens, 1);
    },
  );

  testWidgets(
    'queue shows temporary playback above the songs added by the user',
    (tester) async {
      final temporary = {...coast, 'cid': 9, 'title': '临时播放 D'};
      final saved = [
        {'id': 7, 'track': coast},
        {
          'id': 8,
          'track': {...coast, 'cid': 4, 'title': '列表歌曲 B'},
        },
      ];
      final gateway = FakeGateway(
        snapshot: {
          'queue': saved,
          'current_id': 9,
          'current': {'id': 9, 'track': temporary},
        },
      );
      await tester.pumpWidget(
        BiliMusicApp(controller: MusicController(gateway)),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('queue-tab')));
      await tester.pumpAndSettle();

      final current = find.widgetWithText(TrackRow, '临时播放 D');
      final queued = find.widgetWithText(TrackRow, '列表歌曲 B');
      expect(current, findsOneWidget);
      expect(find.widgetWithText(TrackRow, '海岸线'), findsOneWidget);
      expect(
        tester.getTopLeft(current).dy,
        lessThan(tester.getTopLeft(queued).dy),
      );
      expect(tester.widget<TrackRow>(current).current, isTrue);

      gateway._events.add({
        'status': 'playing',
        'snapshot': {
          ...gateway.snapshot,
          'queue': [
            ...saved,
            {'id': 9, 'track': temporary},
          ],
        },
      });
      await tester.pumpAndSettle();
      expect(current, findsNWidgets(2));
      expect(
        tester.getTopLeft(current.first).dy,
        lessThan(tester.getTopLeft(queued).dy),
      );
      expect(
        tester.getTopLeft(current.last).dy,
        greaterThan(tester.getTopLeft(queued).dy),
      );
      expect(tester.widget<TrackRow>(current.last).current, isTrue);
    },
  );

  testWidgets('theme color changes live without switching dark mode', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(390, 844);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    final gateway = FakeGateway(snapshot: {'theme': 'dark', 'queue': []});
    await tester.pumpWidget(BiliMusicApp(controller: MusicController(gateway)));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('设置'));
    await tester.pumpAndSettle();
    final title = find.text('外观');
    final initial = Theme.of(tester.element(title));
    expect(initial.brightness, Brightness.dark);
    final appearance = tester.getRect(
      find.byKey(const ValueKey('appearance-mode-card')),
    );
    await tester.scrollUntilVisible(
      find.text('紫罗兰'),
      140,
      scrollable: find.byType(Scrollable).last,
    );
    await tester.pumpAndSettle();
    expect(find.text('界面主题'), findsOneWidget);
    final accents = tester.getRect(
      find.byKey(const ValueKey('theme-accent-card')),
    );
    expect(accents.left, appearance.left);
    expect(accents.right, appearance.right);
    await tester.tap(find.text('紫罗兰'));
    await tester.pumpAndSettle();
    expect(gateway.requests.last, {
      'op': 'set_theme_accent',
      'accent': 'violet',
    });
    expect(find.text('紫罗兰'), findsNWidgets(2));
    await tester.tap(find.byTooltip('返回'));
    await tester.pumpAndSettle();
    final updated = Theme.of(tester.element(find.byTooltip('设置')));
    expect(updated.brightness, Brightness.dark);
    expect(updated.colorScheme.primary, isNot(initial.colorScheme.primary));
    expect(gateway.snapshot['theme_accent'], 'violet');
  });

  testWidgets('an empty queue lets listeners select a playback mode', (
    tester,
  ) async {
    final gateway = FakeGateway(snapshot: {'mode': 'order', 'queue': []});
    await tester.pumpWidget(BiliMusicApp(controller: MusicController(gateway)));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('queue-tab')));
    await tester.pumpAndSettle();

    final selector = find.byTooltip('播放模式');
    for (final (label, mode) in [
      ('单曲循环', 'repeat_one'),
      ('列表随机播放', 'shuffle'),
      ('列表顺序播放', 'order'),
    ]) {
      await tester.tap(selector);
      await tester.pumpAndSettle();
      await tester.tap(
        find.widgetWithText(CheckedPopupMenuItem<String>, label),
      );
      await tester.pumpAndSettle();
      expect(find.text(label), findsOneWidget);
      expect(gateway.requests.last, {'op': 'set_mode', 'mode': mode});
    }
  });

  testWidgets('mini player cycles three modes without opening the queue', (
    tester,
  ) async {
    final gateway = FakeGateway(
      snapshot: {
        'queue': [
          {'id': 7, 'track': coast},
        ],
        'current_id': 7,
        'mode': 'repeat_one',
      },
    );
    await tester.pumpWidget(BiliMusicApp(controller: MusicController(gateway)));
    await tester.pumpAndSettle();
    for (final (label, next) in [
      ('单曲循环', 'order'),
      ('列表顺序播放', 'shuffle'),
      ('列表随机播放', 'repeat_one'),
    ]) {
      await tester.tap(find.byTooltip(label));
      await tester.pumpAndSettle();
      expect(gateway.requests.last, {'op': 'set_mode', 'mode': next});
      expect(find.byType(HomePage), findsOneWidget);
      expect(find.byType(QueuePage), findsNothing);
    }
    await tester.tap(find.byKey(const ValueKey('queue-tab')));
    await tester.pumpAndSettle();
    expect(find.byType(QueuePage), findsOneWidget);
    expect(find.byTooltip('播放模式'), findsNothing);
    expect(find.byTooltip('单曲循环'), findsOneWidget);
  });

  testWidgets('a bottom-aligned song menu has square bottom corners', (
    tester,
  ) async {
    final controller = MusicController(FakeGateway());
    await tester.pumpWidget(BiliMusicApp(controller: controller));
    await tester.pumpAndSettle();
    unawaited(
      showTrackActions(
        tester.element(find.byType(HomePage)),
        controller,
        Track.fromJson(coast),
      ),
    );
    await tester.pumpAndSettle();

    final playNext = find.text('下一首播放');
    expect(playNext, findsOneWidget);
    final panelClip = tester.widget<ClipRRect>(
      find.ancestor(
        of: playNext,
        matching: find.byWidgetPredicate(
          (widget) => widget is ClipRRect && widget.child is BackdropFilter,
        ),
      ),
    );
    final corners = panelClip.borderRadius.resolve(TextDirection.ltr);
    expect(corners.topLeft.x, greaterThan(0));
    expect(corners.topRight, corners.topLeft);
    expect(corners.bottomLeft, Radius.zero);
    expect(corners.bottomRight, Radius.zero);
  });

  testWidgets('queue caches the selected segment without moving playback', (
    tester,
  ) async {
    final second = {...coast, 'cid': 4, 'title': '第二段'};
    final gateway = FakeGateway(
      snapshot: {
        'queue': [
          {'id': 7, 'track': coast},
          {'id': 8, 'track': second},
        ],
        'current_id': 7,
      },
    );
    gateway.cacheEntries.add({
      'track': coast,
      'size': 1048576,
      'first_segment': true,
    });
    final controller = MusicController(gateway);
    await tester.pumpWidget(BiliMusicApp(controller: controller));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('queue-tab')));
    await tester.pumpAndSettle();

    final menu = find.descendant(
      of: find.widgetWithText(TrackRow, '第二段'),
      matching: find.byTooltip('歌曲操作'),
    );
    await tester.tap(menu);
    await tester.pumpAndSettle();
    await tester.tap(find.text('缓存歌曲'));
    await tester.pumpAndSettle();

    expect(gateway.requests.last, {
      'op': 'cache_audio',
      'bvid': coast['bvid'],
      'cid': 4,
    });
    expect(controller.snapshot.value.queue.map((item) => item.id), [7, 8]);
    expect(controller.snapshot.value.currentId, 7);
    await tester.tap(menu);
    await tester.pumpAndSettle();
    expect(find.text('已缓存'), findsOneWidget);
  });

  testWidgets(
    'changes the UI language immediately and preserves track titles',
    (tester) async {
      final gateway = FakeGateway(
        snapshot: {
          'queue': [
            {'id': 7, 'track': coast},
          ],
          'current_id': 7,
        },
      );
      await tester.pumpWidget(
        BiliMusicApp(controller: MusicController(gateway)),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('设置'));
      await tester.pumpAndSettle();

      await tester.ensureVisible(find.text('English'));
      await tester.tap(find.text('English'));
      await tester.pumpAndSettle();
      expect(gateway.requests.last, {
        'op': 'set_ui_language',
        'language': 'en',
      });
      expect(find.text('Settings'), findsOneWidget);
      await tester.tap(find.byTooltip('Back'));
      await tester.pumpAndSettle();

      expect(find.text('Home'), findsWidgets);
      expect(find.text('Library'), findsOneWidget);
      expect(find.text('海岸线'), findsWidgets);
      await tester.tap(find.byTooltip('Open now playing'));
      await tester.pumpAndSettle();
      expect(find.text('Now playing'), findsOneWidget);
      expect(find.text('海岸线'), findsWidgets);
      await tester.tap(find.byTooltip('Close now playing'));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Settings'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('简体中文'));
      await tester.pumpAndSettle();
      expect(gateway.requests.last, {
        'op': 'set_ui_language',
        'language': 'zh_cn',
      });
      expect(find.text('设置'), findsOneWidget);
    },
  );

  testWidgets('restores a paused track and opens the full player', (
    tester,
  ) async {
    final gateway = FakeGateway(
      snapshot: {
        'queue': [
          {'id': 7, 'track': coast},
        ],
        'current_id': 7,
        'position_ms': 102000,
        'mode': 'order',
      },
    );
    await tester.pumpWidget(BiliMusicApp(controller: MusicController(gateway)));
    await tester.pumpAndSettle();

    expect(find.text('首页'), findsWidgets);
    await tester.tap(find.byTooltip('打开正在播放'));
    await tester.pumpAndSettle();

    expect(find.text('正在播放'), findsOneWidget);
    expect(find.text('01:42'), findsOneWidget);
    await tester.ensureVisible(find.byTooltip('播放'));
    await tester.tap(find.byTooltip('播放'));
    expect(gateway.requests.map((item) => item['op']), contains('play'));
  });

  testWidgets(
    'switches lyric text with the UI language using the same loaded lyrics',
    (tester) async {
      final gateway = FakeGateway(
        snapshot: {
          'queue': [
            {'id': 7, 'track': coast},
          ],
          'current_id': 7,
          'position_ms': 102000,
        },
      );
      final controller = MusicController(gateway);
      await tester.pumpWidget(BiliMusicApp(controller: controller));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('打开正在播放'));
      await tester.pumpAndSettle();

      expect(find.text('午后的阳光'), findsOneWidget);
      expect(find.text('这一行跟随播放进度'), findsOneWidget);

      await controller.command('set_ui_language', {'language': 'en'});
      await tester.pumpAndSettle();

      expect(find.text('午後的陽光'), findsOneWidget);
      expect(find.text('午后的阳光'), findsNothing);
      expect(find.text('这一行跟随播放进度'), findsOneWidget);
      expect(
        gateway.requests.where((item) => item['op'] == 'lyrics'),
        hasLength(1),
      );
    },
  );

  testWidgets('lyric gradient stays still and video hides it', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    final controller = MusicController(
      FakeGateway(
        snapshot: {
          'queue': [
            {'id': 7, 'track': coast},
          ],
          'current_id': 7,
          'position_ms': 102000,
        },
      ),
    );
    await tester.pumpWidget(BiliMusicApp(controller: controller));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('打开正在播放'));
    await tester.pumpAndSettle();

    final background = find.byKey(const ValueKey('lyric-gradient'));
    final lyrics = find.text('这一行跟随播放进度');
    final initial = tester.widget<DecoratedBox>(background).decoration;
    expect((initial as BoxDecoration).gradient, isA<RadialGradient>());
    final lyricsStart = tester.getCenter(lyrics);
    await tester.pump(const Duration(seconds: 3));

    expect(tester.widget<DecoratedBox>(background).decoration, initial);
    expect(tester.getCenter(lyrics), lyricsStart);
    expect(controller.status.value, 'paused');
    expect(tester.binding.hasScheduledFrame, isFalse);

    await tester.tap(find.text('视频'));
    await tester.pumpAndSettle();
    expect(background, findsNothing);
  });

  testWidgets(
    'switches lyrics and video without changing the playback session',
    (tester) async {
      debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
      addTearDown(() => debugDefaultTargetPlatformOverride = null);
      final gateway = FakeGateway(
        snapshot: {
          'queue': [
            {'id': 7, 'track': coast},
          ],
          'current_id': 7,
          'position_ms': 102000,
        },
      );
      final controller = MusicController(gateway);
      await tester.pumpWidget(BiliMusicApp(controller: controller));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('打开正在播放'));
      await tester.pumpAndSettle();

      expect(find.text('这一行跟随播放进度'), findsOneWidget);
      await tester.tap(find.text('视频'));
      await tester.pumpAndSettle();
      expect(find.text('这一行跟随播放进度'), findsNothing);
      expect(controller.position.value, 102000);
      expect(controller.status.value, 'paused');

      await tester.tap(find.text('歌词'));
      await tester.pumpAndSettle();
      expect(find.text('这一行跟随播放进度'), findsOneWidget);
      expect(controller.position.value, 102000);
      expect(controller.status.value, 'paused');
      expect(
        gateway.requests.map((item) => item['op']),
        isNot(contains(anyOf('play', 'pause', 'seek'))),
      );
    },
  );

  testWidgets('video frame follows the native aspect ratio on narrow screens', (
    tester,
  ) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    tester.view.physicalSize = const Size(390, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);

    final messenger = tester.binding.defaultBinaryMessenger;
    const codec = StandardMethodCodec();
    int? viewId;
    var created = 0;
    var shouldRetry = false;
    final fullscreenChanges = <bool>[];
    MethodChannel sizeChannel(int id) => MethodChannel('bilimusic/video/$id');
    const windowChannel = MethodChannel('bilimusic/window');
    messenger.setMockMethodCallHandler(windowChannel, (call) async {
      expect(call.method, 'setVideoFullscreen');
      fullscreenChanges.add(call.arguments as bool);
      return null;
    });
    messenger.setMockMethodCallHandler(SystemChannels.platform_views, (
      call,
    ) async {
      if (call.method == 'create') {
        created++;
        viewId = (call.arguments as Map)['id'] as int;
        messenger.setMockMethodCallHandler(sizeChannel(viewId!), (call) async {
          if (call.method == 'retryIfNeeded') return shouldRetry;
          expect(call.method, 'getAspectRatio');
          return 2.0;
        });
        return 1;
      }
      if (call.method == 'resize') {
        final args = call.arguments as Map;
        return {'width': args['width'], 'height': args['height']};
      }
      return null;
    });
    addTearDown(() {
      messenger.setMockMethodCallHandler(windowChannel, null);
      messenger.setMockMethodCallHandler(SystemChannels.platform_views, null);
      if (viewId != null) {
        messenger.setMockMethodCallHandler(sizeChannel(viewId!), null);
      }
    });
    final gateway = FakeGateway(
      snapshot: {
        'queue': [
          {'id': 7, 'track': coast},
        ],
        'current_id': 7,
        'position_ms': 102000,
      },
    );
    final controller = MusicController(gateway);
    await tester.pumpWidget(BiliMusicApp(controller: controller));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('打开正在播放'));
    await tester.pumpAndSettle();

    await tester.tap(find.text('视频'));
    await tester.pumpAndSettle();
    final frame = find.byKey(const ValueKey('music-video-frame'));
    final wide = tester.getSize(frame);
    expect(wide.aspectRatio, closeTo(2, .005));
    expect(wide.width, lessThan(390));
    expect(
      tester.widget<ClipRRect>(frame).borderRadius,
      BorderRadius.circular(6),
    );

    final message = codec.encodeMethodCall(
      const MethodCall('aspectRatioChanged', 0.5),
    );
    await messenger.handlePlatformMessage(
      sizeChannel(viewId!).name,
      message,
      null,
    );
    await tester.pumpAndSettle();
    final portrait = tester.getSize(frame);
    expect(portrait.aspectRatio, closeTo(.5, .005));
    expect(portrait.height, lessThanOrEqualTo(800 * .58));
    expect(portrait.width, lessThan(wide.width));
    expect(tester.getCenter(frame).dx, closeTo(195, .01));

    Future<void> doubleTapVideo() async {
      await tester.tapAt(tester.getCenter(frame));
      await tester.pump(const Duration(milliseconds: 60));
      await tester.tapAt(tester.getCenter(frame));
      await tester.pumpAndSettle();
    }

    final beforeFullscreen = gateway.requests.length;
    await doubleTapVideo();
    expect(fullscreenChanges, [true]);
    expect(find.byTooltip('退出全屏'), findsOneWidget);
    expect(find.text('歌词'), findsNothing);
    expect(tester.getSize(frame).height, 780);
    expect(created, 1);
    expect(gateway.requests.length, beforeFullscreen);
    expect(controller.position.value, 102000);

    await tester.tapAt(tester.getCenter(frame));
    await tester.pump(const Duration(milliseconds: 350));
    await tester.pumpAndSettle();
    expect(gateway.requests.last['op'], 'play');
    controller.status.value = 'playing';
    await tester.tapAt(tester.getCenter(frame));
    await tester.pump(const Duration(milliseconds: 350));
    await tester.pumpAndSettle();
    expect(gateway.requests.last['op'], 'pause');

    shouldRetry = true;
    final beforeRetry = gateway.requests.length;
    await tester.tapAt(tester.getCenter(frame));
    await tester.pump(const Duration(milliseconds: 350));
    await tester.pumpAndSettle();
    expect(gateway.requests.length, beforeRetry);

    await doubleTapVideo();
    expect(fullscreenChanges, [true, false]);
    expect(find.text('歌词'), findsOneWidget);
    expect(find.byTooltip('退出全屏'), findsNothing);
    expect(created, 1);
  });

  testWidgets('home cards and navigation share both horizontal edges', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(390, 844);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    final gateway = FakeGateway(
      snapshot: {
        'queue': [
          {'id': 7, 'track': coast},
        ],
        'current_id': 7,
      },
    );
    await tester.pumpWidget(BiliMusicApp(controller: MusicController(gateway)));
    await tester.pumpAndSettle();

    Finder panel(String label) => find
        .ancestor(of: find.text(label), matching: find.byType(SurfacePanel))
        .first;
    for (final size in [
      const Size(390, 844),
      const Size(320, 580),
      const Size(844, 390),
    ]) {
      tester.view.physicalSize = size;
      await tester.pumpAndSettle();
      final search = tester.getRect(panel('搜索音乐或粘贴链接'));
      final hero = tester.getRect(panel('继续收听'));
      final navigation = tester.getRect(
        find
            .ancestor(of: find.text('音乐库'), matching: find.byType(SurfacePanel))
            .first,
      );
      expect(hero.left, closeTo(search.left, 0.5));
      expect(navigation.left, closeTo(search.left, 0.5));
      expect(navigation.right, closeTo(search.right, 0.5));
      final content = tester.getRect(find.byType(ListView).first);
      expect(content.bottom, lessThanOrEqualTo(navigation.top));
      expect(tester.takeException(), isNull);
    }
  });

  testWidgets(
    'library shows liked and custom playlists before playback history',
    (tester) async {
      tester.view.physicalSize = const Size(440, 960);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);

      final gateway = FakeGateway(
        snapshot: {
          'queue': [],
          'history': [coast],
          'playlists': [
            {'id': 1, 'name': '喜欢', 'tracks': []},
            {'id': 2, 'name': '通勤歌单', 'tracks': []},
          ],
        },
      );
      await tester.pumpWidget(
        BiliMusicApp(controller: MusicController(gateway)),
      );
      await tester.pumpAndSettle();
      expect(find.text('首页'), findsWidgets);
      await tester.tap(find.text('音乐库'));
      await tester.pumpAndSettle();

      final liked = find.text('喜欢');
      final playlist = find.text('通勤歌单');
      final history = find.text('播放历史');
      expect(
        tester.getTopLeft(liked).dy,
        lessThan(tester.getTopLeft(playlist).dy),
      );
      expect(
        tester.getTopLeft(playlist).dy,
        lessThan(tester.getTopLeft(history).dy),
      );
      expect(find.text('海岸线'), findsNothing);

      await tester.ensureVisible(history);
      await tester.tap(history);
      await tester.pumpAndSettle();
      expect(find.text('海岸线'), findsOneWidget);
    },
  );

  for (final mode in ['light', 'dark']) {
    testWidgets(
      'narrow large-text $mode UI stays scrollable across main views',
      (tester) async {
        tester.view.physicalSize = const Size(320, 640);
        tester.view.devicePixelRatio = 1;
        tester.view.viewPadding = const FakeViewPadding(top: 26, bottom: 20);
        tester.view.padding = tester.view.viewPadding;
        tester.platformDispatcher.textScaleFactorTestValue = 2;
        addTearDown(tester.view.resetPhysicalSize);
        addTearDown(tester.view.resetDevicePixelRatio);
        addTearDown(tester.view.resetViewPadding);
        addTearDown(tester.view.resetPadding);
        addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
        final longTrack = {
          ...coast,
          'title': '很长的音乐名称与需要换行的作者信息测试',
          'artist': '雾岛 FM 和远处的蓝色星球',
        };
        final gateway = FakeGateway(
          snapshot: {
            'theme': mode,
            'queue': [
              {'id': 7, 'track': longTrack},
              {
                'id': 8,
                'track': {...coast, 'cid': 9},
              },
            ],
            'current_id': 7,
            'history': [longTrack, coast],
            'playlists': [
              {
                'id': 1,
                'name': '喜欢',
                'tracks': [coast],
              },
            ],
          },
        );
        await tester.pumpWidget(
          BiliMusicApp(controller: MusicController(gateway)),
        );
        await tester.pumpAndSettle();

        final currentTheme = Theme.of(tester.element(find.text('继续收听')));
        expect(
          currentTheme.brightness,
          mode == 'dark' ? Brightness.dark : Brightness.light,
        );
        expect(tester.takeException(), isNull);

        await tester.tap(find.byKey(const ValueKey('queue-tab')));
        await tester.pumpAndSettle();
        expect(find.byType(QueuePage), findsOneWidget);
        expect(find.byTooltip('歌曲操作'), findsWidgets);
        expect(tester.takeException(), isNull);
        await tester.tapAt(const Offset(12, 52));
        await tester.pumpAndSettle();

        await tester.tap(find.byTooltip('打开正在播放'));
        await tester.pumpAndSettle();
        expect(find.text('正在播放'), findsOneWidget);
        expect(tester.takeException(), isNull);
        await tester.scrollUntilVisible(
          find.byTooltip('下一首'),
          90,
          scrollable: find.byType(Scrollable).last,
        );
        await tester.pumpAndSettle();
        await tester.tap(find.byTooltip('下一首'));
        expect(gateway.requests.last['op'], 'next');
        await tester.tap(find.byTooltip('收起正在播放'));
        await tester.pumpAndSettle();

        await tester.tap(find.text('音乐库'));
        await tester.pumpAndSettle();
        await tester.scrollUntilVisible(
          find.text('我的歌单'),
          90,
          scrollable: find.byType(Scrollable).last,
        );
        expect(find.text('我的歌单'), findsOneWidget);
        expect(tester.takeException(), isNull);
        await tester.tap(find.byTooltip('设置'));
        await tester.pumpAndSettle();
        await tester.scrollUntilVisible(
          find.text('跟随系统'),
          100,
          scrollable: find.byType(Scrollable).last,
        );
        expect(find.text('跟随系统'), findsOneWidget);
        for (final label in ['微信', '支付宝']) {
          await tester.scrollUntilVisible(
            find.text(label),
            160,
            scrollable: find.byType(Scrollable).last,
          );
          await tester.pumpAndSettle();
          expect(find.text(label).hitTestable(), findsOneWidget);
        }
        expect(tester.takeException(), isNull);
      },
    );
  }

  testWidgets('the shell header shows the active tab title and actions', (
    tester,
  ) async {
    const location = Size(390, 844);
    tester.view.physicalSize = location;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    final gateway = FakeGateway();
    await tester.pumpWidget(BiliMusicApp(controller: MusicController(gateway)));
    await tester.pumpAndSettle();

    final settings = find.byTooltip('设置');
    void expectInHeader(Finder control) {
      expect(
        tester.getCenter(control).dy,
        closeTo(tester.getCenter(settings).dy, 1),
      );
    }

    expectInHeader(find.text('首页').first);
    expectInHeader(
      find.image(const AssetImage('assets/branding/bilimusic-mark.png')),
    );
    expect(find.text('首页'), findsNWidgets(2));
    expect(find.text('BiliMusic'), findsNothing);

    await tester.tap(find.byKey(const ValueKey('queue-tab')));
    await tester.pumpAndSettle();
    expectInHeader(find.text('播放列表').first);
    expect(find.text('播放列表'), findsNWidgets(2));
    expectInHeader(find.byTooltip('搜索音乐'));
    expectInHeader(find.text('清空'));

    await tester.tap(find.text('音乐库'));
    await tester.pumpAndSettle();
    expectInHeader(find.text('音乐库').first);
    expect(find.text('音乐库'), findsNWidgets(2));
    expectInHeader(find.byTooltip('新建歌单'));
    await tester.tap(find.byTooltip('新建歌单'));
    await tester.pumpAndSettle();
    expect(find.text('新建歌单'), findsOneWidget);
  });

  testWidgets(
    'the playback dock uses available space beside system navigation',
    (tester) async {
      tester.view.physicalSize = const Size(390, 844);
      tester.view.devicePixelRatio = 1;
      tester.view.viewPadding = const FakeViewPadding(bottom: 34);
      tester.view.padding = tester.view.viewPadding;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      addTearDown(tester.view.resetViewPadding);
      addTearDown(tester.view.resetPadding);
      final entry = {'id': 7, 'track': coast};
      final gateway = FakeGateway(
        snapshot: {
          'current_id': 7,
          'queue': [entry],
        },
      );
      await tester.pumpWidget(
        BiliMusicApp(controller: MusicController(gateway)),
      );
      await tester.pumpAndSettle();

      final queueTab = find.byKey(const ValueKey('queue-tab'));
      final dock = find.ancestor(
        of: queueTab,
        matching: find.byType(SurfacePanel),
      );
      final isIOS = debugDefaultTargetPlatformOverride == TargetPlatform.iOS;
      expect(tester.getRect(dock).bottom, isIOS ? 808 : 792);
      expect(find.byTooltip('播放').hitTestable(), findsOneWidget);
      expect(tester.getCenter(queueTab).dy, lessThan(810));
      await tester.tap(queueTab);
      await tester.pumpAndSettle();
      expect(find.byTooltip('搜索音乐'), findsOneWidget);
    },
    variant: const TargetPlatformVariant({
      TargetPlatform.iOS,
      TargetPlatform.android,
    }),
  );

  testWidgets(
    'search retains its field space when the keyboard hides the dock',
    (tester) async {
      tester.view.physicalSize = const Size(320, 640);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      addTearDown(tester.view.resetViewInsets);
      final gateway = FakeGateway();
      await tester.pumpWidget(
        BiliMusicApp(controller: MusicController(gateway)),
      );
      await tester.pumpAndSettle();

      await tester.tap(find.text('搜索音乐'));
      await tester.pumpAndSettle();
      tester.view.viewInsets = const FakeViewPadding(bottom: 225);
      await tester.pumpAndSettle();
      expect(find.text('音乐库'), findsNothing);
      expect(tester.takeException(), isNull);
      await tester.enterText(find.byType(EditableText), '海岸线');
      await tester.tap(find.byTooltip('提交搜索'));
      gateway.pendingSearch['海岸线']!.complete({
        'videos': [
          {...coast, 'cid': 0},
        ],
      });
      await tester.pumpAndSettle();
      expect(find.text('海岸线'), findsWidgets);
      expect(tester.takeException(), isNull);
      tester.view.resetViewInsets();
      await tester.pumpAndSettle();
      await tester.tap(find.text('海岸线').last);
      await tester.pumpAndSettle();
      final detail = find.byKey(const ValueKey('search-detail-card'));
      expect(detail, findsNothing);
      expect(
        gateway.requests,
        containsAllInOrder([
          {'op': 'detail', 'input': coast['bvid'], 'prefer_cached': true},
          {'op': 'play_now', 'track': coast},
        ]),
      );
      await tester.tap(find.byTooltip('曲目操作'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('查看分段'));
      await tester.pumpAndSettle();
      final bounds = tester.getRect(detail);
      expect(bounds.left, greaterThanOrEqualTo(20));
      expect(bounds.right, lessThanOrEqualTo(300));
      expect(bounds.height, lessThan(300));
      await tester.tap(find.byTooltip('关闭详情'));
      await tester.pumpAndSettle();
      expect(detail, findsNothing);
      expect(find.widgetWithText(TrackRow, '海岸线'), findsOneWidget);
      await tester.tap(find.byTooltip('曲目操作'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('加入播放列表'));
      await tester.pumpAndSettle();
      expect(
        gateway.requests,
        containsAllInOrder([
          {'op': 'append', 'track': coast},
          {'op': 'cache_audio', 'bvid': coast['bvid'], 'cid': coast['cid']},
        ]),
      );
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets('high contrast switches glass surfaces to opaque materials', (
    tester,
  ) async {
    final gateway = FakeGateway();
    await tester.pumpWidget(BiliMusicApp(controller: MusicController(gateway)));
    await tester.pumpAndSettle();
    expect(find.byType(BackdropFilter), findsOneWidget);

    tester.platformDispatcher.accessibilityFeaturesTestValue =
        const FakeAccessibilityFeatures(highContrast: true);
    addTearDown(tester.platformDispatcher.clearAccessibilityFeaturesTestValue);
    await tester.pumpAndSettle();
    expect(find.byType(BackdropFilter), findsNothing);
    expect(find.text('搜索音乐'), findsOneWidget);
  });

  testWidgets(
    'home-screen player link opens the restored queue on cold start',
    (tester) async {
      tester.platformDispatcher.defaultRouteNameTestValue =
          'bilimusic://app/playing';
      addTearDown(tester.platformDispatcher.clearDefaultRouteNameTestValue);
      final gateway = FakeGateway(
        snapshot: {
          'queue': [
            {'id': 7, 'track': coast},
          ],
          'current_id': 7,
          'position_ms': 102000,
        },
      );

      await tester.pumpWidget(
        BiliMusicApp(controller: MusicController(gateway)),
      );
      await tester.pumpAndSettle();

      expect(find.text('正在播放'), findsOneWidget);
      expect(find.text('01:42'), findsOneWidget);
    },
  );

  testWidgets('a player path for an unknown widget authority remains on Home', (
    tester,
  ) async {
    tester.platformDispatcher.defaultRouteNameTestValue =
        'bilimusic://other/playing';
    addTearDown(tester.platformDispatcher.clearDefaultRouteNameTestValue);

    await tester.pumpWidget(
      BiliMusicApp(controller: MusicController(FakeGateway())),
    );
    await tester.pumpAndSettle();

    expect(find.text('首页'), findsWidgets);
    expect(find.text('正在播放'), findsNothing);
  });

  test('a late search result cannot replace the current query', () async {
    final gateway = FakeGateway();
    final controller = MusicController(gateway);
    await controller.initialize();

    final first = controller.search('旧');
    final second = controller.search('新');
    gateway.pendingSearch['新']!.complete({
      'videos': [coast],
    });
    await second;
    gateway.pendingSearch['旧']!.complete({'videos': []});
    await first;

    expect(controller.results.value.single.title, '海岸线');
    controller.dispose();
  });

  testWidgets('home and queue search use the queue before Bilibili', (
    tester,
  ) async {
    final gateway = FakeGateway(
      snapshot: {
        'queue': [
          {'id': 7, 'track': coast},
          {
            'id': 8,
            'track': {...coast, 'cid': 5, 'title': '海岸线（现场）'},
          },
        ],
      },
    );
    await tester.pumpWidget(BiliMusicApp(controller: MusicController(gateway)));
    await tester.pumpAndSettle();

    await tester.tap(find.text('搜索音乐或粘贴链接'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(EditableText), '  海岸 fm  ');
    await tester.tap(find.byTooltip('提交搜索'));
    await tester.pumpAndSettle();
    expect(find.text('播放列表中的歌曲'), findsOneWidget);
    expect(gateway.pendingSearch, isEmpty);
    await tester.tap(find.widgetWithText(TrackRow, '海岸线（现场）'));
    await tester.pumpAndSettle();
    expect(gateway.requests.last, {'op': 'select', 'id': 8});

    await tester.tap(find.byTooltip('返回'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('queue-tab')));
    await tester.pumpAndSettle();
    expect(find.byType(QueuePage), findsOneWidget);
    await tester.tap(find.byTooltip('搜索音乐'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byType(EditableText), '远方');
    await tester.tap(find.byTooltip('提交搜索'));
    gateway.pendingSearch['远方']!.complete({
      'videos': [
        {...coast, 'bvid': 'BV1GJ411x7h7', 'title': '远方'},
      ],
    });
    await tester.pumpAndSettle();
    expect(find.text('B 站搜索结果'), findsOneWidget);
    expect(find.widgetWithText(TrackRow, '远方'), findsOneWidget);
    expect(find.widgetWithText(TrackRow, '海岸线（现场）'), findsNothing);
    await tester.tap(find.byTooltip('返回'));
    await tester.pumpAndSettle();
    expect(find.byType(QueuePage), findsOneWidget);
    expect(find.widgetWithText(TrackRow, '海岸线（现场）'), findsOneWidget);
  });

  testWidgets(
    'search caches only the selected song without changing the queue',
    (tester) async {
      final gateway = FakeGateway();
      final controller = MusicController(gateway);
      await tester.pumpWidget(BiliMusicApp(controller: controller));
      await tester.pumpAndSettle();
      await tester.tap(find.text('搜索音乐或粘贴链接'));
      await tester.pumpAndSettle();

      final search = controller.search('海岸线');
      gateway.pendingSearch['海岸线']!.complete({
        'videos': [
          {...coast, 'cid': 0},
          {...coast, 'cid': 0, 'bvid': 'BV1GJ411x7h7', 'title': '另一首歌'},
        ],
      });
      await search;
      await tester.pumpAndSettle();

      await tester.tap(find.byTooltip('缓存歌曲').first);
      await tester.pumpAndSettle();
      expect(gateway.requests.last, {
        'op': 'cache_audio',
        'bvid': coast['bvid'],
      });
      expect(find.byTooltip('已缓存'), findsOneWidget);
      expect(find.byTooltip('缓存歌曲'), findsOneWidget);
      expect(controller.snapshot.value.queue, isEmpty);
    },
  );

  testWidgets(
    'cached library plays an exact segment and clears only the selected segment',
    (tester) async {
      await tester.binding.setSurfaceSize(const Size(375, 667));
      addTearDown(() => tester.binding.setSurfaceSize(null));
      final secondSegment = {...coast, 'cid': 4, 'title': '另一段缓存'};
      final gateway = FakeGateway(snapshot: {'queue': [], 'ui_language': 'en'});
      gateway.cacheEntries.addAll([
        {'track': coast, 'size': 1048576, 'first_segment': true},
        {'track': secondSegment, 'size': 1048576, 'first_segment': false},
      ]);
      await tester.pumpWidget(
        BiliMusicApp(controller: MusicController(gateway)),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.text('Library'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Cached'));
      await tester.pumpAndSettle();

      await tester.tap(find.byTooltip('Play 另一段缓存'));
      await tester.pumpAndSettle();
      expect(gateway.requests.last, {'op': 'play_now', 'track': secondSegment});
      await tester.tap(find.byTooltip('Close now playing'));
      await tester.pumpAndSettle();
      expect(find.text('Clear selected (0)'), findsOneWidget);

      await tester.tap(find.text('海岸线'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Clear selected (1)'));
      await tester.pumpAndSettle();
      expect(gateway.requests.last, {
        'op': 'clear_audio_cache',
        'tracks': [
          {'bvid': coast['bvid'], 'cid': 3},
        ],
      });
      expect(find.text('海岸线'), findsNothing);
      expect(find.byTooltip('Play 另一段缓存'), findsOneWidget);
    },
  );

  testWidgets(
    'cache management clears selected songs and confirms clearing all',
    (tester) async {
      final gateway = FakeGateway();
      gateway.cacheEntries.addAll([
        {'track': coast, 'size': 1048576, 'first_segment': true},
        {
          'track': {...coast, 'cid': 4, 'title': '另一段缓存'},
          'size': 1048576,
          'first_segment': false,
        },
      ]);
      await tester.pumpWidget(
        BiliMusicApp(controller: MusicController(gateway)),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('设置'));
      await tester.pumpAndSettle();
      await tester.scrollUntilVisible(
        find.text('缓存管理'),
        160,
        scrollable: find.byType(Scrollable).last,
      );
      await tester.ensureVisible(find.text('缓存管理'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('缓存管理'));
      await tester.pumpAndSettle();

      expect(find.text('2 首 · 2.0 MB'), findsOneWidget);
      await tester.tap(find.text('海岸线'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('清理所选（1）'));
      await tester.pumpAndSettle();
      expect(gateway.requests.last, {
        'op': 'clear_audio_cache',
        'tracks': [
          {'bvid': coast['bvid'], 'cid': 3},
        ],
      });
      expect(find.text('海岸线'), findsNothing);
      expect(find.text('另一段缓存'), findsOneWidget);

      await tester.tap(find.text('清空全部'));
      await tester.pumpAndSettle();
      expect(find.text('清空全部歌曲缓存？'), findsOneWidget);
      expect(gateway.cacheEntries.length, 1);
      await tester.tap(find.text('确认'));
      await tester.pumpAndSettle();
      expect(gateway.requests.last, {'op': 'clear_audio_cache'});
      expect(find.text('暂无缓存的歌曲。'), findsOneWidget);
    },
  );
}
