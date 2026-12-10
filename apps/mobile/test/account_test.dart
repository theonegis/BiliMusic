import 'dart:async';

import 'package:bilimusic/main.dart';
import 'package:bilimusic/music_controller.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

class _AccountGateway implements MobileGateway {
  final requests = <Json>[];
  final pendingPolls = <Completer<Json>>[];
  var starts = 0;
  String? loginUrl;
  Json account = {'status': 'guest'};

  @override
  Stream<Json> get playback => const Stream.empty();

  @override
  Future<Json> call(Json request) async {
    requests.add(request);
    switch (request['op']) {
      case 'auth_status':
        return account;
      case 'auth_start':
        return {
          'attempt_id': 'attempt-${++starts}',
          'expires_in': 180,
          'modules': List.filled(21, '101010101010101010101'),
          'login_url': loginUrl,
        };
      case 'auth_poll':
        final result = Completer<Json>();
        pendingPolls.add(result);
        return result.future;
      case 'auth_logout':
        return account = {'status': 'guest'};
      default:
        return {};
    }
  }
}

Future<void> _openLogin(WidgetTester tester, _AccountGateway gateway) async {
  await tester.pumpWidget(BiliMusicApp(controller: MusicController(gateway)));
  await tester.pumpAndSettle();
  await tester.tap(find.byTooltip('设置'));
  await tester.pumpAndSettle();
  await tester.tap(find.text('登录哔哩哔哩'));
  await tester.pumpAndSettle();
}

Future<void> _expectQr(WidgetTester tester) async {
  final semantics = tester.ensureSemantics();
  try {
    await tester.pump();
    expect(find.bySemanticsLabel('哔哩哔哩登录二维码'), findsOneWidget);
  } finally {
    semantics.dispose();
  }
}

void main() {
  testWidgets('opens the confirmation link and keeps the original attempt', (
    tester,
  ) async {
    const url =
        'https://account.bilibili.com/h5/account-h5/auth/scan-web?qrcode_key=test';
    const launcher = MethodChannel('plugins.flutter.io/url_launcher');
    final messenger = tester.binding.defaultBinaryMessenger;
    final launches = <MethodCall>[];
    messenger.setMockMethodCallHandler(launcher, (call) async {
      launches.add(call);
      return call.arguments['universalLinksOnly'] == false;
    });
    addTearDown(() => messenger.setMockMethodCallHandler(launcher, null));
    final gateway = _AccountGateway()..loginUrl = url;
    await _openLogin(tester, gateway);
    expect(launches.single.arguments['url'], url);
    expect(launches.single.arguments['universalLinksOnly'], isTrue);
    await tester.tap(find.text('打开哔哩哔哩确认页'));
    await tester.pumpAndSettle();
    expect(launches.last.arguments['url'], url);
    expect(launches.last.arguments['universalLinksOnly'], isFalse);
    await tester.tap(find.text('改用二维码'));
    await _expectQr(tester);
    expect(gateway.starts, 1);
    await tester.tap(find.text('取消登录'));
    await tester.pumpAndSettle();
  });

  testWidgets('scan, confirm and log out without changing playback', (
    tester,
  ) async {
    final gateway = _AccountGateway();
    await _openLogin(tester, gateway);
    await _expectQr(tester);

    await tester.pump(const Duration(seconds: 3));
    gateway.pendingPolls.single.complete({'status': 'scanned'});
    await tester.pumpAndSettle();
    expect(find.text('已扫码，请在哔哩哔哩 App 确认'), findsOneWidget);

    await tester.pump(const Duration(seconds: 3));
    gateway.account = {
      'status': 'logged_in',
      'account': {'uid': 100, 'name': '测试听众'},
      'persistent': true,
    };
    gateway.pendingPolls.last.complete(gateway.account);
    await tester.pumpAndSettle();
    expect(find.text('测试听众'), findsOneWidget);

    await tester.tap(find.text('退出登录'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('确认'));
    await tester.pumpAndSettle();
    expect(find.text('登录哔哩哔哩'), findsOneWidget);
    expect(
      gateway.requests.map((request) => request['op']),
      isNot(contains('pause')),
    );
  });

  testWidgets('expire, retry, then ignore a response after cancel', (
    tester,
  ) async {
    final gateway = _AccountGateway();
    await _openLogin(tester, gateway);
    await _expectQr(tester);

    await tester.pump(const Duration(seconds: 3));
    gateway.pendingPolls.single.complete({'status': 'expired'});
    await tester.pumpAndSettle();
    expect(find.text('二维码已过期'), findsOneWidget);
    await tester.tap(find.text('重新获取二维码'));
    await tester.pumpAndSettle();
    await tester.pump(const Duration(seconds: 3));

    await tester.tap(find.text('取消登录'));
    await tester.pumpAndSettle();
    gateway.pendingPolls.last.complete({'status': 'scanned'});
    await tester.pump(const Duration(seconds: 10));
    expect(find.text('设置'), findsOneWidget);
    expect(gateway.pendingPolls, hasLength(2));
    expect(
      gateway.requests.where((entry) => entry['op'] == 'auth_cancel').last,
      {'op': 'auth_cancel', 'attempt_id': 'attempt-2'},
    );
    expect(tester.takeException(), isNull);
  });
}
