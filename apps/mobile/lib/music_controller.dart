import 'dart:async';

import 'package:signals_flutter/signals_flutter.dart';

import 'ui_language.dart';

part 'lan_sync_controller.dart';

typedef Json = Map<String, Object?>;
typedef TrackId = ({String bvid, int cid});

enum AudioCacheStatus { available, caching, cached }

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

  TrackId get id => (bvid: bvid, cid: cid);
  bool sameAs(Track track) => id == track.id;
  bool get canCacheAudio => json['local_path'] == null && bvid.startsWith('BV');
  bool get hasVideo => canCacheAudio && cid > 0;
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
      size = json['size'] as int? ?? 0,
      firstSegment = json['first_segment'] == true;

  final Track track;
  final int size;
  final bool firstSegment;
}

class Playlist {
  Playlist(Json json)
    : id = json['id'] as int,
      creatorId = json['creator_id'] as int?,
      name = json['name'] as String,
      tracks = records(json['tracks'], Track.fromJson);

  final int id;
  final int? creatorId;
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

  Track? get selected => selectedIndex >= 0 && selectedIndex < tracks.length
      ? tracks[selectedIndex]
      : tracks.firstOrNull;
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
  final queueResults = signal<List<QueueEntry>>([]);
  final results = signal<List<Track>>([]);
  final resultError = signal<String?>(null);
  final query = signal('');
  final searching = signal(false);
  final hasMore = signal(false);
  final _audioCacheJobs = signal<Map<TrackId, Future<void>>>({});
  final _audioCache = signal((tracks: <TrackId>{}, loaded: false));

  StreamSubscription<Json>? _subscription;
  Future<void>? _cacheIndex;
  int _searchId = 0;
  int _page = 1;
  int _sequence = -1;
  bool _disposed = false;

