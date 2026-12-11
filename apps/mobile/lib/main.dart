import 'dart:async';

// ShadApp's ThemeMode still uses the Flutter SDK type.
// ignore: deprecated_member_use
import 'package:flutter/material.dart' as legacy show ThemeMode;
import 'package:flutter_hooks/flutter_hooks.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:shadcn_ui/shadcn_ui.dart';
import 'package:signals_flutter/signals_flutter.dart';

import 'mobile_pages.dart';
import 'music_controller.dart';
import 'platform/mobile_gateway.dart';
import 'ui_language.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(BiliMusicApp(controller: MusicController(NativeMobileGateway())));
}

class BiliMusicApp extends HookWidget {
  const BiliMusicApp({super.key, required this.controller});

  final MusicController controller;

  @override
  Widget build(BuildContext context) {
    final router = useMemoized(
      () => GoRouter(
        initialLocation: '/',
        redirect: (_, state) {
          final link = state.uri;
          if (link.scheme != 'bilimusic') return null;
          return link.host == 'app' && link.path == '/playing'
              ? '/playing'
              : '/';
        },
        routes: [
          StatefulShellRoute.indexedStack(
            builder: (context, state, shell) =>
                MobileShell(controller: controller, shell: shell),
            branches: [
              StatefulShellBranch(
                routes: [
                  GoRoute(path: '/', builder: (_, _) => HomePage(controller)),
                ],
              ),
              StatefulShellBranch(
                routes: [
                  GoRoute(
                    path: '/queue',
                    builder: (_, _) => QueuePage(controller, showHeader: false),
                  ),
                ],
              ),
              StatefulShellBranch(
                routes: [
                  GoRoute(
                    path: '/library',
                    builder: (_, _) => LibraryPage(controller),
                  ),
                ],
              ),
            ],
          ),
          GoRoute(path: '/search', builder: (_, _) => SearchPage(controller)),
          GoRoute(
            path: '/playing',
            builder: (_, _) => NowPlayingPage(controller),
          ),
          GoRoute(
            path: '/settings',
            builder: (_, _) => SettingsPage(controller),
          ),
          GoRoute(
            path: '/audio-cache',
            builder: (_, _) => AudioCachePage(controller),
          ),
          GoRoute(
            path: '/lan-sync',
            builder: (_, _) => LanSyncPage(controller.lan),
          ),
          GoRoute(
            path: '/bilibili-login',
            builder: (_, _) => BilibiliLoginPage(controller),
          ),
          GoRoute(
            path: '/bilibili-library/:source',
            builder: (_, state) => RemoteLibraryPage(
              controller,
              RemoteLibrarySource.values.firstWhere(
                (source) => source.name == state.pathParameters['source'],
                orElse: () => RemoteLibrarySource.favorites,
              ),
            ),
          ),
        ],
      ),
      [controller],
    );
    useEffect(() {
      final lifecycle = AppLifecycleListener(
        onStateChange: (state) =>
            controller.lan.setForeground(state == AppLifecycleState.resumed),
      );
      unawaited(controller.initialize());
      return () {
        lifecycle.dispose();
        router.dispose();
        controller.dispose();
      };
    }, [controller, router]);

    return SignalBuilder(
      builder: (context) {
        final snapshot = controller.snapshot.value;
        final mode = switch (snapshot.theme) {
          'dark' => ThemeMode.dark,
          'light' => ThemeMode.light,
          _ => ThemeMode.system,
        };
        final accent = ThemeAccent.fromName(snapshot.themeAccent);
        return ShadApp.custom(
          themeMode: legacy.ThemeMode.values.byName(mode.name),
          appBuilder: (context) => MaterialApp.router(
            routerConfig: router,
            debugShowCheckedModeBanner: false,
            title: 'BiliMusic',
            locale: snapshot.uiLanguage.locale,
            supportedLocales: UiLanguage.values.map(
              (language) => language.locale,
            ),
            localizationsDelegates: GlobalMaterialLocalizations.delegates,
            themeMode: mode,
            theme: musicTheme(Brightness.light, accent: accent),
            darkTheme: musicTheme(Brightness.dark, accent: accent),
          ),
        );
      },
    );
  }
}
