import 'package:bilimusic/main.dart';
import 'package:bilimusic/music_controller.dart';
import 'package:flutter_test/flutter_test.dart';

class _PlaybackFailureGateway implements MobileGateway {
  final operations = <String>[];

  static const _snapshot = {
    'ui_language': 'en',
    'current_id': 1,
    'queue': [
      {
        'id': 1,
        'track': {
          'bvid': 'BV1xx411c7mD',
          'cid': 3,
          'title': '海岸线',
          'duration_ms': 125000,
        },
      },
    ],
  };

  @override
  Stream<Json> get playback => const Stream.empty();

  @override
  Future<Json> call(Json request) async {
    final op = request['op'] as String;
    operations.add(op);
    return switch (op) {
      'snapshot' => {
        'snapshot': _snapshot,
        'status': 'error',
        'position_ms': 23000,
        'error': '播放列表中没有后续可播放的曲目\n没有可用的音轨',
      },
      'play' => {
        'snapshot': _snapshot,
        'status': 'playing',
        'position_ms': 23000,
      },
      _ => {},
    };
  }
}

void main() {
  testWidgets('home retries playback after the queue is exhausted', (
    tester,
  ) async {
    final gateway = _PlaybackFailureGateway();
    await tester.pumpWidget(BiliMusicApp(controller: MusicController(gateway)));
    await tester.pumpAndSettle();

    final message = find.text(
      'There are no more playable tracks in the queue.\n'
      'No audio track is available.',
    );
    expect(message, findsOneWidget);
    final retry = find.text('Retry');
    await tester.ensureVisible(retry);
    await tester.tap(retry);
    await tester.pumpAndSettle();

    expect(gateway.operations.last, 'play');
    expect(message, findsNothing);
  });
}
