part of 'mobile_pages.dart';

const _light = Color(0xffeaf5f5);
const _dark = Color(0xff112830);
const _petrol = Color(0xff0c5960);
const _sea = Color(0xff08766d);
const _lightInk = Color(0xff15383e);
const _darkInk = Color(0xffe7f6f4);

enum ThemeAccent {
  red('红色', 'Red', Color(0xffdf5d68)),
  orange('橙色', 'Orange', Color(0xffeb8c43)),
  yellow('黄色', 'Yellow', Color(0xffd9a91c)),
  green('绿色', 'Green', Color(0xff49a86e)),
  cyan('青色', 'Teal', Color(0xff087977)),
  blue('蓝色', 'Blue', Color(0xff4e86d8)),
  purple('紫色', 'Purple', Color(0xff706bdd)),
  violet('紫罗兰', 'Violet', Color(0xff9a67cd)),
  black('黑色', 'Black', Color(0xff112831));

  const ThemeAccent(this._chinese, this._english, this.color);

  final String _chinese;
  final String _english;
  final Color color;

  String label(BuildContext context) => context.tr(_chinese, _english);

  static ThemeAccent fromName(String name) =>
      values.firstWhere((accent) => accent.name == name, orElse: () => cyan);
}

class _AppearanceAccent extends ThemeExtension<_AppearanceAccent> {
  const _AppearanceAccent(this.seed, this.strength);

  final Color seed;
  final double strength;

  Color tint(Color input) {
    if (strength == 0) return input;
    final origin = HSLColor.fromColor(ThemeAccent.cyan.color);
    final target = HSLColor.fromColor(seed);
    final color = HSLColor.fromColor(input);
    final saturation = (target.saturation * 1.7 + .12).clamp(.2, 1.0);
    return color
        .withHue((color.hue + (target.hue - origin.hue) * strength) % 360)
        .withSaturation(color.saturation * (1 - strength * (1 - saturation)))
        .toColor();
  }

  @override
  _AppearanceAccent copyWith({Color? seed, double? strength}) =>
      _AppearanceAccent(seed ?? this.seed, strength ?? this.strength);

  @override
  _AppearanceAccent lerp(_AppearanceAccent? other, double t) => other == null
      ? this
      : _AppearanceAccent(
          Color.lerp(seed, other.seed, t)!,
          strength + (other.strength - strength) * t,
        );
}

ThemeData musicTheme(
  Brightness brightness, {
  ThemeAccent accent = ThemeAccent.cyan,
}) {
  final light = brightness == Brightness.light;
  final appearance = _AppearanceAccent(
    accent.color,
    accent == ThemeAccent.cyan ? 0 : 1,
  );
  final tint = appearance.tint;
  final colors = ColorScheme.fromSeed(
    seedColor: tint(_petrol),
    brightness: brightness,
    primary: tint(light ? const Color(0xff0c666e) : const Color(0xff85e6d7)),
    onPrimary: light ? Colors.white : tint(_dark),
    primaryContainer: tint(
      light ? const Color(0xffd4efea) : const Color(0xff214c50),
    ),
    onPrimaryContainer: tint(light ? _lightInk : _darkInk),
    surface: tint(light ? const Color(0xfff8fcfd) : const Color(0xff19333d)),
    onSurface: tint(light ? _lightInk : _darkInk),
    onSurfaceVariant: tint(
      light ? const Color(0xff496870) : const Color(0xffabc5cb),
    ),
    outlineVariant: tint(
      light ? const Color(0xffcbdfdf) : const Color(0xff36565d),
    ),
  );
  final theme = ThemeData(
    brightness: brightness,
    scaffoldBackgroundColor: tint(light ? _light : _dark),
    colorScheme: colors,
    extensions: [appearance],
  );
  return theme.copyWith(
    textTheme: theme.textTheme.copyWith(
      headlineMedium: theme.textTheme.headlineMedium?.copyWith(
        height: 1.19,
        fontWeight: FontWeight.w800,
        letterSpacing: -.55,
      ),
      headlineSmall: theme.textTheme.headlineSmall?.copyWith(
        height: 1.2,
        fontWeight: FontWeight.w800,
        letterSpacing: -.3,
      ),
      titleLarge: theme.textTheme.titleLarge?.copyWith(
        fontWeight: FontWeight.w700,
      ),
      titleMedium: theme.textTheme.titleMedium?.copyWith(
        fontWeight: FontWeight.w700,
      ),
    ),
    popupMenuTheme: PopupMenuThemeData(
      color: colors.surface,
      surfaceTintColor: Colors.transparent,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(16),
        side: BorderSide(color: colors.outlineVariant),
      ),
    ),
    progressIndicatorTheme: ProgressIndicatorThemeData(
      color: colors.primary,
      linearTrackColor: colors.outlineVariant,
      borderRadius: const BorderRadius.all(Radius.circular(2)),
    ),
    sliderTheme: SliderThemeData(
      trackHeight: 5,
      activeTrackColor: colors.primary,
      inactiveTrackColor: colors.outlineVariant,
      thumbColor: colors.primary,
      thumbShape: const RoundSliderThumbShape(enabledThumbRadius: 8),
      overlayShape: const RoundSliderOverlayShape(overlayRadius: 19),
    ),
  );
}

