part of 'mobile_pages.dart';

class _AccountSettings extends StatefulWidget {
  const _AccountSettings(this.controller);

  final MusicController controller;

  @override
  State<_AccountSettings> createState() => _AccountSettingsState();
}

class _AccountSettingsState extends State<_AccountSettings> {
  Json _account = const {};
  Object? _error;
  bool _busy = true;

  @override
  void initState() {
    super.initState();
    unawaited(_refresh());
  }

  Future<void> _refresh() => _request('auth_status');

  Future<void> _request(String op) async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final account = await widget.controller.accountRequest(op);
      if (!mounted) return;
      setState(() => _account = account);
    } catch (error) {
      if (!mounted) return;
      setState(() => _error = error);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _logIn() async {
    await context.push<void>('/bilibili-login');
    if (mounted) await _refresh();
  }

  Future<void> _logOut() async {
    if (!await _confirm(
          context,
          context.tr('退出哔哩哔哩登录？', 'Sign out of Bilibili?'),
        ) ||
        !mounted) {
      return;
    }
    await _request('auth_logout');
  }

  @override
  Widget build(BuildContext context) {
    final profile = object(_account['account']);
    final loggedIn = _account['status'] == 'logged_in';
    final expired = _account['status'] == 'expired';
    final name = profile['name'] as String?;
    return SurfacePanel(
      child: Column(
        children: [
          if (loggedIn) ...[
            _LibraryTile(
              icon: Icons.person_rounded,
              title: name == null || name.isEmpty
                  ? context.tr('已登录', 'Signed in')
                  : name,
              subtitle: _account['persistent'] == true
                  ? context.tr('已登录哔哩哔哩', 'Signed in to Bilibili')
                  : context.tr('已登录 · 本次打开期间有效', 'Signed in for this session'),
            ),
            const _TrackDivider(),
            _LibraryTile(
              icon: Icons.logout_rounded,
              title: context.tr('退出登录', 'Sign out'),
              onTap: _busy ? null : _logOut,
            ),
          ] else
            _LibraryTile(
              icon: Icons.login_rounded,
              title: _busy
                  ? context.tr('正在检查登录状态', 'Checking sign-in status')
                  : context.tr('登录哔哩哔哩', 'Sign in to Bilibili'),
              subtitle: expired
                  ? context.tr(
                      '登录已过期，请重新登录',
                      'Your session expired. Sign in again.',
                    )
                  : context.tr(
                      '无需登录即可收听公开视频的音频',
                      'You can listen to public videos without signing in',
                    ),
              onTap: _busy ? null : _logIn,
            ),
          if (_error case final error?)
            Padding(
              padding: const EdgeInsets.fromLTRB(12, 0, 12, 12),
              child: _ErrorPanel(
                _accountError(context, error),
                retry: _refresh,
              ),
            ),
        ],
      ),
    );
  }
}

String _accountError(BuildContext context, Object error) => switch (error) {
  MusicServiceException(code: 'invalid_qr') => context.tr(
    '二维码响应无效，请重新获取',
    'Invalid QR code. Request a new one.',
  ),
  MusicServiceException(:final message) => context.serviceError(message),
  _ => context.tr(
    '暂时无法连接账号服务，请稍后再试',
    'The account service is unavailable. Try again later.',
  ),
};

enum _LoginPhase { loading, waiting, scanned, reconnecting, expired, failed }

class BilibiliLoginPage extends StatefulWidget {
  const BilibiliLoginPage(this.controller, {super.key});

  final MusicController controller;

  @override
  State<BilibiliLoginPage> createState() => _BilibiliLoginPageState();
}

class _BilibiliLoginPageState extends State<BilibiliLoginPage> {
  static const _pollDelay = Duration(seconds: 2);
  static final _binaryRow = RegExp(r'^[01]+$');

  late final AppLifecycleListener _lifecycle;
  _LoginPhase _phase = _LoginPhase.loading;
  Timer? _nextPoll;
  Timer? _expiration;
  List<String> _modules = const [];
  Uri? _loginLink;
  bool _showQr = false;
  bool _opening = false;
  bool _appUnavailable = false;
  String? _attempt;
  Object? _error;
  DateTime? _deadline;
  var _foreground = true;
  var _leaving = false;
  var _generation = 0;
  int? _pollingGeneration;

