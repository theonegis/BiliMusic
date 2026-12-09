import 'package:pigeon/pigeon.dart';

@ConfigurePigeon(
  PigeonOptions(
    dartOut: 'lib/platform/generated/mobile_api.g.dart',
    swiftOut: 'ios/Runner/MobileApi.g.swift',
    kotlinOut: 'android/app/src/main/kotlin/cn/tzy/bilimusic/MobileApi.g.kt',
    kotlinOptions: KotlinOptions(package: 'cn.tzy.bilimusic'),
  ),
)
@HostApi()
abstract class MobileHostApi {
  @asyncCallback
  String call(String request);
}

@FlutterApi()
abstract class MobileFlutterApi {
  void playbackChanged(String event);
}
