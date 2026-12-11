import AVFoundation
import Flutter
import MediaPlayer
import OSLog
import UIKit
import WidgetKit

private typealias Json = [String: Any]

private func jsonValue(_ text: String) -> Json {
  (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? Json ?? [:]
}

private func jsonText(_ value: Json) -> String {
  guard let data = try? JSONSerialization.data(withJSONObject: value),
        let text = String(data: data, encoding: .utf8) else { return "{}" }
  return text
}

private func failure(_ text: String) -> Json {
  ["ok": false, "error": ["code": "playback", "message": text]]
}

private func rustResponse(_ pointer: UnsafeMutablePointer<CChar>?) -> Json {
  guard let pointer else { return failure("Rust 播放服务没有响应") }
  defer { bilimusic_free(pointer) }
  return jsonValue(String(cString: pointer))
}

private func core(_ request: Json) -> Json {
  jsonText(request).withCString { rustResponse(bilimusic_call($0)) }
}

struct PlaybackStreamRecovery {
  enum Action { case retry, skip, stop }

  private(set) var candidate = 0
  private var refreshed = false
  private var onlyUnsupported = true

  mutating func confirmProgress() {
    refreshed = false
    onlyUnsupported = true
  }

  mutating func afterFailure(httpStatus: Int?, networkFailure: Bool = false, unsupported: Bool) -> Action {
    if networkFailure || httpStatus == 429 { return .stop }
    if !refreshed, let httpStatus, [401, 403, 404, 410].contains(httpStatus) {
      refreshed = true
      return .retry
    }
    onlyUnsupported = onlyUnsupported && unsupported
    if candidate < 2 {
      candidate += 1
      return .retry
    }
    return onlyUnsupported ? .skip : .stop
  }

  func shouldSkipSourceError(_ code: String) -> Bool {
    switch code {
    case "permission", "not_found": true
    case "no_audio": onlyUnsupported
    case "no_audio_candidate": candidate > 0 && onlyUnsupported
    default: false
    }
  }
}

final class BiliMusicPlayer: NSObject, MobileHostApi {
  private struct DeferredUnavailable {
    let generation: Int
    let reason: String
    let message: String
  }

  private let store = DispatchQueue(label: "cn.tzy.bilimusic.state")
  private let network = DispatchQueue(label: "cn.tzy.bilimusic.source", attributes: .concurrent)
  private let cacheNetwork = DispatchQueue(label: "cn.tzy.bilimusic.audio-cache")
  private let player = AVPlayer()
  private lazy var widgetDefaults = NowPlayingWidgetState.defaults()
  private var lastWidgetState: NowPlayingWidgetState?
  private var snapshot: Json = [:]
  private var eventSequence: Int64 = 0
  private var generation = 0
  private var seekGeneration = 0
  private var positionObservable = false
  private var lastPersisted: Int64 = 0
  private var position: Int64 = 0
  private var loadedID: Int64?
  private var recordedID: Int64?
  private var wantsPlayback = false
  private var interrupted = false
  private var status = "paused"
  private var quality = ""
  private var error: String?
  private var assetLoader: AudioResourceLoader? {
    didSet { if oldValue !== assetLoader { oldValue?.close() } }
  }
  private var itemObserver: NSKeyValueObservation?
  private var stateObserver: NSKeyValueObservation?
  private var periodic: Any?
  private var callback: MobileFlutterApi?
  private var streamRecovery = PlaybackStreamRecovery()
  private var recoveryStartPosition: Int64?
  private var failedIDs = Set<Int64>()
  private var advancingAfterFailure = false
  private var pendingSelections = 0
  private var deferredUnavailable: DeferredUnavailable?
  private var deferredEndGeneration: Int?
  private var pauseRevision = 0
  private let playbackLog = Logger(subsystem: "cn.tzy.bilimusic", category: "playback")
  private var artwork: MPMediaItemArtwork?
  private var artworkURL: String?
  private let initialization: Json

  override init() {
    do {
      let directory = try FileManager.default.url(
        for: .applicationSupportDirectory, in: .userDomainMask,
        appropriateFor: nil, create: true
      ).appendingPathComponent("BiliMusic", isDirectory: true)
      initialization = directory.path.withCString { rustResponse(bilimusic_open($0)) }
    } catch {
      initialization = failure("无法打开本机音乐库")
    }
    super.init()
    periodic = player.addPeriodicTimeObserver(
      forInterval: CMTime(seconds: 0.5, preferredTimescale: 1000), queue: .main
    ) { [weak self] time in self?.tick(time) }
    stateObserver = player.observe(\.timeControlStatus, options: [.new]) { [weak self] _, _ in
      DispatchQueue.main.async { self?.playbackStatusChanged() }
    }
    NotificationCenter.default.addObserver(
      self, selector: #selector(ended(_:)), name: .AVPlayerItemDidPlayToEndTime, object: nil
    )
    NotificationCenter.default.addObserver(
      self, selector: #selector(failedToEnd(_:)), name: .AVPlayerItemFailedToPlayToEndTime, object: nil
    )
    NotificationCenter.default.addObserver(
      self, selector: #selector(interruption(_:)), name: AVAudioSession.interruptionNotification, object: nil
    )
    NotificationCenter.default.addObserver(
      self, selector: #selector(routeChanged(_:)), name: AVAudioSession.routeChangeNotification, object: nil
    )
    NotificationCenter.default.addObserver(
      self, selector: #selector(persistProgress), name: UIApplication.willResignActiveNotification, object: nil
    )
    configureRemoteCommands()
  }

  func connect(_ messenger: FlutterBinaryMessenger) {
    callback = MobileFlutterApi(binaryMessenger: messenger)
    MobileHostApiSetup.setUp(binaryMessenger: messenger, api: self)
  }

  fileprivate func videoPosition(bvid: String, cid: Int64) -> (Int64, Bool)? {
    guard matchesVideo(bvid: bvid, cid: cid) else { return nil }
    let time = player.currentTime().seconds
    if loadedID == currentID, player.currentItem?.status == .readyToPlay, time.isFinite, time >= 0 {
      return (Int64(time * 1000), player.timeControlStatus == .playing)
    }
    return (position, false)
  }

  fileprivate func videoStream(bvid: String, cid: Int64, completion: @escaping (Json) -> Void) {
    guard matchesVideo(bvid: bvid, cid: cid), let track = currentTrack else {
      completion(failure("当前曲目已切换"))
      return
    }
    network.async {
      let result = core(["op": "video_stream", "track": track])
      DispatchQueue.main.async { completion(result) }
    }
  }

  private func matchesVideo(bvid: String, cid: Int64) -> Bool {
    guard let track = currentTrack else { return false }
    return track["bvid"] as? String == bvid && (track["cid"] as? NSNumber)?.int64Value == cid
  }

  deinit {
    if let periodic { player.removeTimeObserver(periodic) }
  }

  func call(request: String, completion: @escaping (Result<String, Error>) -> Void) {
    perform(jsonValue(request)) { result in completion(.success(jsonText(result))) }
  }

  private var currentID: Int64? {
    (snapshot["current_id"] as? NSNumber)?.int64Value
  }

  private var currentTrack: Json? {
    if let current = snapshot["current"] as? Json { return current["track"] as? Json }
    return (snapshot["queue"] as? [Json])?.first {
      ($0["id"] as? NSNumber)?.int64Value == currentID
    }?["track"] as? Json
  }

  private func perform(_ request: Json, completion: ((Json) -> Void)? = nil) {
    guard initialization["ok"] as? Bool == true else { completion?(initialization); return }
    let op = request["op"] as? String ?? ""
    if ["cache_audio", "audio_cache_list", "clear_audio_cache"].contains(op) {
      cacheNetwork.async {
        let response = core(request)
        DispatchQueue.main.async { completion?(response) }
      }
      return
    }
    if op.hasPrefix("lan_") {
      network.async {
        let response = core(request)
        DispatchQueue.main.async {
          if response["ok"] as? Bool == true && (op == "lan_pair" || op == "lan_sync") {
            self.mutate(["op": "snapshot"]) { _ in completion?(response) }
          } else {
            completion?(response)
          }
        }
      }
      return
    }
    if op.hasPrefix("remote_") || ["search", "detail", "lyrics", "auth_status", "auth_start", "auth_poll", "auth_cancel", "auth_logout"].contains(op) {
      let executor = op == "auth_cancel" ? store : network
      executor.async {
        let response = core(request)
        DispatchQueue.main.async { completion?(response) }
      }
      return
    }
    switch op {
    case "play":
      if currentID == nil, let first = (snapshot["queue"] as? [Json])?.first,
         let id = first["id"] as? NSNumber {
        mutate(["op": "select", "id": id], completion: completion)
        return
      }
      if let track = currentTrack {
        error = nil
        wantsPlayback = true
        interrupted = false
        if advancingAfterFailure { completion?(success()); return }
        failedIDs.removeAll()
        if loadedID == currentID, let item = player.currentItem, item.status != .failed {
          if activateAudio() { player.play() }
          playbackStatusChanged()
        } else if loadedID != currentID || player.currentItem != nil {
          load(track, position: position)
        }
      }
      completion?(success())
    case "pause":
      pause()
      completion?(success())
    case "seek":
      let duration = (currentTrack?["duration_ms"] as? NSNumber)?.int64Value ?? 0
      let value = (request["position_ms"] as? NSNumber)?.int64Value ?? 0
      position = max(0, duration > 0 ? min(value, duration) : value)
      if recoveryStartPosition != nil { recoveryStartPosition = position }
      if let id = currentID, id == loadedID, player.currentItem != nil {
        seekItem(to: position)
      }
      persistProgress()
      publish()
      completion?(success())
    default:
      mutate(request, completion: completion)
    }
  }

  private func mutate(_ request: Json, completion: ((Json) -> Void)?) {
    let op = request["op"] as? String ?? ""
    let wantsStart = ["play_now", "play_group", "replace_queue", "select", "next", "previous"].contains(op)
    let selectionRevision = pauseRevision
    if wantsStart { pendingSelections += 1 }
    store.async {
      let result = core(request)
      DispatchQueue.main.async {
        if wantsStart { self.pendingSelections -= 1 }
        defer { if wantsStart { self.resumeDeferredRecovery() } }
        guard result["ok"] as? Bool == true, let next = result["data"] as? Json else {
          completion?(result)
          return
        }
        let old = self.currentID
        self.snapshot = next
        let changed = old != self.currentID
        let canStartSelection = wantsStart && (self.pauseRevision == selectionRevision || self.wantsPlayback)
        let endedCurrent = !changed && self.deferredEndGeneration == self.generation
        if op == "play_now" && !changed && canStartSelection && !endedCurrent {
          self.perform(["op": "play"], completion: completion)
          return
        }
        let recovering = op == "skip_unavailable"
        if changed || wantsStart {
          if !recovering { self.failedIDs.removeAll() }
          self.advancingAfterFailure = false
          self.position = endedCurrent ? 0 : (next["position_ms"] as? NSNumber)?.int64Value ?? 0
        }
        if let track = self.currentTrack, canStartSelection || (!wantsStart && changed && self.wantsPlayback) {
          self.wantsPlayback = true
          self.load(track, position: self.position)
        } else if changed || wantsStart {
          self.discardItem()
          self.wantsPlayback = false
          self.status = "paused"
          self.error = nil
          self.quality = ""
        }
        self.publish(includeSnapshot: true)
        completion?(self.success())
      }
    }
  }

  private func pause() {
    pauseRevision += 1
    wantsPlayback = false
    interrupted = false
    player.pause()
    status = "paused"
    capturePosition()
    persistProgress()
    publish()
  }

  private func load(_ track: Json, position: Int64, retry: Bool = false) {
    guard let id = currentID else { return }
    if !retry { streamRecovery = PlaybackStreamRecovery() }
    let skip = streamRecovery.candidate
    discardItem()
    let request = generation
    loadedID = id
    self.position = position
    recoveryStartPosition = position
    lastPersisted = position
    quality = ""
    status = wantsPlayback ? "buffering" : "paused"
    error = nil
    publish()
    network.async {
      let result: Json
      if let path = track["local_path"] as? String {
        result = ["ok": true, "data": ["url": URL(fileURLWithPath: path).absoluteString, "quality": "本机"]]
      } else {
        result = core(["op": "stream", "track": track, "skip": skip])
      }
      DispatchQueue.main.async {
        guard self.generation == request, self.currentID == id else { return }
        guard result["ok"] as? Bool == true, let stream = result["data"] as? Json,
              let source = stream["url"] as? String, let url = URL(string: source) else {
          let details = result["error"] as? Json
          let code = details?["code"] as? String ?? ""
          let message = details?["message"] as? String ?? "没有可用的音轨"
          if self.streamRecovery.shouldSkipSourceError(code) {
            self.skipUnavailable(reason: code, message: message)
          } else {
            self.fail(message)
          }
          return
        }
        self.quality = stream["quality"] as? String ?? ""
        self.install(url, headers: stream["headers"] as? [String: String] ?? [:],
                     mime: stream["mime"] as? String ?? "audio/mp4", generation: request)
      }
    }
  }

  private func install(_ url: URL, headers: [String: String], mime: String, generation: Int) {
    let item: AVPlayerItem
    if !headers.isEmpty, let loader = AudioResourceLoader(url: url, headers: headers, mime: mime) {
      assetLoader = loader
      let asset = AVURLAsset(url: loader.assetURL)
      asset.resourceLoader.setDelegate(loader, queue: loader.queue)
      item = AVPlayerItem(asset: asset)
    } else {
      item = AVPlayerItem(url: url)
    }
    itemObserver = item.observe(\.status, options: [.initial, .new]) { [weak self] item, _ in
      DispatchQueue.main.async {
        guard let self, self.generation == generation, self.player.currentItem === item else { return }
        if item.status == .readyToPlay {
          let desiredPosition = self.position
          self.seekItem(to: desiredPosition) {
            guard self.generation == generation else { return }
            if self.wantsPlayback && !self.interrupted {
              if self.activateAudio() { self.player.play() }
            }
            self.playbackStatusChanged()
          }
        } else if item.status == .failed {
          self.retryStream(item.error)
        }
      }
    }
    player.replaceCurrentItem(with: item)
  }

  private func retryStream(_ error: Error?) {
    capturePosition()
    guard let track = currentTrack, track["local_path"] is NSNull || track["local_path"] == nil else {
      fail("无法播放该音频文件")
      return
    }
    let mediaError = error as? AVError
    let statusCode = assetLoader?.lastHttpError
    let underlying = (error as NSError?)?.userInfo[NSUnderlyingErrorKey] as? Error
    let urlError = (error as? URLError) ?? (underlying as? URLError)
    let networkFailure = urlError.map {
      [URLError.notConnectedToInternet, .networkConnectionLost, .timedOut,
       .cannotFindHost, .cannotConnectToHost, .dnsLookupFailed].contains($0.code)
    } ?? false
    let unsupported = statusCode == nil && (
      mediaError?.code == .decoderNotFound ||
      mediaError?.code == .fileFormatNotRecognized ||
      mediaError?.code == .operationNotSupportedForAsset
    )
    switch streamRecovery.afterFailure(
      httpStatus: statusCode, networkFailure: networkFailure, unsupported: unsupported
    ) {
    case .retry:
      load(track, position: position, retry: true)
    case .skip:
      skipUnavailable(reason: "unsupported_audio", message: "没有可用的音轨")
    case .stop:
      fail("音频流暂时无法播放，请重试")
    }
  }

  private func skipUnavailable(reason: String, message: String) {
    if pendingSelections > 0 {
      capturePosition()
      discardItem()
      deferredUnavailable = DeferredUnavailable(generation: generation, reason: reason, message: message)
      return
    }
    guard wantsPlayback, let id = currentID, failedIDs.insert(id).inserted else {
      fail(message)
      return
    }
    capturePosition()
    persistProgress()
    discardItem()
    let requestGeneration = generation
    advancingAfterFailure = true
    status = "buffering"
    playbackLog.notice("Unavailable playback entry \(id): \(reason, privacy: .public); trying the next entry")
    publish()
    mutate(["op": "skip_unavailable", "id": id, "failed_ids": failedIDs.sorted()]) { response in
      if self.currentID == id && self.generation == requestGeneration {
        self.fail(response["ok"] as? Bool == true ? "播放列表中没有后续可播放的曲目\n\(message)" : message)
      }
    }
  }

  private func resumeDeferredRecovery() {
    guard pendingSelections == 0 else { return }
    let deferred = deferredUnavailable
    let ended = deferredEndGeneration
    deferredUnavailable = nil
    deferredEndGeneration = nil
    if let deferred, deferred.generation == generation {
      skipUnavailable(reason: deferred.reason, message: deferred.message)
    }
    if ended == generation { advanceAfterEnd() }
  }

  private func seekItem(to millis: Int64, completion: (() -> Void)? = nil) {
    let itemGeneration = generation
    seekGeneration += 1
    let seek = seekGeneration
    positionObservable = false
    let time = CMTime(value: millis, timescale: 1000)
    player.seek(to: time, toleranceBefore: .zero, toleranceAfter: .zero) { _ in
      DispatchQueue.main.async {
        guard self.generation == itemGeneration else { return }
        if self.seekGeneration == seek { self.positionObservable = true }
        completion?()
      }
    }
  }

  private func activateAudio() -> Bool {
    let audio = AVAudioSession.sharedInstance()
    do {
      try audio.setCategory(.playback)
      try audio.setActive(true)
      return true
    } catch {
      fail("无法启用系统音频会话")
      return false
    }
  }

  private func capturePosition() {
    guard positionObservable, loadedID == currentID, player.currentItem != nil else { return }
    let seconds = player.currentTime().seconds
    guard seconds.isFinite, seconds >= 0, seconds != 0 || position == 0 else { return }
    position = Int64(seconds * 1000)
  }

  private func discardItem() {
    generation += 1
    positionObservable = false
    loadedID = nil
    recordedID = nil
    itemObserver = nil
    player.pause()
    player.replaceCurrentItem(with: nil)
    assetLoader = nil
  }

  private func fail(_ message: String) {
    capturePosition()
    persistProgress()
    discardItem()
    wantsPlayback = false
    advancingAfterFailure = false
    status = "error"
    error = message
    publish()
  }

  private func playbackStatusChanged() {
    guard error == nil else { return }
    if player.timeControlStatus == .playing && loadedID == currentID && player.currentItem != nil {
      status = "playing"
      if let id = currentID, id != recordedID {
        recordedID = id
        mutate(["op": "record_play", "id": id], completion: nil)
      }
    } else if wantsPlayback && !interrupted {
      status = "buffering"
    } else {
      status = "paused"
    }
    publish()
  }

  private func tick(_ time: CMTime) {
    guard let id = currentID, id == loadedID, status == "playing", positionObservable else { return }
    let seconds = time.seconds
    guard seconds.isFinite && seconds >= 0 else { return }
    position = Int64(seconds * 1000)
    if let start = recoveryStartPosition, position > start {
      streamRecovery.confirmProgress()
      failedIDs.removeAll()
      recoveryStartPosition = nil
    }
    if abs(position - lastPersisted) >= 4_000 { persistProgress() }
    publish()
  }

  @objc private func persistProgress() {
    guard let id = currentID else { return }
    let value = position
    lastPersisted = value
    store.async { _ = core(["op": "progress", "id": id, "position_ms": value]) }
  }

  @objc private func ended(_ notification: Notification) {
    DispatchQueue.main.async {
      guard let item = notification.object as? AVPlayerItem, item === self.player.currentItem else { return }
      self.advanceAfterEnd()
    }
  }

  private func advanceAfterEnd() {
    guard wantsPlayback, !interrupted else { return }
    if pendingSelections > 0 {
      deferredEndGeneration = generation
    } else {
      perform(["op": "next", "natural": true])
    }
  }

  @objc private func failedToEnd(_ notification: Notification) {
    DispatchQueue.main.async {
      guard let item = notification.object as? AVPlayerItem, item === self.player.currentItem else { return }
      self.retryStream(notification.userInfo?[AVPlayerItemFailedToPlayToEndTimeErrorKey] as? Error ?? item.error)
    }
  }

  @objc private func interruption(_ notification: Notification) {
    guard let type = notification.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt else { return }
    if type == AVAudioSession.InterruptionType.began.rawValue {
      interrupted = true
      player.pause()
      capturePosition()
      persistProgress()
      playbackStatusChanged()
    } else {
      interrupted = false
      let options = AVAudioSession.InterruptionOptions(
        rawValue: notification.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0
      )
      if wantsPlayback && options.contains(.shouldResume) {
        if activateAudio() { player.play() }
      } else {
        pauseRevision += 1
        wantsPlayback = false
      }
      playbackStatusChanged()
    }
  }

  @objc private func routeChanged(_ notification: Notification) {
    let reason = notification.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt
    if reason == AVAudioSession.RouteChangeReason.oldDeviceUnavailable.rawValue { pause() }
  }

  private func event(includeSnapshot: Bool) -> Json {
    var event: Json = [
      "sequence": eventSequence, "status": status, "position_ms": position, "quality": quality,
      "error": error as Any? ?? NSNull(),
    ]
    if includeSnapshot { event["snapshot"] = snapshot }
    return event
  }

  private func success() -> Json {
    ["ok": true, "data": event(includeSnapshot: true)]
  }

  private func publish(includeSnapshot: Bool = false) {
    eventSequence += 1
    if let callback {
      let payload = jsonText(event(includeSnapshot: includeSnapshot))
      Task { @MainActor in try? await callback.playbackChanged(event: payload) }
    }
    updateNowPlaying(includeMetadata: includeSnapshot)
    updateWidget()
  }

  private func updateWidget() {
    guard let defaults = widgetDefaults else { return }
    let now = Date()
    let state: NowPlayingWidgetState
    if let track = currentTrack, let bvid = track["bvid"] as? String, let cid = track["cid"] as? NSNumber {
      state = NowPlayingWidgetState(
        trackID: "\(bvid):\(cid.int64Value)",
        title: String((track["title"] as? String ?? "").prefix(160)),
        artist: String((track["artist"] as? String ?? "").prefix(100)),
        status: status == "playing" ? .playing : (status == "buffering" ? .buffering : .paused),
        date: now
      )
    } else {
      state = .empty
    }
    let previous = lastWidgetState ?? NowPlayingWidgetState.saved(in: defaults)
    let changed = !state.sameSelection(as: previous)
    let renewalDue = state.status.active && state.updatedAtMs - previous.updatedAtMs >= 60_000
    guard changed || renewalDue, let data = try? JSONEncoder().encode(state) else { return }
    defaults.set(data, forKey: NowPlayingWidgetState.storageKey)
    lastWidgetState = state
    if changed || previous.expiry.map({ $0 <= now }) == true {
      WidgetCenter.shared.reloadTimelines(ofKind: NowPlayingWidgetState.kind)
    }
  }

  private func configureRemoteCommands() {
    let commands = MPRemoteCommandCenter.shared()
    let mapping: [(MPRemoteCommand, String)] = [
      (commands.playCommand, "play"), (commands.pauseCommand, "pause"),
      (commands.nextTrackCommand, "next"), (commands.previousTrackCommand, "previous"),
      (commands.togglePlayPauseCommand, "toggle"),
    ]
    for (command, operation) in mapping {
      command.addTarget { [weak self] _ in
        guard self != nil else { return .commandFailed }
        DispatchQueue.main.async {
          guard let self else { return }
          let op = operation == "toggle" ? (self.wantsPlayback ? "pause" : "play") : operation
          self.perform(["op": op])
        }
        return .success
      }
    }
    commands.changePlaybackPositionCommand.addTarget { [weak self] event in
      guard let self, let change = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
      DispatchQueue.main.async { self.perform(["op": "seek", "position_ms": Int64(change.positionTime * 1000)]) }
      return .success
    }
  }

  private func updateNowPlaying(includeMetadata: Bool) {
    let center = MPNowPlayingInfoCenter.default()
    guard let track = currentTrack else { center.nowPlayingInfo = nil; return }
    var info = center.nowPlayingInfo ?? [:]
    if includeMetadata || info.isEmpty {
      info[MPMediaItemPropertyTitle] = track["title"]
      info[MPMediaItemPropertyArtist] = track["artist"]
      info[MPMediaItemPropertyPlaybackDuration] = ((track["duration_ms"] as? Double) ?? 0) / 1000
      let cover = track["cover_url"] as? String
      if cover != artworkURL {
        artworkURL = cover
        artwork = nil
        info.removeValue(forKey: MPMediaItemPropertyArtwork)
        if let cover, let url = URL(string: cover), url.scheme == "https" {
          URLSession.shared.dataTask(with: url) { [weak self] data, _, _ in
            guard let data, let image = UIImage(data: data) else { return }
            DispatchQueue.main.async {
              guard let self, self.artworkURL == cover else { return }
              self.artwork = MPMediaItemArtwork(boundsSize: image.size) { _ in image }
              self.updateNowPlaying(includeMetadata: false)
            }
          }.resume()
        }
      }
    }
    info[MPMediaItemPropertyArtwork] = artwork
    info[MPNowPlayingInfoPropertyElapsedPlaybackTime] = Double(position) / 1000
    info[MPNowPlayingInfoPropertyPlaybackRate] = status == "playing" ? 1.0 : 0.0
    center.nowPlayingInfo = info
  }
}

final class MusicVideoFactory: NSObject, FlutterPlatformViewFactory {
  private let audio: BiliMusicPlayer
  private let messenger: FlutterBinaryMessenger

  init(audio: BiliMusicPlayer, messenger: FlutterBinaryMessenger) {
    self.audio = audio
    self.messenger = messenger
  }

  func createArgsCodec() -> FlutterMessageCodec & NSObjectProtocol {
    FlutterStandardMessageCodec.sharedInstance()
  }

  func create(withFrame frame: CGRect, viewIdentifier viewId: Int64, arguments args: Any?) -> FlutterPlatformView {
    let arguments = args as? Json ?? [:]
    return MusicVideoPlatformView(surface: MusicVideoSurface(
      frame: frame, audio: audio,
      sizeChannel: FlutterMethodChannel(name: "bilimusic/video/\(viewId)", binaryMessenger: messenger),
      bvid: arguments["bvid"] as? String ?? "",
      cid: (arguments["cid"] as? NSNumber)?.int64Value ?? 0,
      loadingLabel: arguments["loading"] as? String ?? "正在加载视频…",
      retryLabel: arguments["retry"] as? String ?? "视频暂时无法播放，点按重试"
    ))
  }
}

private final class MusicVideoPlatformView: NSObject, FlutterPlatformView {
  private let surface: MusicVideoSurface
  init(surface: MusicVideoSurface) { self.surface = surface }
  func view() -> UIView { surface }
}

private final class MusicVideoSurface: UIView {
  override class var layerClass: AnyClass { AVPlayerLayer.self }

  private weak var audio: BiliMusicPlayer?
  private let bvid: String
  private let cid: Int64
  private let loadingLabel: String
  private let retryLabel: String
  private let sizeChannel: FlutterMethodChannel
  private let picture = AVPlayer()
  private let message = UIButton(type: .system)
  private var loader: AudioResourceLoader?
  private var itemStatus: NSKeyValueObservation?
  private var itemSize: NSKeyValueObservation?
  private var pictureReady: NSKeyValueObservation?
  private var timer: Timer?
  private var generation = 0
  private var needsSeek = true
  private var seeking = false
  private var aspectRatio: Double?
  private var bufferingSince: TimeInterval?

  private var pictureLayer: AVPlayerLayer { layer as! AVPlayerLayer }

  init(frame: CGRect, audio: BiliMusicPlayer, sizeChannel: FlutterMethodChannel, bvid: String,
       cid: Int64, loadingLabel: String, retryLabel: String) {
    self.audio = audio
    self.sizeChannel = sizeChannel
    self.bvid = bvid
    self.cid = cid
    self.loadingLabel = loadingLabel
    self.retryLabel = retryLabel
    super.init(frame: frame)
    sizeChannel.setMethodCallHandler { [weak self] call, result in
      switch call.method {
      case "getAspectRatio": result(self?.aspectRatio)
      case "retryIfNeeded": result(self?.retryIfNeeded() ?? false)
      default: result(FlutterMethodNotImplemented)
      }
    }
    backgroundColor = .black
    picture.isMuted = true
    pictureLayer.videoGravity = .resizeAspect
    pictureLayer.player = picture
    message.setTitleColor(.white, for: .normal)
    message.addTarget(self, action: #selector(load), for: .touchUpInside)
    message.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    message.frame = bounds
    addSubview(message)
    pictureReady = pictureLayer.observe(\.isReadyForDisplay, options: [.new]) { [weak self] _, _ in
      DispatchQueue.main.async {
        if let self, self.pictureLayer.isReadyForDisplay, !self.message.isEnabled {
          self.message.isHidden = true
        }
      }
    }
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) { fatalError("init(coder:) has not been implemented") }

  deinit {
    sizeChannel.setMethodCallHandler(nil)
    timer?.invalidate()
    loader?.close()
  }

  override func didMoveToWindow() {
    super.didMoveToWindow()
    if window == nil { stop() } else { load() }
  }

  @objc private func load() {
    stop()
    let request = generation
    message.isHidden = false
    message.isEnabled = false
    message.setTitle(loadingLabel, for: .normal)
    audio?.videoStream(bvid: bvid, cid: cid) { [weak self] response in
      guard let self, self.window != nil, self.generation == request else { return }
      guard response["ok"] as? Bool == true, let stream = response["data"] as? Json,
            let address = stream["url"] as? String, let url = URL(string: address),
            let loader = AudioResourceLoader(url: url, headers: stream["headers"] as? [String: String] ?? [:],
                                             mime: "video/mp4") else {
        self.fail()
        return
      }
      self.loader = loader
      let asset = AVURLAsset(url: loader.assetURL)
      asset.resourceLoader.setDelegate(loader, queue: loader.queue)
      let item = AVPlayerItem(asset: asset)
      self.itemStatus = item.observe(\.status, options: [.initial, .new]) { [weak self] item, _ in
        DispatchQueue.main.async {
          guard let self, self.picture.currentItem === item else { return }
          if item.status == .failed { self.fail() }
          if item.status == .readyToPlay { self.syncToAudio() }
        }
      }
      self.itemSize = item.observe(\.presentationSize, options: [.initial, .new]) { [weak self] item, _ in
        DispatchQueue.main.async {
          guard let self, self.picture.currentItem === item else { return }
          let size = item.presentationSize
          guard size.width > 0, size.height > 0 else { return }
          let ratio = Double(size.width / size.height)
          guard ratio.isFinite, ratio != self.aspectRatio else { return }
          self.aspectRatio = ratio
          self.sizeChannel.invokeMethod("aspectRatioChanged", arguments: ratio)
        }
      }
      self.picture.replaceCurrentItem(with: item)
      self.timer = Timer.scheduledTimer(withTimeInterval: 0.15, repeats: true) { [weak self] _ in
        self?.syncToAudio()
      }
    }
  }

  private func syncToAudio() {
    guard window != nil, UIApplication.shared.applicationState == .active,
          let (position, playing) = audio?.videoPosition(bvid: bvid, cid: cid) else {
      picture.pause()
      needsSeek = true
      return
    }
    defer { updateLoadingIndicator(playing: playing) }
    if !playing { picture.pause() }
    guard picture.currentItem?.status == .readyToPlay, !seeking else { return }
    // Let AVPlayer finish buffering before correcting drift against the audio.
    if playing && !needsSeek && picture.timeControlStatus == .waitingToPlayAtSpecifiedRate {
      return
    }
    let current = picture.currentTime().seconds
    let tolerance = playing ? 0.4 : 0.12
    if needsSeek || !current.isFinite || abs(current - Double(position) / 1000) > tolerance {
      seeking = true
      needsSeek = false
      let request = generation
      picture.seek(to: CMTime(value: position, timescale: 1000),
                   toleranceBefore: .zero, toleranceAfter: .zero) { [weak self] _ in
        DispatchQueue.main.async {
          guard let self, self.generation == request else { return }
          self.seeking = false
        }
      }
    } else if playing && picture.rate == 0 {
      picture.play()
    }
  }

  private func updateLoadingIndicator(playing: Bool) {
    guard !message.isEnabled else { return }
    let now = ProcessInfo.processInfo.systemUptime
    let buffering = playing && !seeking && picture.timeControlStatus == .waitingToPlayAtSpecifiedRate
    bufferingSince = buffering ? bufferingSince ?? now : nil
    let stalled = bufferingSince.map { now - $0 >= 0.35 } ?? false
    message.isHidden = pictureLayer.isReadyForDisplay && !stalled
  }

  private func retryIfNeeded() -> Bool {
    guard window != nil, message.isEnabled, !message.isHidden else { return false }
    load()
    return true
  }

  private func stop() {
    generation += 1
    timer?.invalidate()
    timer = nil
    itemStatus = nil
    itemSize = nil
    picture.pause()
    picture.replaceCurrentItem(with: nil)
    loader?.close()
    loader = nil
    seeking = false
    needsSeek = true
    bufferingSince = nil
  }

  private func fail() {
    stop()
    message.isHidden = false
    message.isEnabled = true
    message.setTitle(retryLabel, for: .normal)
  }
}