  @override
  void initState() {
    super.initState();
    _lifecycle = AppLifecycleListener(onStateChange: _lifecycleChanged);
    unawaited(_start());
  }

  Future<void> _start() async {
    _stopAttempt();
    final generation = _generation;
    setState(() {
      _phase = _LoginPhase.loading;
      _modules = const [];
      _loginLink = null;
      _opening = false;
      _appUnavailable = false;
      _error = null;
    });

    try {
      final response = await widget.controller.accountRequest('auth_start');
      final attempt = response['attempt_id'] as String?;
      if (!_matches(generation)) {
        if (attempt != null) unawaited(_cancel(attempt));
        return;
      }
      _attempt = attempt;
      final expiresIn = response['expires_in'] as int?;
      final modules = (response['modules'] as List?)
          ?.whereType<String>()
          .toList();
      if (attempt == null ||
          attempt.isEmpty ||
          expiresIn == null ||
          expiresIn <= 0 ||
          modules == null ||
          modules.length < 21 ||
          modules.length > 177 ||
          modules.length % 4 != 1 ||
          modules.any(
            (row) => row.length != modules.length || !_binaryRow.hasMatch(row),
          )) {
        throw const MusicServiceException(
          'Invalid QR code',
          code: 'invalid_qr',
        );
      }
      final lifetime = Duration(seconds: expiresIn);
      _deadline = DateTime.now().add(lifetime);
      _expiration = Timer(lifetime, _expire);
      setState(() {
        _phase = _LoginPhase.waiting;
        _modules = modules;
        // The core validates both the Bilibili origin and the attempt token.
        _loginLink = Uri.tryParse(response['login_url'] as String? ?? '');
        if (_loginLink?.scheme != 'https') _loginLink = null;
      });
      _schedulePoll();
      if (!_showQr && _foreground) unawaited(_openBilibili());
    } catch (error) {
      if (!_matches(generation)) return;
      _stopAttempt();
      setState(() {
        _phase = _LoginPhase.failed;
        _error = error;
      });
    }
  }

  bool _matches(int generation) =>
      mounted && !_leaving && _generation == generation;

  Future<void> _openBilibili() async {
    final link = _loginLink;
    if (link == null || _opening) return;
    final generation = _generation;
    setState(() => _opening = true);
    var opened = false;
    try {
      opened = await launchUrl(
        link,
        mode: LaunchMode.externalNonBrowserApplication,
      );
    } on PlatformException {
      // The HTTPS page remains available if the system cannot open the app.
    } on MissingPluginException {
      // The QR code remains usable without the system launcher.
    }
    if (!_matches(generation)) return;
    setState(() {
      _opening = false;
      _appUnavailable = !opened;
    });
  }

  Future<void> _openLoginPage() async {
    final link = _loginLink;
    if (link == null) return;
    try {
      await launchUrl(link, mode: LaunchMode.externalApplication);
    } on PlatformException {
      // Keep the QR alternative on screen.
    } on MissingPluginException {
      // Keep the QR alternative on screen.
    }
  }

  void _schedulePoll([Duration delay = _pollDelay]) {
    _nextPoll?.cancel();
    if (!_foreground || _leaving || _attempt == null) return;
    _nextPoll = Timer(delay, () => unawaited(_poll()));
  }

  Future<void> _poll() async {
    final attempt = _attempt;
    final generation = _generation;
    if (!_matches(generation) ||
        !_foreground ||
        attempt == null ||
        _pollingGeneration == generation) {
      return;
    }
    _pollingGeneration = generation;
    try {
      final response = await widget.controller.accountRequest(
        'auth_poll',
        attemptId: attempt,
      );
      if (!_matches(generation)) return;
      switch (response['status']) {
        case 'logged_in':
          _finishLogin();
        case 'expired':
        case 'cancelled':
          _expire();
        case 'scanned':
          setState(() => _phase = _LoginPhase.scanned);
          _schedulePoll();
        case 'waiting':
          setState(() => _phase = _LoginPhase.waiting);
          _schedulePoll();
        default:
          throw const MusicServiceException('Unknown QR sign-in status');
      }
    } catch (_) {
      if (!_matches(generation)) return;
      setState(() => _phase = _LoginPhase.reconnecting);
      _schedulePoll();
    } finally {
      if (_pollingGeneration == generation) _pollingGeneration = null;
    }
  }

