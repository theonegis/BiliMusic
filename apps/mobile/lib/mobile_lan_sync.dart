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
            const _ModalHeader(title: '局域网同步', label: '返回'),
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
    final name = useTextEditingController(
      text: Theme.of(context).platform == TargetPlatform.iOS
          ? 'iPhone'
          : 'Android 手机',
    );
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
                    '已配对 · ${computer['address']}',
                    style: Theme.of(context).textTheme.titleMedium,
                  ),
                  const SizedBox(height: 5),
                  Text(
                    stamp == null
                        ? '打开应用后会自动同步。'
                        : '${_lastLanSync(stamp)} · 打开应用后会自动同步',
                  ),
                  const SizedBox(height: 8),
                  Wrap(
                    spacing: 8,
                    runSpacing: 8,
                    children: [
                      FilledButton(
                        onPressed: busy ? null : lan.sync,
                        child: Text(busy ? '同步中…' : '立即同步'),
                      ),
                      TextButton(
                        onPressed: busy
                            ? null
                            : () async {
                                if (await _confirm(context, '解除与这台电脑的配对？')) {
                                  await lan.forget();
                                }
                              },
                        child: const Text('解除配对'),
                      ),
                    ],
                  ),
                ] else if (!ready) ...[
                  Text(busy ? '正在读取配对状态…' : '无法读取配对状态'),
                  if (!busy)
                    TextButton(
                      onPressed: lan.initialize,
                      child: const Text('重试'),
                    ),
                ] else ...[
                  const Text(
                    '在同一局域网的电脑上打开 BiliMusic 的「设置 → 局域网同步」，开启同步并生成配对码。',
                  ),
                  const SizedBox(height: 10),
                  TextField(
                    controller: name,
                    enabled: !busy,
                    maxLength: 40,
                    decoration: const InputDecoration(
                      labelText: '手机名称',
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
                    decoration: const InputDecoration(labelText: '粘贴电脑上的配对码'),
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
                    child: Text(busy ? '正在配对…' : '配对并同步'),
                  ),
                ],
                if (error != null) ...[
                  const SizedBox(height: 8),
                  Text(error, style: TextStyle(color: _colors(context).error)),
                ],
              ],
            ),
          ),
        );
      },
    );
  }
}

String _lastLanSync(int seconds) {
  final time = DateTime.fromMillisecondsSinceEpoch(seconds * 1000);
  final now = DateTime.now();
  final hour = time.hour.toString().padLeft(2, '0');
  final minute = time.minute.toString().padLeft(2, '0');
  if (now.year == time.year && now.month == time.month && now.day == time.day) {
    return '上次同步 $hour:$minute';
  }
  return '上次同步 ${time.month}月${time.day}日 $hour:$minute';
}
