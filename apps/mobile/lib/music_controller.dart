import 'dart:async';

import 'package:signals_flutter/signals_flutter.dart';

import 'ui_language.dart';

part 'lan_sync_controller.dart';

typedef Json = Map<String, Object?>;

Json object(Object? value) =>
    value is Map ? Map<String, Object?>.from(value) : const {};

List<T> records<T>(Object? value, T Function(Json) read) => value is List
    ? value.whereType<Map>().map((row) => read(object(row))).toList()
    : const [];

class Track {
  Track.fromJson(this.json)
    : bvid = json['bvid'] as String? ?? '',
      cid = json['cid'] as int? ?? 0,
      title = json['title'] as String? ?? '',
      artist = json['artist'] as String? ?? '',
      cover = json['cover_url'] as String? ?? '',
      duration = json['duration_ms'] as int? ?? 0;

  final Json json;
  final String bvid;
  final int cid;
  final String title;
  final String artist;
  final String cover;
  final int duration;

  bool sameAs(Track track) => bvid == track.bvid && cid == track.cid;
  bool get hasVideo =>
      json['local_path'] == null && bvid.startsWith('BV') && cid > 0;
  bool get cached => json['cached'] == true;
}

class QueueEntry {
  QueueEntry(Json json)
    : id = json['id'] as int,
      track = Track.fromJson(object(json['track']));

  final int id;
  final Track track;
}

class CachedSong {
  CachedSong(Json json)
    : track = Track.fromJson(object(json['track'])),
      size = json['size'] as int? ?? 0;

  final Track track;
  final int size;
}

class Playlist {
  Playlist(Json json)
    : id = json['id'] as int,
      name = json['name'] as String,
      tracks = records(json['tracks'], Track.fromJson);

  final int id;
  final String name;
  final List<Track> tracks;
}

class MusicSnapshot {
  MusicSnapshot(Json json)
    : queue = records(json['queue'], QueueEntry.new),
      currentEntry = json['current'] is Map
          ? QueueEntry(object(json['current']))
          : null,
      currentId = json['current_id'] as int?,
      nextListId = json['next_list_id'] as int?,
      position = json['position_ms'] as int? ?? 0,
      mode = json['mode'] as String? ?? 'order',
      theme = json['theme'] as String? ?? 'system',
      themeAccent = json['theme_accent'] as String? ?? 'cyan',
      uiLanguage = UiLanguage.fromId(json['ui_language']),
      history = records(json['history'], Track.fromJson),
      playlists = records(json['playlists'], Playlist.new);

  final List<QueueEntry> queue;
  final QueueEntry? currentEntry;
  final int? currentId;
  final int? nextListId;
  final int position;
  final String mode;
  final String theme;
  final String themeAccent;
  final UiLanguage uiLanguage;
  final List<Track> history;
  final List<Playlist> playlists;

  QueueEntry? get current =>
      currentEntry ?? queue.where((item) => item.id == currentId).firstOrNull;

  QueueEntry? get upcoming {
    final index = queue.indexWhere((item) => item.id == currentId);
    if (index < 0) {
      return queue.where((item) => item.id == nextListId).firstOrNull;
    }
    return index + 1 < queue.length ? queue[index + 1] : null;
  }

  bool favorite(Track track) => playlists
      .where((list) => list.id == 1)
      .any((list) => list.tracks.any(track.sameAs));
}

class TrackDetail {
  TrackDetail(Json json)
    : tracks = records(json['tracks'], Track.fromJson),
      selectedIndex = json['selected_index'] as int? ?? 0;

  final List<Track> tracks;
  final int selectedIndex;
}

abstract interface class MobileGateway {
  Stream<Json> get playback;
  Future<Json> call(Json request);
}

class MusicServiceException implements Exception {
  const MusicServiceException(this.message, {this.code});
  final String message;
  final String? code;

  @override
  String toString() => message;
}

class MusicController {
  MusicController(this._gateway) : lan = LanSyncController(_gateway);

  final MobileGateway _gateway;
  final LanSyncController lan;
  final snapshot = signal(MusicSnapshot(const {}));
  final status = signal('paused');
  final position = signal(0);
  final quality = signal('');
  final error = signal<String?>(null);
  final loading = signal(true);
  final results = signal<List<Track>>([]);
  final resultError = signal<String?>(null);
  final query = signal('');
  final searching = signal(false);
  final hasMore = signal(false);
  final cachingAudio = signal<Set<String>>({});
  final cachedAudio = signal<Set<String>>({});

  StreamSubscription<Json>? _subscription;
  int _searchId = 0;
  int _page = 1;
  int _sequence = -1;
  bool _disposed = false;

  Future<void> initialize() async {
    _subscription ??= _gateway.playback.listen(_onPlayback);
    unawaited(lan.initialize());
    loading.value = true;
    error.value = null;
    try {
      final response = await _gateway.call({'op': 'snapshot'});
      if (!_disposed) _applyResponse(response);
    } catch (failure) {
      if (!_disposed) error.value = failure.toString();
    } finally {
      if (!_disposed) loading.value = false;
    }
  }

  void _onPlayback(Json event) {
    if (_disposed) return;
    final sequence = event['sequence'] as int?;
    if (sequence != null) {
      if (sequence < _sequence) return;
      _sequence = sequence;
    }
    batch(() {
      final state = event['snapshot'];
      if (state != null) snapshot.value = MusicSnapshot(object(state));
      status.value = event['status'] as String? ?? status.value;
      position.value = event['position_ms'] as int? ?? snapshot.value.position;
      quality.value = event['quality'] as String? ?? '';
      error.value = event['error'] as String?;
    });
  }