  void _finishLogin() {
    _leaving = true;
    _attempt = null;
    _stopAttempt();
    if (ModalRoute.of(context)?.isCurrent != true) return;
    if (context.canPop()) {
      context.pop();
    } else {
      context.go('/settings');
    }
  }

  void _expire() {
    if (!mounted || _leaving) return;
    _stopAttempt();
    setState(() {
      _modules = const [];
      _phase = _LoginPhase.expired;
    });
  }

  void _lifecycleChanged(AppLifecycleState state) {
    _foreground = state == AppLifecycleState.resumed;
    if (!_foreground) {
      _nextPoll?.cancel();
    } else if (_deadline case final deadline?) {
      if (!DateTime.now().isBefore(deadline)) {
        _expire();
      } else {
        _schedulePoll(Duration.zero);
      }
    }
  }

  Future<void> _cancel(String attempt) async {
    try {
      await widget.controller.accountRequest('auth_cancel', attemptId: attempt);
    } catch (_) {
      // A failed cancel still invalidates all local poll results.
    }
  }

  void _stopAttempt() {
    _generation++;
    _nextPoll?.cancel();
    _expiration?.cancel();
    _deadline = null;
    final attempt = _attempt;
    _attempt = null;
    if (attempt != null) unawaited(_cancel(attempt));
  }

  void _leave() {
    if (_leaving) return;
    _leaving = true;
    _stopAttempt();
  }