  Future<void> initialize() async {
    _subscription ??= _gateway.playback.listen(_onPlayback);
    unawaited(lan.initialize());
    _cacheIndex ??= _loadCacheIndex();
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

  Future<void> search(
    String text, {
    bool append = false,
    Future<void> Function(String)? openLink,
  }) async {
    final input = text.trim();
    if (append && (!hasMore.value || input != query.value || searching.value)) {
      return;
    }
    final requestId = ++_searchId;
    query.value = input;
    if (!append) {
      results.value = [];
      _page = 1;
      hasMore.value = false;
      queueResults.value = input.isEmpty ? [] : _searchQueue(input);
    }
    resultError.value = null;
    if (input.isEmpty || queueResults.value.isNotEmpty) {
      searching.value = false;
      return;
    }
    if (openLink != null && looksLikeLink(input)) {
      searching.value = false;
      await openLink(input);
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

  List<QueueEntry> _searchQueue(String input) {
    final words = input.toLowerCase().split(RegExp(r'\s+'));
    return snapshot.value.queue.where((entry) {
      final track = entry.track;
      final terms = '${track.title} ${track.artist} ${track.bvid}'
          .toLowerCase();
      return words.every(terms.contains);
    }).toList();
  }

  Future<TrackDetail> detail(String input, {bool preferCached = false}) async =>
      TrackDetail(
        await _gateway.call({
          'op': 'detail',
          'input': input,
          if (preferCached) 'prefer_cached': true,
        }),
      );

  Future<Track> resolveSearchTrack(Track track) async {
    if (track.cid > 0) return track;
    final resolved = (await detail(track.bvid, preferCached: true)).selected;
    if (resolved == null) {
      throw const MusicServiceException('该视频没有可播放的分段');
    }
    return resolved;
  }

  bool _isAudioCached(Track track) {
    final cache = _audioCache.value;
    return cache.tracks.contains(track.id) || (!cache.loaded && track.cached);
  }

  AudioCacheStatus audioCacheStatus(Track track) {
    if (_isAudioCached(track)) return AudioCacheStatus.cached;
    return _audioCacheJobs.value.containsKey(track.id)
        ? AudioCacheStatus.caching
        : AudioCacheStatus.available;
  }

  Future<void> cacheAudio(Track track) async {
    if (_disposed ||
        !track.canCacheAudio ||
        audioCacheStatus(track) != AudioCacheStatus.available) {
      return;
    }
    final jobs = _audioCacheJobs.value;
    // A search result without a CID can resolve to a segment being cached.
    final previous = jobs.entries
        .where((job) => job.key.bvid == track.bvid)
        .lastOrNull
        ?.value;
    final job = _downloadAudio(track, previous);
    _audioCacheJobs.value = {...jobs, track.id: job};
    try {
      await job;
    } finally {
      if (!_disposed) {
        _audioCacheJobs.value = {..._audioCacheJobs.value}..remove(track.id);
      }
    }
  }

  Future<void> _downloadAudio(Track track, Future<void>? previous) async {
    await (_cacheIndex ??= _loadCacheIndex());
    if (previous != null) {
      try {
        await previous;
      } catch (_) {
        // Each request reports its own error, so later requests can still run.
      }
    }
    if (_disposed || _isAudioCached(track)) return;
    final data = await _gateway.call({
      'op': 'cache_audio',
      'bvid': track.bvid,
      if (track.cid > 0) 'cid': track.cid,
    });
    if (_disposed) return;
    final cid = data['cid'] as int?;
    if (data['cached'] != true || cid == null || cid <= 0) {
      throw const MusicServiceException('缓存响应无效');
    }
    final cache = _audioCache.value;
    _audioCache.value = (
      tracks: {
        ...cache.tracks,
        (bvid: track.bvid, cid: cid),
        if (data['first_segment'] == true || track.cid == 0)
          (bvid: track.bvid, cid: 0),
      },
      loaded: cache.loaded,
    );
  }

  Future<void> _loadCacheIndex() async {
    try {
      await listAudioCache();
    } catch (_) {
      // Search can still use cache hints when the local index is unavailable.
    }
  }

  Future<List<CachedSong>> listAudioCache() async {
    final data = await _gateway.call({'op': 'audio_cache_list'});
    return _applyCacheEntries(data);
  }

  Future<List<CachedSong>> clearAudioCache(Set<TrackId>? tracks) async {
    final data = await _gateway.call({
      'op': 'clear_audio_cache',
      if (tracks != null)
        'tracks': [
          for (final track in tracks) {'bvid': track.bvid, 'cid': track.cid},
        ],
    });
    return _applyCacheEntries(data);
  }

  List<CachedSong> _applyCacheEntries(Json data) {
    final entries = records(data['entries'], CachedSong.new);
    if (!_disposed) {
      _audioCache.value = (
        tracks: {
          for (final song in entries) ...{
            song.track.id,
            if (song.firstSegment) (bvid: song.track.bvid, cid: 0),
          },
        },
        loaded: true,
      );
    }
    return entries;
  }

  Future<Json> lyrics(Track track) async => object(
    (await _gateway.call({'op': 'lyrics', 'track': track.json}))['lyrics'],
  );

  Future<Json> accountRequest(String op, {String? attemptId}) =>
      _gateway.call({'op': op, 'attempt_id': ?attemptId});

  Future<Json> remoteLibrary(Json request) => _gateway.call(request);

  final _refreshingCreators = <int>{};

  Future<int> saveCreator(
    int mid,
    String name, {
    int? revision,
    int? id,
  }) async {
    final result = await remoteLibrary({
      'op': 'remote_save_creator',
      'mid': mid,
      'name': name,
      'id': ?id,
      'revision': ?revision,
    });
    if (!_disposed) {
      final state = await _gateway.call({'op': 'snapshot'});
      if (!_disposed) _applyResponse(state);
    }
    return result['id'] as int;
  }

  Future<void> playPlaylist(Playlist list, int index) async {
    if (!await playGroup(list.tracks.sublist(index)) || _disposed) return;
    final mid = list.creatorId;
    if (mid == null || !_refreshingCreators.add(mid)) return;
    try {
      await saveCreator(mid, list.name, id: list.id);
    } catch (failure) {
      if (!_disposed) error.value = failure.toString();
    } finally {
      _refreshingCreators.remove(mid);
    }
  }

  Future<void> updateRemoteQueue(Json request) async {
    final result = await _gateway.call(request);
    if (_disposed) return;
    _applyResponse(result);
    if (request['op'] == 'append_tracks') {
      unawaited(_cacheQueuedTracks(records(request['tracks'], Track.fromJson)));
    }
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

  Future<bool> addToQueue(Track track) async {
    final added = await command('append', {'track': track.json});
    if (added) unawaited(_cacheQueuedTracks([track]));
    return added;
  }

  Future<void> _cacheQueuedTracks(List<Track> tracks) async {
    for (final track in tracks) {
      if (_disposed) return;
      if (!track.canCacheAudio) continue;
      try {
        await cacheAudio(track);
      } catch (failure) {
        if (!_disposed) error.value = failure.toString();
      }
    }
  }

  Future<bool> playGroup(List<Track> tracks) => tracks.length == 1
      ? play(tracks.single)
      : command('play_group', {
          'tracks': tracks.map((track) => track.json).toList(),
        });

  Future<bool> toggle() => command(
    {'playing', 'buffering'}.contains(status.value) ? 'pause' : 'play',
  );

  Future<bool> setMode(String mode) => command('set_mode', {'mode': mode});

  Future<bool> cycleMode() => setMode(switch (snapshot.value.mode) {
    'repeat_one' => 'order',
    'order' => 'shuffle',
    _ => 'repeat_one',
  });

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
      queueResults,
      results,
      resultError,
      query,
      searching,
      hasMore,
      _audioCacheJobs,
      _audioCache,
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