  void _applyResponse(Json value) {
    if (value.containsKey('snapshot')) {
      _onPlayback(value);
    } else if (value.containsKey('queue')) {
      final update = MusicSnapshot(value);
      snapshot.value = update;
      position.value = update.position;
    }
  }

  Future<void> search(String text, {bool append = false}) async {
    final input = text.trim();
    final requestId = ++_searchId;
    query.value = input;
    if (!append) {
      results.value = [];
      _page = 1;
      hasMore.value = false;
    }
    resultError.value = null;
    if (input.isEmpty) {
      searching.value = false;
      return;
    }
    searching.value = true;
    final page = append ? _page + 1 : 1;
    try {
      final data = await _gateway.call({
        'op': 'search',
        'query': input,
        'page': page,
      });
      if (_disposed || requestId != _searchId) return;
      final videos = records(data['videos'], Track.fromJson);
      results.value = append ? [...results.value, ...videos] : videos;
      hasMore.value = data['has_more'] == true;
      _page = page;
    } catch (failure) {
      if (!_disposed && requestId == _searchId) {
        resultError.value = failure.toString();
      }
    } finally {
      if (!_disposed && requestId == _searchId) searching.value = false;
    }
  }

  Future<TrackDetail> detail(String input) async =>
      TrackDetail(await _gateway.call({'op': 'detail', 'input': input}));

  Future<void> cacheAudio(Track track) async {
    final bvid = track.bvid;
    if (track.cached ||
        cachedAudio.value.contains(bvid) ||
        cachingAudio.value.contains(bvid)) {
      return;
    }
    cachingAudio.value = {...cachingAudio.value, bvid};
    resultError.value = null;
    try {
      await _gateway.call({'op': 'cache_audio', 'bvid': bvid});
      if (!_disposed) cachedAudio.value = {...cachedAudio.value, bvid};
    } catch (failure) {
      if (!_disposed) resultError.value = failure.toString();
    } finally {
      if (!_disposed) {
        cachingAudio.value = {...cachingAudio.value}..remove(bvid);
      }
    }
  }

  Future<List<CachedSong>> listAudioCache() async {
    final data = await _gateway.call({'op': 'audio_cache_list'});
    return records(data['entries'], CachedSong.new);
  }

  Future<List<CachedSong>> clearAudioCache(Set<String>? bvids) async {
    final data = await _gateway.call({
      'op': 'clear_audio_cache',
      if (bvids != null) 'bvids': bvids.toList(),
    });
    final entries = records(data['entries'], CachedSong.new);
    if (!_disposed) {
      final remaining = entries.map((song) => song.track.bvid).toSet();
      batch(() {
        cachedAudio.value = remaining;
        results.value = [
          for (final track in results.value)
            Track.fromJson({
              ...track.json,
              'cached': remaining.contains(track.bvid),
            }),
        ];
      });
    }
    return entries;
  }

  Future<Json> lyrics(Track track) async => object(
    (await _gateway.call({'op': 'lyrics', 'track': track.json}))['lyrics'],
  );

  Future<Json> accountRequest(String op, {String? attemptId}) =>
      _gateway.call({'op': op, 'attempt_id': ?attemptId});

  Future<Json> remoteLibrary(Json request) => _gateway.call(request);

  Future<void> updateRemoteQueue(Json request) async {
    final result = await _gateway.call(request);
    if (!_disposed) _applyResponse(result);
  }

  Future<bool> command(String op, [Json fields = const {}]) async {
    error.value = null;
    try {
      final result = await _gateway.call({'op': op, ...fields});
      if (_disposed) return false;
      _applyResponse(result);
      return true;
    } catch (failure) {
      if (!_disposed) error.value = failure.toString();
      return false;
    }
  }

  Future<bool> play(Track track) => command('play_now', {'track': track.json});

  Future<bool> playGroup(List<Track> tracks) => tracks.length == 1
      ? play(tracks.single)
      : command('play_group', {
          'tracks': tracks.map((track) => track.json).toList(),
        });

  Future<bool> toggle() => command(
    {'playing', 'buffering'}.contains(status.value) ? 'pause' : 'play',
  );

  Future<bool> cycleMode() {
    const modes = ['order', 'repeat_all', 'repeat_one', 'shuffle'];
    final index = modes.indexOf(snapshot.value.mode);
    return command('set_mode', {'mode': modes[(index + 1) % modes.length]});
  }

  void dispose() {
    _disposed = true;
    lan.dispose();
    unawaited(_subscription?.cancel());
    for (final state in [
      snapshot,
      status,
      position,
      quality,
      error,
      loading,
      results,
      resultError,
      query,
      searching,
      hasMore,
      cachingAudio,
      cachedAudio,
    ]) {
      state.dispose();
    }
  }
}

String timeLabel(int milliseconds) {
  final seconds = (milliseconds / 1000).floor().clamp(0, 359999);
  final hours = seconds ~/ 3600;
  final minutes = (seconds ~/ 60) % 60;
  final remaining = seconds % 60;
  final clock =
      '${minutes.toString().padLeft(2, '0')}:${remaining.toString().padLeft(2, '0')}';
  return hours == 0 ? clock : '$hours:$clock';
}

bool looksLikeLink(String text) =>
    RegExp(
      r'^(BV[a-zA-Z0-9]+|av\d+)$',
      caseSensitive: false,
    ).hasMatch(text.trim()) ||
    RegExp(
      r'(^|[/\s])(?:[a-z]+\.)?(?:bilibili\.com|b23\.tv)/',
      caseSensitive: false,
    ).hasMatch(text);
