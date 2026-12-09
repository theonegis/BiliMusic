import 'dart:async';

import 'package:bilimusic/main.dart';
import 'package:bilimusic/music_controller.dart';
import 'package:flutter_test/flutter_test.dart';

class _AccountGateway implements MobileGateway {
  final requests = <Json>[];
  final pendingPolls = <Completer<Json>>[];
  var starts = 0;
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
  await tester.tap(find.text('扫码登录'));
  await tester.pumpAndSettle();
  final semantics = tester.ensureSemantics();
  try {
    await tester.pump();
    expect(find.bySemanticsLabel('哔哩哔哩登录二维码'), findsOneWidget);
  } finally {
    semantics.dispose();
  }
}

void main() {
  testWidgets('scan, confirm and log out without changing playback', (
    tester,
  ) async {
    final gateway = _AccountGateway();
    await _openLogin(tester, gateway);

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
    expect(find.text('扫码登录'), findsOneWidget);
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
