import 'package:bilimusic/main.dart';
import 'package:bilimusic/mobile_pages.dart';
import 'package:bilimusic/music_controller.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart' show Scrollable, Size, TextField;

class _LanGateway implements MobileGateway {
  final requests = <Json>[];
  Json? computer;
  bool revoked = false;

  @override
  Stream<Json> get playback => const Stream.empty();

  @override
  Future<Json> call(Json request) async {
    requests.add(request);
    switch (request['op']) {
      case 'lan_pair':
        computer = {'address': '192.168.0.20:48669', 'last_sync': 100};
      case 'lan_forget':
        computer = null;
      case 'lan_sync' when revoked:
        throw const MusicServiceException('电脑已解除配对', code: 'lan_unpaired');
      case 'snapshot':
        return {
          'queue': [
            {
              'id': 7,
              'track': {
                'bvid': 'BV1xx411c7mD',
                'cid': 3,
                'title': '海岸线',
                'artist': '雾岛 FM',
                'duration_ms': 256000,
              },
            },
          ],
          'current_id': 7,
          'position_ms': 102000,
        };
    }
    return {'computer': computer};
  }

  int count(String operation) =>
      requests.where((request) => request['op'] == operation).length;
}

void main() {
  testWidgets('pair, sync in foreground, and forget while retaining playback', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(390, 844);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    final gateway = _LanGateway();
    final controller = MusicController(gateway);
    await tester.pumpWidget(BiliMusicApp(controller: controller));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('设置'));
    await tester.pumpAndSettle();

    final entry = find.text('局域网同步');
    await tester.scrollUntilVisible(
      entry,
      120,
      scrollable: find
          .descendant(
            of: find.byType(SettingsPage),
            matching: find.byType(Scrollable),
          )
          .first,
    );
    await tester.tap(entry);
    await tester.pumpAndSettle();
    final name = find.widgetWithText(TextField, '手机名称');
    final code = find.widgetWithText(TextField, '粘贴电脑上的配对码');
    await tester.ensureVisible(name);
    await tester.enterText(name, '测试手机');
    await tester.enterText(code, 'test-invite');
    await tester.pumpAndSettle();
    await tester.ensureVisible(find.text('配对并同步'));
    await tester.tap(find.text('配对并同步'));
    await tester.pumpAndSettle();

    expect(
      gateway.requests.singleWhere((request) => request['op'] == 'lan_pair'),
      {'op': 'lan_pair', 'code': 'test-invite', 'name': '测试手机'},
    );
    expect(find.text('已配对 · 192.168.0.20:48669'), findsOneWidget);
    await tester.tap(find.text('立即同步'));
    await tester.pumpAndSettle();
    expect(gateway.count('lan_sync'), 1);
    await tester.pump(const Duration(seconds: 30));
    await tester.pumpAndSettle();
    expect(gateway.count('lan_sync'), 2);
    controller.lan.setForeground(false);
    await tester.pump(const Duration(seconds: 30));
    expect(gateway.count('lan_sync'), 2);
    controller.lan.setForeground(true);
    await tester.pumpAndSettle();
    expect(gateway.count('lan_sync'), 3);

    gateway.revoked = true;
    await tester.pump(const Duration(seconds: 30));
    await tester.pumpAndSettle();
    expect(find.text('电脑已解除配对'), findsOneWidget);
    expect(gateway.count('lan_sync'), 4);
    await tester.pump(const Duration(seconds: 30));
    expect(gateway.count('lan_sync'), 4);

    await tester.tap(find.text('解除配对'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('确认'));
    await tester.pumpAndSettle();
    expect(gateway.count('lan_forget'), 1);
    expect(code, findsOneWidget);
    await tester.pump(const Duration(seconds: 30));
    expect(gateway.count('lan_sync'), 4);
    expect(controller.snapshot.value.current?.track.title, '海岸线');
    expect(controller.position.value, 102000);
    expect(gateway.count('play') + gateway.count('pause'), 0);
    expect(tester.takeException(), isNull);
  });
}
