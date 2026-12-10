package cn.tzy.bilimusic

import androidx.media3.common.util.UnstableApi
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine

@UnstableApi
class MainActivity : FlutterActivity() {
    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        val player = BiliMusicPlayer.get(applicationContext)
        val messenger = flutterEngine.dartExecutor.binaryMessenger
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
        MobileHostApi.setUp(flutterEngine.dartExecutor.binaryMessenger, null)
        BiliMusicPlayer.get(applicationContext).disconnect()
        super.cleanUpFlutterEngine(flutterEngine)
    }
}
