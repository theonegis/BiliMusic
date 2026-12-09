import SwiftUI
import WidgetKit

private struct Entry: TimelineEntry {
  let date: Date
  let state: NowPlayingWidgetState
}

private struct Provider: TimelineProvider {
  func placeholder(in context: Context) -> Entry {
    Entry(date: Date(), state: .preview)
  }

  func getSnapshot(in context: Context, completion: @escaping (Entry) -> Void) {
    completion(context.isPreview ? placeholder(in: context) : entries(at: Date())[0])
  }

  func getTimeline(in context: Context, completion: @escaping (Timeline<Entry>) -> Void) {
    let schedule = entries(at: Date())
    let policy: TimelineReloadPolicy = schedule.count > 1 ? .atEnd : .never
    completion(Timeline(entries: schedule, policy: policy))
  }

  private func entries(at now: Date) -> [Entry] {
    let state = NowPlayingWidgetState.saved()
    guard let expiry = state.expiry else { return [Entry(date: now, state: state)] }
    guard expiry > now else { return [Entry(date: now, state: state.paused)] }
    return [Entry(date: now, state: state), Entry(date: expiry, state: state.paused)]
  }
}

private struct NowPlayingCard: View {
  @Environment(\.colorScheme) private var scheme
  @Environment(\.widgetFamily) private var family
  let entry: Entry

  private var dark: Bool { scheme == .dark }
  private var ink: Color { dark ? Color(rgb: 0xe7f6f4) : Color(rgb: 0x15383e) }
  private var secondary: Color { dark ? Color(rgb: 0xabc5cb) : Color(rgb: 0x496870) }
  private var accent: Color { dark ? Color(rgb: 0x85e6d7) : Color(rgb: 0x0c666e) }
  private var hasTrack: Bool { entry.state.trackID != nil }
  private var label: String {
    switch entry.state.status {
    case .empty: "音乐播放器"
    case .paused: "已暂停"
    case .buffering: "正在缓冲"
    case .playing: "正在播放"
    }
  }
  private var background: LinearGradient {
    LinearGradient(
      colors: dark ? [Color(rgb: 0x214c50), Color(rgb: 0x112830)]
                   : [Color(rgb: 0xeaf5f5), Color(rgb: 0xd4efea)],
      startPoint: .topLeading, endPoint: .bottomTrailing
    )
  }

  var body: some View {
    let content = Group {
      if family == .systemSmall {
        VStack(alignment: .leading, spacing: 7) {
          badge
          Spacer(minLength: 2)
          trackLabels
        }
      } else {
        HStack(spacing: 15) {
          disc(size: 62)
          VStack(alignment: .leading, spacing: 6) {
            badge
            trackLabels
          }
          Spacer(minLength: 0)
        }
      }
    }
    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
    .foregroundStyle(ink)
    .widgetURL(URL(string: hasTrack ? "bilimusic://app/playing" : "bilimusic://app/"))
    if #available(iOSApplicationExtension 17.0, *) {
      content.containerBackground(for: .widget) { background }
    } else {
      content.padding(14).background(background)
    }
  }

  private var badge: some View {
    HStack(spacing: 5) {
      if family == .systemSmall {
        Image(systemName: "waveform")
          .accessibilityHidden(true)
      }
      Text(label)
        .lineLimit(1)
    }
    .font(.caption.weight(.semibold))
    .foregroundStyle(accent)
  }

  private var trackLabels: some View {
    VStack(alignment: .leading, spacing: 3) {
      Text(hasTrack ? entry.state.title : "BiliMusic")
        .font(.headline.weight(.bold))
        .lineLimit(family == .systemSmall ? 2 : 1)
        .minimumScaleFactor(0.76)
      Text(hasTrack ? (entry.state.artist.isEmpty ? "打开播放器" : entry.state.artist) : "打开应用，开始听歌")
        .font(.caption)
        .foregroundStyle(secondary)
        .lineLimit(1)
        .minimumScaleFactor(0.78)
    }
  }

  private func disc(size: CGFloat) -> some View {
    ZStack {
      Circle().fill(
        LinearGradient(
          colors: [Color(rgb: 0x0c666e), Color(rgb: 0x15383e)],
          startPoint: .topLeading, endPoint: .bottomTrailing
        )
      )
      Circle().strokeBorder(Color.white.opacity(0.28)).padding(7)
      Circle().strokeBorder(Color.white.opacity(0.24)).padding(13)
      Image(systemName: entry.state.status.active ? "waveform" : "music.note")
        .font(.system(size: 20, weight: .medium))
        .foregroundStyle(Color(rgb: 0xe7f6f4))
    }
    .frame(width: size, height: size)
    .accessibilityHidden(true)
  }
}

private extension Color {
  init(rgb: UInt32) {
    self.init(
      red: Double((rgb >> 16) & 255) / 255,
      green: Double((rgb >> 8) & 255) / 255,
      blue: Double(rgb & 255) / 255
    )
  }
}

@main
struct NowPlayingWidget: Widget {
  var body: some WidgetConfiguration {
    StaticConfiguration(kind: NowPlayingWidgetState.kind, provider: Provider()) {
      NowPlayingCard(entry: $0)
    }
    .configurationDisplayName("BiliMusic")
    .description("查看当前曲目与播放状态，点按进入播放器。")
    .supportedFamilies([.systemSmall, .systemMedium])
  }
}