ColorScheme _colors(BuildContext context) => Theme.of(context).colorScheme;

Widget _trackPressFeedback(BuildContext context, ListTile tile) {
  if (tile.onTap == null) return tile;
  final theme = Theme.of(context);
  return Theme(
    data: theme.copyWith(
      highlightColor: theme.colorScheme.primary.withValues(
        alpha: MediaQuery.highContrastOf(context) ? .30 : .18,
      ),
      splashFactory: NoSplash.splashFactory,
    ),
    child: tile,
  );
}

List<Color> _accentColors(BuildContext context, List<Color> colors) {
  final accent = Theme.of(context).extension<_AppearanceAccent>();
  return accent == null ? colors : colors.map(accent.tint).toList();
}

bool _isLight(BuildContext context) =>
    Theme.of(context).brightness == Brightness.light;

double _gutter(BuildContext context) =>
    ((MediaQuery.sizeOf(context).width - 576) / 2).clamp(20.0, double.infinity);

EdgeInsets _pageInsets(
  BuildContext context, {
  double top = 10,
  double bottom = 24,
}) {
  final gutter = _gutter(context);
  return EdgeInsets.fromLTRB(gutter, top, gutter, bottom);
}

LinearGradient _featureGradient(BuildContext context) => LinearGradient(
  begin: Alignment.topLeft,
  end: Alignment.bottomRight,
  colors: _accentColors(
    context,
    _isLight(context)
        ? const [Color(0xfff1faf0), Color(0xffd5eee5), Color(0xffcbe5f3)]
        : const [Color(0xff2b4545), Color(0xff173b3f), Color(0xff1a3449)],
  ),
  stops: const [0, .55, 1],
);

LinearGradient _actionGradient(BuildContext context) => LinearGradient(
  begin: Alignment.topLeft,
  end: Alignment.bottomRight,
  colors: _accentColors(context, const [_sea, _petrol]),
);

class _Atmosphere extends StatelessWidget {
  const _Atmosphere({required this.child, this.player = false});
  final Widget child;
  final bool player;

  @override
  Widget build(BuildContext context) {
    final light = _isLight(context);
    final overlay = SystemUiOverlayStyle(
      statusBarIconBrightness: light ? Brightness.dark : Brightness.light,
      statusBarBrightness: light ? Brightness.light : Brightness.dark,
      systemNavigationBarIconBrightness: light
          ? Brightness.dark
          : Brightness.light,
    );
    if (MediaQuery.highContrastOf(context)) {
      return AnnotatedRegion(
        value: overlay,
        child: ColoredBox(
          color: Theme.of(context).scaffoldBackgroundColor,
          child: child,
        ),
      );
    }
    return AnnotatedRegion(
      value: overlay,
      child: DecoratedBox(
        decoration: BoxDecoration(
          gradient: LinearGradient(
            begin: Alignment.topLeft,
            end: Alignment.bottomRight,
            colors: _accentColors(
              context,
              light
                  ? const [Color(0xfff4faf8), _light, Color(0xffe2eff5)]
                  : const [Color(0xff192c32), _dark, Color(0xff152738)],
            ),
            stops: const [0, .55, 1],
          ),
        ),
        child: DecoratedBox(
          decoration: BoxDecoration(
            gradient: RadialGradient(
              center: player
                  ? const Alignment(.13, -.59)
                  : const Alignment(.71, -.78),
              radius: player ? .88 : .94,
              colors: _accentColors(
                context,
                light
                    ? const [Color(0xffc2e7df), Color(0x00c2e7df)]
                    : const [Color(0xff23464a), Color(0x0023464a)],
              ),
            ),
          ),
          child: child,
        ),
      ),
    );
  }
}

class SurfacePanel extends StatelessWidget {
  const SurfacePanel({
    super.key,
    required this.child,
    this.color,
    this.gradient,
    this.radius = 20,
    this.borderRadius,
    this.floating = false,
    this.emphasized = false,
    this.glass = false,
  });

  final Widget child;
  final Color? color;
  final Gradient? gradient;
  final double radius;
  final BorderRadius? borderRadius;
  final bool floating;
  final bool emphasized;
  final bool glass;

