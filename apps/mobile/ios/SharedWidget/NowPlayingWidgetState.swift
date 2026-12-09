import Foundation

struct NowPlayingWidgetState: Codable, Equatable {
  enum Playback: String, Codable {
    case empty, paused, buffering, playing

    var active: Bool { self == .playing || self == .buffering }
  }

  static let kind = "BiliMusicNowPlaying"
  static let empty = NowPlayingWidgetState(trackID: nil, title: "", artist: "", status: .empty)
  static let preview = NowPlayingWidgetState(
    trackID: "preview", title: "海岸线", artist: "雾岛 FM", status: .playing
  )
  static let activeLifetime: TimeInterval = 10 * 60
  static let storageKey = "bilimusic.widget.now-playing.v1"

  let version: Int
  let trackID: String?
  let title: String
  let artist: String
  let status: Playback
  let updatedAtMs: Int64

  init(trackID: String?, title: String, artist: String, status: Playback, date: Date = Date()) {
    version = 1
    self.trackID = trackID
    self.title = title
    self.artist = artist
    self.status = status
    updatedAtMs = Int64(date.timeIntervalSince1970 * 1000)
  }

  private enum CodingKeys: String, CodingKey {
    case version, title, artist, status
    case trackID = "track_id"
    case updatedAtMs = "updated_at_ms"
  }

  var expiry: Date? {
    status.active
      ? Date(timeIntervalSince1970: Double(updatedAtMs) / 1000 + Self.activeLifetime)
      : nil
  }

  var paused: Self {
    Self(trackID: trackID, title: title, artist: artist, status: .paused)
  }

  func sameSelection(as other: Self) -> Bool {
    trackID == other.trackID && title == other.title && artist == other.artist && status == other.status
  }

  static func defaults() -> UserDefaults? {
    guard let group = Bundle.main.object(forInfoDictionaryKey: "BiliMusicWidgetAppGroup") as? String,
          FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group) != nil else {
      return nil
    }
    return UserDefaults(suiteName: group)
  }

  static func saved(in defaults: UserDefaults? = defaults()) -> Self {
    guard let data = defaults?.data(forKey: storageKey),
          let snapshot = try? JSONDecoder().decode(Self.self, from: data),
          snapshot.version == 1 else {
      return .empty
    }
    return snapshot
  }
}
