import 'package:bilimusic/main.dart';
import 'package:bilimusic/music_controller.dart';
import 'package:flutter_test/flutter_test.dart';

const _track = {
  'bvid': 'BV1GJ411x7h7',
  'cid': 20,
  'title': '测试曲目',
  'artist': '测试作者',
  'cover_url': '',
  'duration_ms': 45000,
};
const _cursor = {'max': 100, 'view_at': 200, 'business': 'archive'};

class _LibraryGateway implements MobileGateway {
  final requests = <Json>[];
  bool guest = false;

  @override
  Stream<Json> get playback => const Stream.empty();

  @override
  Future<Json> call(Json request) async {
    requests.add(request);
    return switch (request['op']) {
      'remote_following' => {
        'revision': 7,
        'folders': [
          {'id': 99, 'title': '测试作者', 'count': 0},
        ],
      },
      'remote_save_creator' => {'id': 10},
      'snapshot' when requests.any((r) => r['op'] == 'remote_save_creator') => {
        'queue': [],
        'playlists': [
          {
            'id': 10,
            'name': '测试作者',
            'creator_id': 99,
            'tracks': [_track],
          },
        ],
      },
      'remote_favorite_folders' => {
        'revision': 7,
        'folders': [
          {'id': 9, 'title': '测试收藏夹', 'count': 2},
        ],
      },
      'remote_favorite_items' => {
        'revision': 7,
        'items': [_track],
        'has_more': true,
      },
      'remote_favorite_tracks' => {
        'tracks': [
          _track,
          {..._track, 'cid': 21},
        ],
        'skipped': 1,
      },
      'remote_history' when request['cursor'] == null => {
        'revision': 7,
        'items': [],
        'next_cursor': _cursor,
      },
      'remote_history' => {
        'revision': 7,
        'items': [
          {..._track, 'position_ms': 12000, 'page': 2},
        ],
      },
      'remote_resolve' => {'track': _track, 'position_ms': 12000},
      'cache_audio' => {'cached': true, 'cid': request['cid']},
      'remote_watch_later' when guest => throw const MusicServiceException(
        '请先登录哔哩哔哩账号',
        code: 'account_required',
      ),
      'auth_status' => {'status': 'guest'},
      _ => {},
    };
  }
}

Future<void> _open(
  WidgetTester tester,
  _LibraryGateway gateway,
  String name,
) async {
  await tester.pumpWidget(BiliMusicApp(controller: MusicController(gateway)));
  await tester.pumpAndSettle();
  await tester.tap(find.text('音乐库'));
  await tester.pumpAndSettle();
  await tester.scrollUntilVisible(find.text(name), 120);
  await tester.pumpAndSettle();
  await tester.tap(find.text(name));
  await tester.pumpAndSettle();
}

void main() {
  testWidgets('save and refresh a followed creator without downloading', (
    tester,
  ) async {
    final gateway = _LibraryGateway();
    await _open(tester, gateway, '我关注的 UP 主');
    await tester.tap(find.text('保存为歌单'));
    await tester.pumpAndSettle();
    expect(find.text('测试曲目'), findsOneWidget);
    await tester.tap(find.text('播放全部'));
    await tester.pumpAndSettle();
    final saves = gateway.requests
        .where((r) => r['op'] == 'remote_save_creator')
        .toList();
    expect(saves.first['revision'], 7);
    expect(saves.last['id'], 10);
    expect(saves.last['mid'], 99);
    expect(gateway.requests.any((r) => r['op'] == 'play_now'), isTrue);
    expect(gateway.requests.any((r) => r['op'] == 'cache_audio'), isFalse);
  });

  testWidgets('append a whole folder using the separate batch request', (
    tester,
  ) async {
    final gateway = _LibraryGateway();
    await _open(tester, gateway, 'B 站收藏夹');
    await tester.tap(find.text('测试收藏夹'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('全部加入播放列表'));
    await tester.pumpAndSettle();
    final append = gateway.requests.singleWhere(
      (request) => request['op'] == 'append_tracks',
    );
    expect(append['revision'], 7);
    expect(
      records(append['tracks'], Track.fromJson).map((track) => track.cid),
      [20, 21],
    );
    expect(
      gateway.requests.where((request) => request['op'] == 'replace_queue'),
      isEmpty,
    );
    expect(
      gateway.requests
          .where((request) => request['op'] == 'cache_audio')
          .map((request) => request['cid']),
      [20, 21],
    );
    expect(find.text('已加入 2 首，跳过 1 项'), findsOneWidget);
  });

  testWidgets(
    'load more after an empty history page and resume the original part',
    (tester) async {
      final gateway = _LibraryGateway();
      await _open(tester, gateway, 'B 站观看历史');
      await tester.tap(find.text('加载更多'));
      await tester.pumpAndSettle();
      expect(
        gateway.requests.lastWhere(
          (request) => request['op'] == 'remote_history',
        )['cursor'],
        _cursor,
      );
      expect(find.text('继续播放 · 00:12'), findsOneWidget);
      await tester.tap(find.text('测试曲目'));
      await tester.pumpAndSettle();
      final resolved = gateway.requests.singleWhere(
        (request) => request['op'] == 'remote_resolve',
      );
      expect(object(resolved['item'])['cid'], 20);
      final play = gateway.requests.singleWhere(
        (request) => request['op'] == 'play_now',
      );
      expect(object(play['track'])['cid'], 20);
      expect(play['position_ms'], 12000);
      expect(play['revision'], 7);
    },
  );

  testWidgets('watch later shows a sign-in action to a guest', (tester) async {
    final gateway = _LibraryGateway()..guest = true;
    await _open(tester, gateway, '稍后再看');
    expect(find.text('请先登录哔哩哔哩账号'), findsOneWidget);
    await tester.tap(find.text('哔哩哔哩登录'));
    await tester.pumpAndSettle();
    expect(find.text('登录哔哩哔哩'), findsOneWidget);
    expect(
      gateway.requests.any((request) => request['op'] == 'auth_start'),
      isTrue,
    );
  });
}
