part of 'mobile_pages.dart';

class LanSyncPage extends StatelessWidget {
  const LanSyncPage(this.lan, {super.key});

  final LanSyncController lan;

  @override
  Widget build(BuildContext context) => _Atmosphere(
    child: Scaffold(
      backgroundColor: Colors.transparent,
      body: SafeArea(
        child: Column(
          children: [
            _ModalHeader(
              title: context.tr('局域网同步', 'LAN sync'),
              label: context.tr('返回', 'Back'),
            ),
            Expanded(
              child: ListView(
                padding: _pageInsets(context, top: 13),
                children: [_LanSettings(lan)],
              ),
            ),
          ],
        ),
      ),
    ),
  );
}

class _LanSettings extends HookWidget {
  const _LanSettings(this.lan);

  final LanSyncController lan;

  @override
  Widget build(BuildContext context) {
    final code = useTextEditingController();
    final defaultName = Theme.of(context).platform == TargetPlatform.iOS
        ? 'iPhone'
        : context.tr('Android 手机', 'Android phone');
    final name = useTextEditingController(text: defaultName);
    final canPair = useListenableSelector(
      code,
      () => code.text.trim().isNotEmpty,
    );
    return SignalBuilder(
      builder: (context) {
        final computer = lan.computer.value;
        final busy = lan.busy.value;
        final ready = lan.ready.value;
        final error = lan.error.value;
        final stamp = computer?['last_sync'] as int?;
        return SurfacePanel(
          child: Padding(
            padding: const EdgeInsets.all(14),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                if (computer != null) ...[
                  Text(
                    context.tr(
                      '已配对 · ${computer['address']}',
                      'Paired · ${computer['address']}',
                    ),
                    style: Theme.of(context).textTheme.titleMedium,
                  ),
                  const SizedBox(height: 5),
                  Text(
                    stamp == null
                        ? context.tr(
                            '打开应用后会自动同步。',
                            'Syncs automatically when you open the app.',
                          )
                        : context.tr(
                            '${_lastLanSync(context, stamp)} · 打开应用后会自动同步',
                            '${_lastLanSync(context, stamp)} · Syncs automatically when you open the app',
                          ),
                  ),
                  const SizedBox(height: 8),
                  Wrap(
                    spacing: 8,
                    runSpacing: 8,
                    children: [
                      FilledButton(
                        onPressed: busy ? null : lan.sync,
                        child: Text(
                          busy
                              ? context.tr('同步中…', 'Syncing…')
                              : context.tr('立即同步', 'Sync now'),
                        ),
                      ),
                      TextButton(
                        onPressed: busy
                            ? null
                            : () async {
                                if (await _confirm(
                                  context,
                                  context.tr(
                                    '解除与这台电脑的配对？',
                                    'Unpair this computer?',
                                  ),
                                )) {
                                  await lan.forget();
                                }
                              },
                        child: Text(context.tr('解除配对', 'Unpair')),
                      ),
                    ],
                  ),
                ] else if (!ready) ...[
                  Text(
                    busy
                        ? context.tr('正在读取配对状态…', 'Checking pairing status…')
                        : context.tr(
                            '无法读取配对状态',
                            'Unable to check pairing status',
                          ),
                  ),
                  if (!busy)
                    TextButton(
                      onPressed: lan.initialize,
                      child: Text(context.tr('重试', 'Retry')),
                    ),
                ] else ...[
                  Text(
                    context.tr(
                      '在同一局域网的电脑上打开 BiliMusic 的「设置 → 局域网同步」，开启同步并生成配对码。',
                      'On a computer on the same network, open Settings → LAN sync in BiliMusic. Enable sync and generate a pairing code.',
                    ),
                  ),
                  const SizedBox(height: 10),
                  TextField(
                    controller: name,
                    enabled: !busy,
                    maxLength: 40,
                    decoration: InputDecoration(
                      labelText: context.tr('手机名称', 'Phone name'),
                      counterText: '',
                    ),
                  ),
                  const SizedBox(height: 8),
                  TextField(
                    controller: code,
                    enabled: !busy,
                    autocorrect: false,
                    enableSuggestions: false,
                    obscureText: true,
                    decoration: InputDecoration(
                      labelText: context.tr(
                        '粘贴电脑上的配对码',
                        'Paste the computer’s pairing code',
                      ),
                    ),
                  ),
                  const SizedBox(height: 10),
                  FilledButton(
                    onPressed: busy || !canPair
                        ? null
                        : () async {
                            FocusScope.of(context).unfocus();
                            await lan.pair(code.text, name.text);
                            if (context.mounted && lan.computer.value != null) {
                              code.clear();
                            }
                          },
                    child: Text(
                      busy
                          ? context.tr('正在配对…', 'Pairing…')
                          : context.tr('配对并同步', 'Pair and sync'),
                    ),
                  ),
                ],
                if (error != null) ...[
                  const SizedBox(height: 8),
                  Text(
                    error is MusicServiceException
                        ? context.serviceError(error.message)
                        : context.tr(
                            '暂时无法同步，请稍后重试',
                            'Sync is unavailable. Try again later.',
                          ),
                    style: TextStyle(color: _colors(context).error),
                  ),
                ],
              ],
            ),
          ),
        );
      },
    );
  }
}

String _lastLanSync(BuildContext context, int seconds) {
  final time = DateTime.fromMillisecondsSinceEpoch(seconds * 1000);
  final now = DateTime.now();
  final hour = time.hour.toString().padLeft(2, '0');
  final minute = time.minute.toString().padLeft(2, '0');
  if (now.year == time.year && now.month == time.month && now.day == time.day) {
    return context.tr('上次同步 $hour:$minute', 'Last synced at $hour:$minute');
  }
  final date = MaterialLocalizations.of(context).formatShortDate(time);
  return context.tr(
    '上次同步 ${time.month}月${time.day}日 $hour:$minute',
    'Last synced on $date at $hour:$minute',
  );
}