  @override
  Widget build(BuildContext context) {
    final colors = _colors(context);
    final highContrast = MediaQuery.highContrastOf(context);
    final glassEnabled = glass && !highContrast;
    final light = _isLight(context);
    final corners = borderRadius ?? BorderRadius.circular(radius);
    final shape = RoundedRectangleBorder(
      borderRadius: corners,
      side: BorderSide(
        color: switch ((emphasized, highContrast, glassEnabled, light)) {
          (true, _, _, _) => colors.primary,
          (_, true, _, _) => colors.onSurfaceVariant,
          (_, _, true, true) => const Color(0xdfffffff),
          (_, _, true, false) => const Color(0x997a9da7),
          (_, _, _, true) when gradient != null => const Color(0xfff8fdfb),
          _ => colors.outlineVariant,
        },
      ),
    );
    final surface = color ?? colors.surface;
    final paint = glassEnabled
        ? LinearGradient(
            begin: Alignment.topLeft,
            end: Alignment.bottomRight,
            colors: _accentColors(
              context,
              light
                  ? const [Color(0x46ffffff), Color(0x1bc1e5df)]
                  : const [Color(0x30648394), Color(0x1024525b)],
            ),
          )
        : highContrast
        ? null
        : gradient;
    final material = Material(
      color: glassEnabled
          ? surface.withValues(alpha: light ? .71 : .81)
          : surface,
      clipBehavior: Clip.antiAlias,
      shape: shape,
      child: paint == null
          ? child
          : Ink(
              decoration: BoxDecoration(gradient: paint),
              child: child,
            ),
    );
    return DecoratedBox(
      decoration: ShapeDecoration(
        shape: shape,
        shadows: (floating || glassEnabled) && !highContrast
            ? [
                BoxShadow(
                  color: light
                      ? const Color(0x20113642)
                      : const Color(0x47050910),
                  blurRadius: 26,
                  offset: const Offset(0, 9),
                ),
              ]
            : const [],
      ),
      child: glassEnabled
          ? ClipRRect(
              borderRadius: corners,
              child: BackdropFilter(filter: _glassFilter, child: material),
            )
          : material,
    );
  }
}

final _glassFilter = ImageFilter.compose(
  outer: const ColorFilter.matrix([
    1.14,
    -.13,
    -.01,
    0,
    0,
    -.04,
    1.05,
    -.01,
    0,
    0,
    -.04,
    -.13,
    1.17,
    0,
    0,
    0,
    0,
    0,
    1,
    0,
  ]),
  inner: ImageFilter.blur(sigmaX: 18, sigmaY: 18),
);

class CoverArt extends StatelessWidget {
  const CoverArt(
    this.url, {
    super.key,
    this.size = 46,
    this.radius = 11,
    this.lit = false,
  });

  final String url;
  final double size;
  final double radius;
  final bool lit;

  @override
  Widget build(BuildContext context) {
    final colors = _colors(context);
    final border = BorderRadius.circular(radius);
    final highContrast = MediaQuery.highContrastOf(context);
    final placeholder = DecoratedBox(
      decoration: BoxDecoration(
        color: colors.primaryContainer,
        gradient: highContrast
            ? null
            : RadialGradient(
                center: const Alignment(-.57, -.43),
                radius: 1.11,
                colors: _isLight(context)
                    ? const [
                        Color(0xffdef6ef),
                        Color(0xff73aebb),
                        Color(0xff365b79),
                      ]
                    : const [
                        Color(0xff77b6a9),
                        Color(0xff2b6c76),
                        Color(0xff1a324d),
                      ],
                stops: const [0, .63, 1],
              ),
      ),
      child: Center(
        child: size >= 90
            ? _RecordMark(size: size * .68)
            : Icon(
                Icons.graphic_eq_rounded,
                size: size * .43,
                color: highContrast ? colors.primary : _lightInk,
              ),
      ),
    );
    final uri = Uri.tryParse(url);
    final art = ClipRRect(
      borderRadius: border,
      child: SizedBox.square(
        dimension: size,
        child: uri?.scheme == 'https' && uri!.host.isNotEmpty
            ? Image.network(
                uri.toString(),
                fit: BoxFit.cover,
                errorBuilder: (_, _, _) => placeholder,
                frameBuilder: (_, child, frame, sync) =>
                    sync || frame != null ? child : placeholder,
              )
            : placeholder,
      ),
    );
    if (!lit) return art;
    return Container(
      decoration: BoxDecoration(
        borderRadius: border,
        boxShadow: highContrast
            ? const []
            : [
                BoxShadow(
                  color: _isLight(context)
                      ? const Color(0x4016545d)
                      : const Color(0x6b050b16),
                  blurRadius: size * .11,
                  offset: Offset(0, size * .037),
                ),
              ],
      ),
      foregroundDecoration: BoxDecoration(
        borderRadius: border,
        border: Border.all(
          color: highContrast ? colors.onSurfaceVariant : Colors.white30,
        ),
      ),
      child: art,
    );
  }
}

