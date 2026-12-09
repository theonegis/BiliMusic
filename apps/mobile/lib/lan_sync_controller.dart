part of 'music_controller.dart';

class LanSyncController {
  LanSyncController(this._gateway);

  static const _interval = Duration(seconds: 30);

  final MobileGateway _gateway;
  final computer = signal<Json?>(null);
  final ready = signal(false);
  final busy = signal(false);
  final error = signal<String?>(null);
  Timer? _timer;
  bool _foreground = true;
  bool _revoked = false;
  bool _disposed = false;

  bool get _shouldSync => _foreground && !_revoked && computer.value != null;

  Future<void> initialize() async {
    if (ready.value || busy.value || _disposed) return;
    await _request({'op': 'lan_status'});
    if (!_disposed && _shouldSync) await sync();
  }

  void setForeground(bool active) {
    if (_disposed || _foreground == active) return;
    _foreground = active;
    _timer?.cancel();
    if (active) {
      if (!ready.value) {
        unawaited(initialize());
      } else if (_shouldSync) {
        unawaited(sync());
      }
    }
  }

  Future<void> pair(String code, String name) =>
      _request({'op': 'lan_pair', 'code': code, 'name': name});

  Future<void> sync() => _request({'op': 'lan_sync'});

  Future<void> forget() => _request({'op': 'lan_forget'});

  Future<void> _request(Json request) async {
    if (_disposed || busy.value) return;
    _timer?.cancel();
    busy.value = true;
    error.value = null;
    try {
      final response = await _gateway.call(request);
      if (_disposed) return;
      final peer = response['computer'];
      computer.value = peer is Map ? object(peer) : null;
      _revoked = false;
      ready.value = true;
    } catch (failure) {
      if (!_disposed) {
        if (failure is MusicServiceException &&
            failure.code == 'lan_unpaired') {
          _revoked = true;
        }
        error.value = failure is MusicServiceException
            ? failure.message
            : '暂时无法同步，请稍后重试';
      }
    } finally {
      if (!_disposed) {
        busy.value = false;
        if (_shouldSync) {
          _timer = Timer(_interval, () => unawaited(sync()));
        }
      }
    }
  }

  void dispose() {
    _disposed = true;
    _timer?.cancel();
    computer.dispose();
    ready.dispose();
    busy.dispose();
    error.dispose();
  }
}