  @override
  void dispose() {
    _leave();
    _lifecycle.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final showQr = _showQr || _loginLink == null;
    final (label, icon) = switch (_phase) {
      _LoginPhase.loading => (
        context.tr('正在获取二维码', 'Getting QR code'),
        Icons.qr_code_2_rounded,
      ),
      _LoginPhase.waiting => (
        showQr
            ? context.tr('等待扫码', 'Waiting for you to scan the code')
            : context.tr('请在哔哩哔哩确认登录', 'Confirm sign-in in Bilibili'),
        showQr ? Icons.qr_code_scanner_rounded : Icons.smartphone_rounded,
      ),
      _LoginPhase.scanned => (
        context.tr(
          '已扫码，请在哔哩哔哩 App 确认',
          'Code scanned. Confirm in the Bilibili app.',
        ),
        Icons.smartphone_rounded,
      ),
      _LoginPhase.reconnecting => (
        context.tr('连接中断，正在重试', 'Connection lost. Retrying…'),
        Icons.sync_rounded,
      ),
      _LoginPhase.expired => (
        context.tr('二维码已过期', 'QR code expired'),
        Icons.timer_off_outlined,
      ),
      _LoginPhase.failed => (
        _error == null
            ? context.tr('无法获取二维码', 'Unable to get QR code')
            : _accountError(context, _error!),
        Icons.error_outline_rounded,
      ),
    };
    final retry = _phase == _LoginPhase.expired || _phase == _LoginPhase.failed;
    return PopScope<void>(
      onPopInvokedWithResult: (didPop, _) {
        if (didPop) _leave();
      },
      child: _Atmosphere(
        child: Scaffold(
          backgroundColor: Colors.transparent,
          body: SafeArea(
            child: Column(
              children: [
                _ModalHeader(
                  title: context.tr('登录哔哩哔哩', 'Sign in to Bilibili'),
                  label: context.tr('返回', 'Back'),
                ),
                Expanded(
                  child: ListView(
                    padding: _pageInsets(context, top: 18),
                    children: [
                      SurfacePanel(
                        child: Padding(
                          padding: const EdgeInsets.all(20),
                          child: Column(
                            children: [
                              if (showQr && _modules.isNotEmpty)
                                ConstrainedBox(
                                  constraints: const BoxConstraints(
                                    maxWidth: 236,
                                  ),
                                  child: AspectRatio(
                                    aspectRatio: 1,
                                    child: Semantics(
                                      container: true,
                                      image: true,
                                      label: context.tr(
                                        '哔哩哔哩登录二维码',
                                        'Bilibili sign-in QR code',
                                      ),
                                      child: CustomPaint(
                                        painter: _QrPainter(
                                          _modules,
                                          MediaQuery.devicePixelRatioOf(
                                            context,
                                          ),
                                        ),
                                      ),
                                    ),
                                  ),
                                )
                              else
                                Padding(
                                  padding: const EdgeInsets.symmetric(
                                    vertical: 24,
                                  ),
                                  child: _phase == _LoginPhase.loading
                                      ? const CircularProgressIndicator()
                                      : Icon(
                                          icon,
                                          size: 42,
                                          color: _colors(context).primary,
                                        ),
                                ),
                              const SizedBox(height: 15),
                              Semantics(
                                liveRegion: true,
                                child: Text(
                                  label,
                                  textAlign: TextAlign.center,
                                  style: Theme.of(context)
                                      .textTheme
                                      .titleMedium,
                                ),
                              ),
                              if (retry) ...[
                                const SizedBox(height: 15),
                                FilledButton(
                                  onPressed: _start,
                                  child: Text(
                                    context.tr('重新获取二维码', 'Get a new QR code'),
                                  ),
                                ),
                              ] else if (!showQr && _modules.isNotEmpty) ...[
                                const SizedBox(height: 15),
                                FilledButton(
                                  onPressed: _opening
                                      ? null
                                      : (_appUnavailable
                                            ? _openLoginPage
                                            : _openBilibili),
                                  child: Text(
                                    _appUnavailable
                                        ? context.tr(
                                            '打开哔哩哔哩确认页',
                                            'Open Bilibili confirmation page',
                                          )
                                        : context.tr(
                                            '前往哔哩哔哩 App',
                                            'Open the Bilibili app',
                                          ),
                                  ),
                                ),
                                TextButton(
                                  onPressed: () =>
                                      setState(() => _showQr = true),
                                  child: Text(
                                    context.tr('改用二维码', 'Use a QR code'),
                                  ),
                                ),
                              ],
                            ],
                          ),
                        ),
                      ),
                      const SizedBox(height: 14),
                      if (showQr && _modules.isNotEmpty)
                        Text(
                          context.tr(
                            '用另一台设备的哔哩哔哩 App 扫码并确认登录。',
                            'Scan this code and confirm in Bilibili on another device.',
                          ),
                          style: Theme.of(context).textTheme.bodyMedium
                              ?.copyWith(
                                color: _colors(context).onSurfaceVariant,
                              ),
                        ),
                      const SizedBox(height: 12),
                      Center(
                        child: TextButton(
                          onPressed: () {
                            _leave();
                            if (context.canPop()) {
                              context.pop();
                            } else {
                              context.go('/settings');
                            }
                          },
                          child: Text(context.tr('取消登录', 'Cancel sign-in')),
                        ),
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _QrPainter extends CustomPainter {
  const _QrPainter(this.modules, this.pixelRatio);

  final List<String> modules;
  final double pixelRatio;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.drawRect(Offset.zero & size, Paint()..color = Colors.white);
    final cells = modules.length;
    final unit =
        (size.shortestSide * pixelRatio / (cells + 8)).floor() / pixelRatio;
    final origin = Offset(
      ((size.width - cells * unit) * pixelRatio / 2).round() / pixelRatio,
      ((size.height - cells * unit) * pixelRatio / 2).round() / pixelRatio,
    );
    final dark = Paint()
      ..color = const Color(0xff051319)
      ..isAntiAlias = false;
    for (var y = 0; y < cells; y++) {
      final row = modules[y];
      for (var x = 0; x < cells; x++) {
        if (row.codeUnitAt(x) == 0x31) {
          canvas.drawRect(
            Rect.fromLTWH(
              origin.dx + unit * x,
              origin.dy + unit * y,
              unit,
              unit,
            ),
            dark,
          );
        }
      }
    }
  }

  @override
  bool shouldRepaint(covariant _QrPainter oldDelegate) =>
      oldDelegate.modules != modules || oldDelegate.pixelRatio != pixelRatio;
}
