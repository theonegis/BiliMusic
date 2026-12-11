package cn.tzy.bilimusic

import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.media3.common.util.UnstableApi
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

@UnstableApi
class MainActivity : FlutterActivity() {
    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        val player = BiliMusicPlayer.get(applicationContext)
        val messenger = flutterEngine.dartExecutor.binaryMessenger
        MethodChannel(messenger, "bilimusic/window").setMethodCallHandler { call, result ->
            if (call.method != "setVideoFullscreen") {
                result.notImplemented()
                return@setMethodCallHandler
            }
            val insets = WindowCompat.getInsetsController(window, window.decorView)
            val bars = WindowInsetsCompat.Type.systemBars()
            if (call.arguments == true) {
                insets.systemBarsBehavior =
                    WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                insets.hide(bars)
            } else {
                insets.show(bars)
                insets.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_DEFAULT
            }
            result.success(null)
        }
        player.connect(MobileFlutterApi(messenger))
        flutterEngine.platformViewsController.registry.registerViewFactory(
            "bilimusic/video", MusicVideoFactory(player, messenger),
        )
        MobileHostApi.setUp(messenger, object : MobileHostApi {
            override fun call(request: String, callback: (Result<String>) -> Unit) =
                player.call(request, callback)
        })
    }

    override fun cleanUpFlutterEngine(flutterEngine: FlutterEngine) {
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "bilimusic/window")
            .setMethodCallHandler(null)
        MobileHostApi.setUp(flutterEngine.dartExecutor.binaryMessenger, null)
        BiliMusicPlayer.get(applicationContext).disconnect()
        super.cleanUpFlutterEngine(flutterEngine)
    }
}