class _RecordMark extends StatelessWidget {
  const _RecordMark({required this.size});
  final double size;

  @override
  Widget build(BuildContext context) {
    final highContrast = MediaQuery.highContrastOf(context);
    final foreground = highContrast
        ? _colors(context).onPrimary
        : const Color(0xffd8f4ec);
    final rim = highContrast ? foreground : const Color(0xff89b9b8);
    return ExcludeSemantics(
      child: SizedBox.square(
        dimension: size,
        child: DecoratedBox(
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            color: highContrast
                ? _colors(context).primary
                : const Color(0xff1e4652),
            gradient: highContrast
                ? null
                : const LinearGradient(
                    begin: Alignment.topLeft,
                    end: Alignment.bottomRight,
                    colors: [
                      Color(0xff419a91),
                      Color(0xff234e5d),
                      Color(0xff152e45),
                    ],
                    stops: [0, .53, 1],
                  ),
            border: Border.all(color: rim),
            boxShadow: highContrast
                ? const []
                : [
                    BoxShadow(
                      color: const Color(0x42133943),
                      blurRadius: size * .15,
                      offset: Offset(0, size * .06),
                    ),
                  ],
          ),
          child: Padding(
            padding: EdgeInsets.all(size * .10),
            child: DecoratedBox(
              decoration: BoxDecoration(
                shape: BoxShape.circle,
                border: Border.all(color: foreground.withValues(alpha: .46)),
              ),
              child: Padding(
                padding: EdgeInsets.all(size * .10),
                child: DecoratedBox(
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    border: Border.all(
                      color: foreground.withValues(alpha: .35),
                    ),
                  ),
                  child: Center(
                    child: Icon(
                      Icons.graphic_eq_rounded,
                      size: size * .31,
                      color: foreground,
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _PrimaryAction extends StatelessWidget {
  const _PrimaryAction({
    required this.icon,
    required this.label,
    required this.onPressed,
  });

  final IconData icon;
  final String label;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    final radius = BorderRadius.circular(13);
    final highContrast = MediaQuery.highContrastOf(context);
    return DecoratedBox(
      decoration: BoxDecoration(
        gradient: highContrast ? null : _actionGradient(context),
        borderRadius: radius,
      ),
      child: FilledButton.icon(
        style: FilledButton.styleFrom(
          backgroundColor: highContrast
              ? _colors(context).primary
              : Colors.transparent,
          foregroundColor: highContrast
              ? _colors(context).onPrimary
              : Colors.white,
          minimumSize: const Size(0, 48),
          padding: const EdgeInsets.symmetric(horizontal: 13, vertical: 9),
          shape: RoundedRectangleBorder(borderRadius: radius),
        ),
        onPressed: onPressed,
        icon: Icon(icon, size: 18),
        label: Text(label, style: const TextStyle(fontWeight: FontWeight.w700)),
      ),
    );
  }
}

class _IconControl extends StatelessWidget {
  const _IconControl({
    required this.icon,
    required this.label,
    required this.onPressed,
    this.selected = false,
  });

  final IconData icon;
  final String label;
  final VoidCallback onPressed;
  final bool selected;

  @override
  Widget build(BuildContext context) {
    final colors = _colors(context);
    return Tooltip(
      message: label,
      child: IconButton(
        onPressed: onPressed,
        style: IconButton.styleFrom(
          foregroundColor: colors.primary,
          backgroundColor: selected ? colors.primaryContainer : colors.surface,
          minimumSize: const Size.square(48),
          side: BorderSide(color: colors.outlineVariant),
        ),
        icon: Icon(icon, size: 20),
      ),
    );
  }
}

class _EmptyCard extends StatelessWidget {
  const _EmptyCard({required this.icon, required this.message});

  final IconData icon;
  final String message;

  @override
  Widget build(BuildContext context) {
    final colors = _colors(context);
    return SurfacePanel(
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Row(
          children: [
            _IconTile(icon),
            const SizedBox(width: 12),
            Expanded(
              child: Text(
                message,
                style: TextStyle(color: colors.onSurfaceVariant),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _IconTile extends StatelessWidget {
  const _IconTile(this.icon, {this.selected = false});
  final IconData icon;
  final bool selected;

  @override
  Widget build(BuildContext context) {
    final colors = _colors(context);
    return Container(
      width: 38,
      height: 38,
      decoration: BoxDecoration(
        color: selected ? colors.primary : colors.primaryContainer,
        borderRadius: BorderRadius.circular(11),
      ),
      alignment: Alignment.center,
      child: Icon(
        icon,
        color: selected ? colors.onPrimary : colors.primary,
        size: 19,
      ),
    );
  }
}
