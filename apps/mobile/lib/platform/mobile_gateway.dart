import 'dart:async';
import 'dart:convert';

import '../music_controller.dart';
import 'generated/mobile_api.g.dart';

class NativeMobileGateway extends MobileFlutterApi implements MobileGateway {
  NativeMobileGateway() {
    MobileFlutterApi.setUp(this);
  }

  final _host = MobileHostApi();
  final _playback = StreamController<Json>.broadcast();

  @override
  Stream<Json> get playback => _playback.stream;

  @override
  void playbackChanged(String event) {
    try {
      _playback.add(object(jsonDecode(event)));
    } on FormatException {
      _playback.add({'status': 'error', 'error': '播放状态响应无效'});
    }
  }

  @override
  Future<Json> call(Json request) async {
    final response = object(jsonDecode(await _host.call(jsonEncode(request))));
    if (response['ok'] != true) {
      final error = object(response['error']);
      throw MusicServiceException(
        error['message'] as String? ?? '播放服务请求失败',
        code: error['code'] as String?,
      );
    }
    return object(response['data']);
  }
}
