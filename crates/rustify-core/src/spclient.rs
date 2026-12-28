use crate::cache::AudioCache;
use crate::client::ApiClient;
use crate::error::SpotifyError;
use crate::loudness::SongLoudness;
use crate::proto::{
    field_bytes, field_string, field_varint, first_bytes, first_varint, parse_fields,
};
use reqwest::Method;
use serde_json::{json, Value};
use rustify_proto::endpoints::*;
use rustify_proto::{DESKTOP_VERSION, USER_AGENT as DESKTOP_USER_AGENT};
use rustify_audio::GrowingAudio;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const CLIENT_ID: &str = "65b708073fc0480ea92a077233ca87bd";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum AudioQuality {
    #[default]
    Auto = 0,
    Lossless = 1,
    High = 2,
    Normal = 3,
    Low = 4,
    VeryHigh = 5,
}

impl AudioQuality {
    /// In the order Spotify's quality menus show them.
    pub const ALL: [Self; 6] = [
        Self::Auto,
        Self::Low,
        Self::Normal,
        Self::High,
        Self::VeryHigh,
        Self::Lossless,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|q| *q == self).unwrap_or(0)
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or(Self::Auto)
    }

    pub fn cache_tag(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Lossless => "lossless",
            Self::VeryHigh => "very_high",
            Self::High => "high",
            Self::Normal => "normal",
            Self::Low => "low",
        }
    }

    /// Audio file format ranks: 22 = FLAC 24-bit, 16 = FLAC, 2 = Ogg 320,
    /// 1 = Ogg 160, 0 = Ogg 96. Lower ranks are preferred, and every tier can
    /// fall back to a supported format below it.
    pub fn rank(self, format: u32) -> Option<u8> {
        match self {
            Self::Auto | Self::VeryHigh => match format {
                2 => Some(0),
                1 => Some(1),
                0 => Some(2),
                _ => None,
            },
            Self::Lossless => match format {
                22 => Some(0),
                16 => Some(1),
                2 => Some(2),
                1 => Some(3),
                0 => Some(4),
                _ => None,
            },
            Self::High => match format {
                1 => Some(0),
                0 => Some(1),
                2 => Some(2),
                _ => None,
            },
            Self::Normal => match format {
                0 => Some(0),
                1 => Some(1),
                2 => Some(2),
                _ => None,
            },
            Self::Low => match format {
                0 => Some(0),
                1 => Some(1),
                2 => Some(2),
                _ => None,
            },
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Automatic",
            Self::Lossless => "Lossless",
            Self::VeryHigh => "Very High",
            Self::High => "High",
            Self::Normal => "Normal",
            Self::Low => "Low",
        }
    }

    /// One line of size or connection detail under the quality choice.
    pub fn detail(self) -> &'static str {
        match self {
            Self::Auto => "Adjusts your quality (excluding lossless) to suit your connection.",
            Self::Lossless => "Up to 24-bit/44.1 kHz • FLAC",
            Self::VeryHigh => "320 kbps • 0.14 GB/hour",
            Self::High => "160 kbps • 0.07 GB/hour",
            Self::Normal => "96 kbps • 0.04 GB/hour",
            Self::Low => "24 kbps • 0.01 GB/hour",
        }
    }
}

static AUDIO_QUALITY: AtomicU8 = AtomicU8::new(0);

pub fn audio_quality() -> AudioQuality {
    AudioQuality::from_index(AUDIO_QUALITY.load(Ordering::Relaxed) as usize)
}

pub fn set_audio_quality(quality: AudioQuality) {
    let next = quality.index() as u8;
    let previous = AUDIO_QUALITY.swap(next, Ordering::Relaxed);
    if previous != next {
        if let Ok(mut cache) = shared_memory_cache().lock() {
            cache.clear();
        }
    }
}

#[derive(Debug, Clone)]
pub struct AudioFileEntry {
    pub file_id: String,
    pub format: u32,
    pub size_hint: u64,
}

/// Resolved autoplay continuation for a playback context.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoplayContext {
    /// Context URI returned by context-resolve (playlist or station, may have query).
    pub uri: String,
    pub title: String,
    pub tracks: Vec<String>,
}

struct MemoryAudio {
    uri: String,
    format: u32,
    bytes: u64,
    audio: Arc<GrowingAudio>,
}

#[derive(Clone)]
pub struct SpClient {
    pub(crate) api: ApiClient,
    /// Overrides the global streaming quality for this client (downloads).
    quality: Option<AudioQuality>,
}

const MEMORY_CACHE_ENTRIES: usize = 3;
const MEMORY_CACHE_MAX_BYTES: u64 = 12 * 1024 * 1024;

// These caches are process-wide so the playback engine and background
// prefetch/autoplay workers share learned format hints, Client-Tokens,
// rate-limit cooldowns and pre-fetched audio even though each worker owns its
// own reqwest pool and tokio runtime.
fn shared_client_token() -> &'static Mutex<Option<(String, Instant)>> {
    static CACHE: OnceLock<Mutex<Option<(String, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn shared_memory_cache() -> &'static Mutex<VecDeque<MemoryAudio>> {
    static CACHE: OnceLock<Mutex<VecDeque<MemoryAudio>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(VecDeque::new()))
}

impl SpClient {
    pub fn new(api: ApiClient) -> Self {
        Self { api, quality: None }
    }

    /// Uses an explicit quality tier instead of the listener's streaming setting.
    pub fn with_quality(mut self, quality: AudioQuality) -> Self {
        self.quality = Some(quality);
        self
    }

    fn chosen_quality(&self) -> AudioQuality {
        self.quality.unwrap_or_else(audio_quality)
    }

    pub fn api(&self) -> &ApiClient {
        &self.api
    }

    fn memory_get(&self, key: &str) -> Option<(u32, Arc<GrowingAudio>)> {
        let mut guard = shared_memory_cache().lock().ok()?;
        let pos = guard.iter().position(|m| m.uri == key)?;
        let item = guard.remove(pos)?;
        let out = (item.format, item.audio.clone());
        guard.push_back(item);
        Some(out)
    }

    fn memory_put(&self, key: &str, format: u32, audio: &Arc<GrowingAudio>) {
        let bytes = audio.len();
        if !(64..=MEMORY_CACHE_MAX_BYTES).contains(&bytes) {
            return;
        }
        let Ok(mut guard) = shared_memory_cache().lock() else {
            return;
        };
        guard.retain(|m| m.uri != key);
        guard.push_back(MemoryAudio {
            uri: key.to_string(),
            format,
            bytes,
            audio: audio.clone(),
        });
        while guard.len() > MEMORY_CACHE_ENTRIES
            || guard.iter().map(|m| m.bytes).sum::<u64>() > MEMORY_CACHE_MAX_BYTES
        {
            guard.pop_front();
        }
    }

    /// `[verified]` GET /playlist/v2/playlist/{id}?format=json
    pub async fn playlist_v2_json(&self, playlist_id: &str) -> Result<Value, SpotifyError> {
        let id = playlist_id
            .strip_prefix("spotify:playlist:")
            .unwrap_or(playlist_id);
        let url = format!("{SPCLIENT_BASE}{PATH_PLAYLIST_V2}{id}?format=json");
        self.api.get_json(&url).await
    }

    /// `[verified]` GET /playlist/v2/user/{username}/rootlist?format=json
    pub async fn rootlist_v2_json(&self, username: &str) -> Result<Value, SpotifyError> {
        let encoded = encode_segment(username);
        let url = format!("{SPCLIENT_BASE}{PATH_ROOTLIST_V2}{encoded}/rootlist?format=json");
        self.api.get_json(&url).await
    }

    /// `[verified]` POST /playlist/v2/user/{username}/rootlist/changes
    pub async fn rootlist_changes_json(
        &self,
        username: &str,
        body: &Value,
    ) -> Result<Value, SpotifyError> {
        let encoded = encode_segment(username);
        let url =
            format!("{SPCLIENT_BASE}{PATH_ROOTLIST_V2}{encoded}{PATH_ROOTLIST_CHANGES}");
        self.api.post_json(&url, body).await
    }

    /// `[verified]` POST /playlist/v2/playlist -> `{uri, revision}`.
    pub async fn create_playlist_json(&self, body: &Value) -> Result<Value, SpotifyError> {
        let url = format!("{SPCLIENT_BASE}{PATH_PLAYLIST_CREATE}");
        self.api.post_json(&url, body).await
    }

    /// `[verified]` POST /playlist/v2/playlist/{id}/changes.
    pub async fn playlist_changes_json(
        &self,
        playlist_uri: &str,
        body: &Value,
    ) -> Result<Value, SpotifyError> {
        let id = playlist_uri
            .strip_prefix("spotify:playlist:")
            .unwrap_or(playlist_uri);
        let url = format!("{SPCLIENT_BASE}{PATH_PLAYLIST_V2}{}{PATH_PLAYLIST_CHANGES}", encode_segment(id));
        self.api.post_json(&url, body).await
    }

    /// `[verified]` POST /context-resolve/v1/autoplay with protobuf
    /// `AutoplayContextRequest{context_uri=1, recent_track_uri=2}` -> JSON.
    pub async fn autoplay_context(
        &self,
        context_uri: &str,
        recent_track_uri: &str,
    ) -> Result<AutoplayContext, SpotifyError> {
        let mut body = Vec::new();
        field_string(&mut body, 1, context_uri);
        field_string(&mut body, 2, recent_track_uri);
        let url = format!("{SPCLIENT_BASE}{PATH_CONTEXT_RESOLVE_AUTOPLAY}");
        let raw = self
            .api
            .post_bytes_with_headers(
                &url,
                body,
                &[
                    ("Content-Type", "application/x-protobuf"),
                    ("Accept", "application/json"),
                    ("App-Platform", "Win32"),
                ],
            )
            .await?;
        parse_autoplay_context(&raw)
    }

    /// The playlist that Spotify has as the radio of an artist, a song, an album or a playlist. Its own
    /// client asks the same for "Go to artist radio".
    pub async fn radio_playlist(&self, seed: &str) -> Result<String, SpotifyError> {
        let v = self.api.get_json(&format!("{SPCLIENT_BASE}/inspiredby-mix/v2/seed_to_playlist/{seed}?response-format=json")).await?;
        parse_radio_playlist(&v).ok_or(SpotifyError::Status { status: 200, body: "no radio for this".into() })
    }

    /// The songs that do not count for what is recommended to `me`.
    pub async fn ignored_songs(&self, me: &str) -> Result<Vec<String>, SpotifyError> {
        let (mut out, mut token) = (Vec::new(), String::new());
        // One that never ends would not be believed.
        for _ in 0..40 {
            let mut body = Vec::new();
            field_string(&mut body, 1, me);
            field_string(&mut body, 2, IGNORED);
            if !token.is_empty() {
                field_string(&mut body, 3, &token)
            }
            field_varint(&mut body, 4, 300);
            let url = format!("{SPCLIENT_BASE}/collection/v2/paging");
            let page = self.api.post_bytes_with_headers(&url, body, &[("Content-Type", COLLECTION), ("Accept", COLLECTION)]).await?;
            let (songs, next) = parse_collection(&page)?;
            out.extend(songs);
            if next.is_empty() || next == token {
                break;
            }
            token = next
        }
        Ok(out)
    }
    /// Takes a song out of what recommendations for `me` are made from, or back in.
    pub async fn ignore_song(&self, me: &str, uri: &str, ignore: bool) -> Result<(), SpotifyError> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let url = format!("{SPCLIENT_BASE}/collection/v2/write");
        let body = collection_change(me, IGNORED, uri, now.as_secs(), !ignore, &format!("{:016x}", now.as_nanos() as u64));
        self.api.post_bytes_with_headers(&url, body, &[("Content-Type", COLLECTION), ("Accept", COLLECTION)]).await.map(|_| ())
    }

    /// `[verified]` GET /identity/v3/user/username/{username} -> protobuf bytes.
    pub async fn user_profile_proto(&self, username: &str) -> Result<Vec<u8>, SpotifyError> {
        let url = format!("{SPCLIENT_BASE}{PATH_IDENTITY_USER_USERNAME}{username}");
        self.api
            .get_bytes(&url, "application/protobuf")
            .await
    }

    /// `[verified]` POST /identity/v3/user/username/{username} with a protobuf
    /// `mask: ["name"]` update, as the desktop/web profile editor does.
    pub async fn edit_profile_name(&self, username: &str, name: &str) -> Result<(), SpotifyError> {
        let mut paths = Vec::new();
        field_string(&mut paths, 1, "name");
        let mut value = Vec::new();
        field_string(&mut value, 1, name);
        let mut profile = Vec::new();
        field_bytes(&mut profile, 2, &value);
        let mut body = Vec::new();
        field_bytes(&mut body, 1, &paths);
        field_bytes(&mut body, 2, &profile);
        let url = format!(
            "{SPCLIENT_BASE}/identity/v3/user/username/{}",
            encode_segment(username)
        );
        self.api
            .post_bytes_with_headers(
                &url,
                body,
                &[
                    ("Content-Type", "application/x-protobuf"),
                    ("Accept", "application/json"),
                ],
            )
            .await?;
        Ok(())
    }

    /// `[verified]` GET /user-profile-view/v3/profile/{username}?playlist_limit=...
    /// -> protobuf profile (name, avatar, counts, follow state, playlists).
    pub async fn profile_view_proto(
        &self,
        username: &str,
        playlists: u32,
        artists: u32,
        episodes: u32,
    ) -> Result<Vec<u8>, SpotifyError> {
        let url = format!(
            "{SPCLIENT_BASE}{PATH_USER_PROFILE_V3}{}?playlist_limit={playlists}&artist_limit={artists}&episode_limit={episodes}",
            encode_segment(username)
        );
        self.api
            .get_bytes(&url, "application/x-protobuf")
            .await
    }

    /// `[verified]` GET /user-profile-view/v3/profile/{username}/followers -> protobuf people list.
    pub async fn profile_followers_proto(&self, username: &str) -> Result<Vec<u8>, SpotifyError> {
        let url = format!(
            "{SPCLIENT_BASE}{PATH_USER_PROFILE_V3}{}/followers",
            encode_segment(username)
        );
        self.api
            .get_bytes(&url, "application/x-protobuf")
            .await
    }

    /// `[verified]` GET /user-profile-view/v3/profile/{username}/following -> protobuf list (artists/users).
    pub async fn profile_following_proto(&self, username: &str) -> Result<Vec<u8>, SpotifyError> {
        let url = format!(
            "{SPCLIENT_BASE}{PATH_USER_PROFILE_V3}{}/following",
            encode_segment(username)
        );
        self.api
            .get_bytes(&url, "application/x-protobuf")
            .await
    }

    /// Whether what a listener plays is hidden from the friends activity, or `None` where Spotify does
    /// not offer to hide it. POST /listening-activity/v1/hidden/state, as xpui does.
    pub async fn activity_hidden(&self, username: &str) -> Result<Option<bool>, SpotifyError> {
        let url = format!("{SPCLIENT_BASE}/listening-activity/v1/hidden/state");
        Ok(hidden_state(&self.api.post_json(&url, &json!({ "username": username })).await?))
    }
    /// PUT /listening-activity/v1/hide.
    pub async fn hide_activity(&self, username: &str, hide: bool) -> Result<(), SpotifyError> {
        let url = format!("{SPCLIENT_BASE}/listening-activity/v1/hide");
        self.api.send_json(Method::PUT, &url, Some(&json!({ "username": username, "hide": hide }))).await.map(|_| ())
    }
    /// GET /socialgraph/v4/{me}/is-blocking/{username} -> protobuf with a bool in its first field.
    pub async fn is_blocking(&self, me: &str, username: &str) -> Result<bool, SpotifyError> {
        let found = self.api.get_bytes(&blocking_url(me, username), "application/x-protobuf").await?;
        Ok(found.starts_with(&[8, 1]))
    }
    /// POST blocks and DELETE allows again, at the same address.
    pub async fn block_user(&self, me: &str, username: &str, block: bool) -> Result<(), SpotifyError> {
        let method = if block { Method::POST } else { Method::DELETE };
        self.api.send_json(method, &blocking_url(me, username), None).await.map(|_| ())
    }

    /// xpui playback helper: resolve audio file CDN URLs (legacy path).
    pub async fn storage_resolve_audio(
        &self,
        file_id_hex: &str,
        interactive: bool,
    ) -> Result<Value, SpotifyError> {
        let path = if interactive {
            format!("{PATH_STORAGE_RESOLVE_AUDIO}interactive/{file_id_hex}")
        } else {
            format!("{PATH_STORAGE_RESOLVE_AUDIO}{file_id_hex}")
        };
        let url = format!(
            "{SPCLIENT_BASE}{path}?version=10000000&product=9&platform=39&alt=json"
        );
        self.api.get_json(&url).await
    }

    /// `[verified]` GET storage-resolve for a concrete audio format and file id.
    pub async fn storage_resolve_audio_format(
        &self,
        format: u32,
        file_id_hex: &str,
    ) -> Result<Value, SpotifyError> {
        let url = format!(
            "{SPCLIENT_BASE}{PATH_STORAGE_RESOLVE_AUDIO}interactive/{format}/{file_id_hex}?version=10000000&product=9&platform=39&alt=json"
        );
        self.api.get_json(&url).await
    }

    /// Resolve and download an encrypted audio object from the CDN.
    pub async fn download_audio_interactive(
        &self,
        format: u32,
        file_id_hex: &str,
    ) -> Result<Vec<u8>, SpotifyError> {
        let js = self.storage_resolve_audio_format(format, file_id_hex).await?;
        let urls = js
            .get("cdnurl")
            .and_then(|v| v.as_array())
            .ok_or_else(|| SpotifyError::Status {
                status: 200,
                body: "storage-resolve response has no cdnurl array".into(),
            })?;
        let mut last = None;
        for url in urls.iter().filter_map(|u| u.as_str()) {
            match self
                .api
                .get_public_bytes(
                    url,
                    &[
                        ("User-Agent", DESKTOP_USER_AGENT),
                        ("Range", "bytes=0-"),
                    ],
                )
                .await
            {
                Ok(data) => return Ok(data),
                Err(e) => last = Some(e),
            }
        }
        Err(last.unwrap_or_else(|| SpotifyError::Status {
            status: 404,
            body: "no CDN URL worked".into(),
        }))
    }

    /// Request a spclient Client-Token from clienttoken.spotify.com.
    pub async fn fetch_client_token(&self) -> Result<String, SpotifyError> {
        let device_id = crate::user_data::stable_device_id();

        let mut win = Vec::new();
        field_varint(&mut win, 1, 10);
        field_varint(&mut win, 3, 22631);
        field_varint(&mut win, 4, 2);
        field_varint(&mut win, 6, 9);
        field_varint(&mut win, 7, 34404);
        field_varint(&mut win, 8, 34404);
        field_varint(&mut win, 10, 1);

        let mut inner = Vec::new();
        field_bytes(&mut inner, 4, &win);
        let mut conn = Vec::new();
        field_bytes(&mut conn, 1, &inner);
        field_string(&mut conn, 2, &device_id);

        let mut client_data = Vec::new();
        field_string(&mut client_data, 1, DESKTOP_VERSION);
        field_string(&mut client_data, 2, CLIENT_ID);
        field_bytes(&mut client_data, 3, &conn);

        let mut req = Vec::new();
        field_varint(&mut req, 1, 1);
        field_bytes(&mut req, 2, &client_data);

        let url = "https://clienttoken.spotify.com/v1/clienttoken";
        let resp = self
            .api
            .post_bytes_with_headers(
                url,
                req,
                &[
                    ("Content-Type", "application/x-protobuf"),
                    ("Accept", "application/x-protobuf"),
                ],
            )
            .await?;
        let outer = parse_fields(&resp)?;
        let granted = first_bytes(&outer, 2).ok_or_else(|| SpotifyError::Status {
            status: 200,
            body: "clienttoken: no granted field".into(),
        })?;
        let fields = parse_fields(granted)?;
        let token = first_bytes(&fields, 1)
            .ok_or_else(|| SpotifyError::Status {
                status: 200,
                body: "clienttoken: no token field".into(),
            })
            .and_then(|b| {
                String::from_utf8(b.to_vec()).map_err(|_| SpotifyError::Status {
                    status: 200,
                    body: "clienttoken: token not utf8".into(),
                })
            })?;
        if token.is_empty() {
            return Err(SpotifyError::Status {
                status: 200,
                body: "clienttoken: empty token".into(),
            });
        }
        Ok(token)
    }

    /// Cached Client-Token lookup (valid for hours; refreshed on 401).
    pub async fn client_token_cached(&self) -> Result<String, SpotifyError> {
        if let Ok(guard) = shared_client_token().lock() {
            if let Some((token, at)) = guard.as_ref() {
                if at.elapsed() < Duration::from_secs(6 * 3600) {
                    return Ok(token.clone());
                }
            }
        }
        let token = self.fetch_client_token().await?;
        if let Ok(mut guard) = shared_client_token().lock() {
            *guard = Some((token.clone(), Instant::now()));
        }
        Ok(token)
    }

    fn invalidate_client_token(&self) {
        if let Ok(mut guard) = shared_client_token().lock() {
            *guard = None;
        }
    }

    pub(crate) async fn extended_metadata(&self, uris: &[impl AsRef<str>], kind: u64) -> Result<Vec<u8>, SpotifyError> {
        let mut query = Vec::new();
        field_varint(&mut query, 1, kind);
        let mut body = Vec::new();
        for uri in uris {
            let mut ent = Vec::new();
            field_string(&mut ent, 1, uri.as_ref());
            field_bytes(&mut ent, 2, &query);
            field_bytes(&mut body, 2, &ent);
        }
        self.api
            .post_bytes_with_headers(
                &format!("{SPCLIENT_BASE}{PATH_EXTENDED_METADATA_V0}"),
                body,
                &[
                    ("Content-Type", "application/protobuf"),
                    ("Accept", "application/protobuf"),
                    ("App-Platform", "Win32"),
                ],
            )
            .await
    }

    async fn alternative_tracks(&self, track_uri: &str) -> Result<Vec<String>, SpotifyError> {
        let raw = self.extended_metadata(&[track_uri], 10).await?;
        parse_alternatives(extension_value(&raw)?)
    }

    /// Fetch extended-metadata audio file entries (Ogg/FLAC/AAC formats), and how loud the song is.
    pub async fn audio_files_for_track(
        &self,
        track_uri: &str,
    ) -> Result<(Vec<AudioFileEntry>, Option<SongLoudness>), SpotifyError> {
        // Audio files = extension kind 5 (verified against live backend).
        let raw = self.extended_metadata(&[track_uri], 5).await?;
        let value_fields = parse_fields(extension_value(&raw)?)?;
        let loudness = SongLoudness::of_files(&value_fields);

        let mut out = Vec::new();
        for field in value_fields {
            if field.num != 1 || field.wire != 2 {
                continue;
            }
            let entry_fields = parse_fields(field.bytes)?;
            let audio_file = match first_bytes(&entry_fields, 1) {
                Some(b) => b,
                None => continue,
            };
            let af = parse_fields(audio_file)?;
            let file_id_bytes = match first_bytes(&af, 1) {
                Some(b) => b,
                None => continue,
            };
            let file_id: String = file_id_bytes.iter().map(|b| format!("{b:02x}")).collect();
            let format = first_varint(&af, 2).unwrap_or(0) as u32;
            let size_hint = first_varint(&entry_fields, 4).unwrap_or(0);
            out.push(AudioFileEntry {
                file_id,
                format,
                size_hint,
            });
        }
        if out.is_empty() {
            return Err(metadata_error("xmeta: no audio files found"));
        }
        Ok((out, loudness))
    }

    /// Fetches what the first track of a session would otherwise wait for.
    pub async fn warm_up(&self) {
        let _ = self.client_token_cached().await;
    }

    /// Spotify'ın şarkılarını bu uygulama çözmez; onları Spotify'ın kendi programı Soloist çalar.
    pub async fn fetch_decrypted_ogg(&self, _track_uri: &str) -> Result<(u32, Vec<u8>), SpotifyError> {
        Err(plays_elsewhere())
    }

    /// Keep a small shared fallback for callers without a writable disk cache.
    pub async fn fetch_decrypted_ogg_cached(
        &self,
        track_uri: &str,
        cache: Option<&AudioCache>,
    ) -> Result<(u32, Arc<Vec<u8>>), SpotifyError> {
        let quality = self.chosen_quality();
        let memory_key = format!("{}|{track_uri}", quality.cache_tag());
        if let Some((format, audio)) = self.memory_get(&memory_key) {
            return Ok((format, Arc::new(audio.to_vec().map_err(SpotifyError::Io)?)));
        }
        if let Some(cache) = cache {
            if let Some((format, data)) = cache.get(track_uri) {
                return Ok((format, Arc::new(data)));
            }
        }
        let (format, data) = self.fetch_decrypted_ogg(track_uri).await?;
        let data = Arc::new(data);
        if !cache.is_some_and(|c| c.put(track_uri, format, data.as_slice()).is_ok()) {
            let audio = GrowingAudio::in_memory();
            let _ = audio.push(data.as_slice());
            audio.finish();
            self.memory_put(&memory_key, format, &audio);
        }
        Ok((format, data))
    }

    /// Official track relinking. Returns the playable audio track URI when
    /// Spotify maps a track to another edition (e.g. explicit -> clean), or
    /// provides a separate video version alongside the audio track.
    pub async fn resolved_track_uri(&self, uri: &str) -> Option<String> {
        if !uri.starts_with("spotify:track:") {
            return None;
        }
        let url = format!(
            "{SPCLIENT_BASE}{PATH_TRACK_PLAYBACK_MEDIA}{}?manifestFileFormat=file_ids_mp3",
            encode_segment(uri)
        );
        let v = self.api.get_json(&url).await.ok()?;
        playback_audio_uri(&v, uri)
    }
}

pub fn plays_elsewhere() -> SpotifyError {
    SpotifyError::Io(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "Spotify songs are played by Soloist",
    ))
}

fn metadata_error(msg: &'static str) -> SpotifyError {
    SpotifyError::Status {
        status: 200,
        body: msg.into(),
    }
}

fn extension_value(raw: &[u8]) -> Result<&[u8], SpotifyError> {
    let mut value = raw;
    for (field, missing) in [
        (2, "xmeta: no outer field2"),
        (3, "xmeta: no extension field3"),
        (3, "xmeta: no extension payload"),
        (2, "xmeta: no value field2"),
    ] {
        value = first_bytes(&parse_fields(value)?, field).ok_or_else(|| metadata_error(missing))?;
    }
    Ok(value)
}

fn parse_alternatives(track: &[u8]) -> Result<Vec<String>, SpotifyError> {
    let mut out = Vec::new();
    for field in parse_fields(track)? {
        if field.num != 13 || field.wire != 2 {
            continue;
        }
        if let Some(uri) = first_bytes(&parse_fields(field.bytes)?, 1).and_then(track_uri_from_gid) {
            out.push(uri);
        }
    }
    Ok(out)
}

fn track_uri_from_gid(gid: &[u8]) -> Option<String> {
    const DIGITS: &[u8; 62] = b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut n = u128::from_be_bytes(gid.try_into().ok()?);
    let mut id = [0u8; 22];
    for c in id.iter_mut().rev() {
        *c = DIGITS[(n % 62) as usize];
        n /= 62;
    }
    Some(format!("spotify:track:{}", std::str::from_utf8(&id).ok()?))
}

/// Picks the audio track from a track-playback media response. Video versions
/// (music videos) sit next to the audio track with `track_type: "VIDEO"` and
/// must never be selected for playback; their audio can have extra intro/outro.
fn playback_audio_uri(v: &Value, uri: &str) -> Option<String> {
    let media = v.get("media")?.as_object()?;
    // A linked music video can have a longer intro/outro even when its
    // own item omits track_type. Check both the map key and resolved URI.
    let videos: std::collections::HashSet<_> = media.values()
        .filter_map(|entry| entry.get("video_version_uri")?.as_str())
        .collect();
    let mut audio = None;
    let mut fallback = None;
    for (key, entry) in media {
        let item = entry.get("item").unwrap_or(entry);
        let kind = item.get("track_type").and_then(Value::as_str).unwrap_or("");
        if kind == "VIDEO" {
            continue;
        }
        let resolved = item
            .pointer("/metadata/uri")
            .and_then(Value::as_str)
            .filter(|u| !u.is_empty())
            .unwrap_or(key.as_str());
        if videos.contains(key.as_str()) || videos.contains(resolved) {
            continue;
        }
        if kind == "AUDIO" {
            if resolved == uri {
                return None;
            }
            audio.get_or_insert(resolved);
        } else if fallback.is_none() || resolved == uri {
            fallback = Some(resolved);
        }
    }
    audio.or(fallback).filter(|r| *r != uri).map(str::to_string)
}

const COLLECTION: &str = "application/vnd.collection-v2.spotify.proto";
/// The set that "Exclude from your taste profile" writes to.
const IGNORED: &str = "ignoreinrecs";

/// The addresses on one page of a set, and what the next page is asked for with.
fn parse_collection(page: &[u8]) -> Result<(Vec<String>, String), SpotifyError> {
    let fields = parse_fields(page)?;
    let word = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let mut uris = Vec::new();
    for item in fields.iter().filter(|f| f.num == 1 && f.wire == 2) {
        let item = parse_fields(item.bytes)?;
        if first_varint(&item, 3) != Some(1) {
            uris.extend(first_bytes(&item, 1).map(word))
        }
    }
    Ok((uris, first_bytes(&fields, 2).map(word).unwrap_or_default()))
}
fn collection_change(me: &str, set: &str, uri: &str, at: u64, removed: bool, id: &str) -> Vec<u8> {
    let mut item = Vec::new();
    field_string(&mut item, 1, uri);
    field_varint(&mut item, 2, at);
    if removed {
        field_varint(&mut item, 3, 1)
    }
    let mut body = Vec::new();
    field_string(&mut body, 1, me);
    field_string(&mut body, 2, set);
    field_bytes(&mut body, 3, &item);
    field_string(&mut body, 4, id);
    body
}

fn parse_radio_playlist(v: &Value) -> Option<String> {
    v.pointer("/mediaItems/0/uri").and_then(Value::as_str).filter(|u| u.starts_with("spotify:playlist:")).map(str::to_owned)
}

/// Parses the JSON returned by `/context-resolve/v1/autoplay`.
pub fn parse_autoplay_context(raw: &[u8]) -> Result<AutoplayContext, SpotifyError> {
    let v: Value = serde_json::from_slice(raw)?;
    let uri = v
        .get("uri")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let title = v
        .pointer("/metadata/context_description")
        .and_then(Value::as_str)
        .or_else(|| {
            v.pointer("/metadata/context_long_description")
                .and_then(Value::as_str)
        })
        .unwrap_or("")
        .to_string();
    let mut tracks = Vec::new();
    if let Some(pages) = v.get("pages").and_then(Value::as_array) {
        for page in pages {
            let Some(items) = page.get("tracks").and_then(Value::as_array) else {
                continue;
            };
            for item in items {
                let Some(t) = item.get("uri").and_then(Value::as_str) else {
                    continue;
                };
                if t.starts_with("spotify:track:") && !tracks.iter().any(|u| u == t) {
                    tracks.push(t.to_string());
                }
            }
        }
    }
    if tracks.is_empty() {
        return Err(SpotifyError::Status {
            status: 200,
            body: "autoplay context returned no tracks".into(),
        });
    }
    Ok(AutoplayContext { uri, title, tracks })
}

fn blocking_url(me: &str, username: &str) -> String {
    format!("{SPCLIENT_BASE}/socialgraph/v4/{}/is-blocking/{}", encode_segment(me), encode_segment(username))
}
/// The state comes by its name or by its number.
fn hidden_state(answer: &Value) -> Option<bool> {
    match &answer["state"] {
        Value::String(s) if s == "VISIBLE_CAN_HIDE" => Some(false),
        Value::String(s) if s == "HIDDEN_CAN_UNHIDE" => Some(true),
        Value::Number(n) if n.as_u64() == Some(1) => Some(false),
        Value::Number(n) if n.as_u64() == Some(2) => Some(true),
        _ => None,
    }
}
fn encode_segment(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_can_be_done_with_a_listener() {
        assert_eq!(blocking_url("me", "a b/c"), format!("{SPCLIENT_BASE}/socialgraph/v4/me/is-blocking/{}", encode_segment("a b/c")));
        for (state, hidden) in [(json!("VISIBLE_CAN_HIDE"), Some(false)), (json!(2), Some(true)), (json!("NOT_ELIGIBLE"), None), (json!(3), None), (Value::Null, None)] {
            assert_eq!(hidden_state(&json!({ "state": state })), hidden);
        }
    }

    #[test]
    fn parses_autoplay_context_tracks_in_order() {
        let raw = br#"{
            "uri": "spotify:playlist:pl?prev_uris=t0&autoplay=true",
            "metadata": {"context_description": "Autoplay Mix"},
            "pages": [
                {"tracks": [
                    {"uri": "spotify:track:t1"},
                    {"uri": "spotify:episode:e1"},
                    {"uri": "spotify:track:t2"},
                    {"uri": "spotify:track:t1"}
                ]},
                {"tracks": [{"uri": "spotify:track:t3"}]}
            ]
        }"#;
        let ctx = parse_autoplay_context(raw).expect("autoplay");
        assert_eq!(ctx.uri, "spotify:playlist:pl?prev_uris=t0&autoplay=true");
        assert_eq!(ctx.title, "Autoplay Mix");
        assert_eq!(
            ctx.tracks,
            vec!["spotify:track:t1", "spotify:track:t2", "spotify:track:t3"]
        );
    }

    #[test]
    fn a_set_tells_what_is_in_it() {
        let item = |uri: &str, removed: bool| {
            let mut b = Vec::new();
            field_string(&mut b, 1, uri);
            if removed {
                field_varint(&mut b, 3, 1)
            }
            b
        };
        let mut page = Vec::new();
        field_bytes(&mut page, 1, &item("spotify:track:a", false));
        field_bytes(&mut page, 1, &item("spotify:track:b", true));
        field_string(&mut page, 2, "next");
        assert_eq!(parse_collection(&page).unwrap(), (vec!["spotify:track:a".to_owned()], "next".to_owned()));
        let change = collection_change("me", IGNORED, "spotify:track:a", 5, true, "x");
        let fields = parse_fields(&change).unwrap();
        assert_eq!(first_bytes(&fields, 2), Some(&b"ignoreinrecs"[..]));
        let item = parse_fields(first_bytes(&fields, 3).unwrap()).unwrap();
        assert_eq!((first_bytes(&item, 1), first_varint(&item, 2), first_varint(&item, 3)), (Some(&b"spotify:track:a"[..]), Some(5), Some(1)));
    }

    #[test]
    fn the_radio_of_an_artist_is_a_playlist() {
        assert_eq!(parse_radio_playlist(&json!({"total": 1, "mediaItems": [{"uri": "spotify:playlist:r1"}]})).as_deref(), Some("spotify:playlist:r1"));
        assert_eq!(parse_radio_playlist(&json!({"total": 0, "mediaItems": []})), None);
    }

    #[test]
    fn rejects_empty_autoplay_context() {
        let raw = br#"{"uri": "spotify:station:track:x", "pages": [{"tracks": []}]}"#;
        assert!(parse_autoplay_context(raw).is_err());
    }

    #[test]
    fn playback_media_prefers_audio_over_video_version() {
        let v = serde_json::json!({
            "media": {
                "spotify:track:video": {
                    "item": {
                        "track_type": "VIDEO",
                        "metadata": {"uri": "spotify:track:video"}
                    },
                    "video_version_uri": null
                },
                "spotify:track:audio": {
                    "item": {
                        "track_type": "AUDIO",
                        "metadata": {"uri": "spotify:track:audio"}
                    },
                    "video_version_uri": "spotify:track:video"
                }
            }
        });
        assert_eq!(playback_audio_uri(&v, "spotify:track:audio"), None);
        assert_eq!(
            playback_audio_uri(&v, "spotify:track:relinked"),
            Some("spotify:track:audio".into())
        );
        let video_only = serde_json::json!({
            "media": {
                "spotify:track:video": {
                    "item": {
                        "track_type": "VIDEO",
                        "metadata": {"uri": "spotify:track:video"}
                    }
                }
            }
        });
        assert_eq!(playback_audio_uri(&video_only, "spotify:track:video"), None);
    }

    #[test]
    fn playback_media_skips_untyped_video_by_key_or_metadata() {
        let v = serde_json::json!({
            "media": {
                "spotify:track:a": {"item": {"metadata": {"uri": "spotify:track:clip"}}},
                "spotify:track:b": {"item": {"metadata": {"uri": "spotify:track:a"}}},
                "spotify:track:song": {"video_version_uri": "spotify:track:a"}
            }
        });
        assert_eq!(
            playback_audio_uri(&v, "spotify:track:original").as_deref(),
            Some("spotify:track:song")
        );
    }

    #[test]
    fn playback_media_keeps_requested_audio_among_multiple_versions() {
        let v = serde_json::json!({
            "media": {
                "spotify:track:alternate": {"track_type": "AUDIO"},
                "spotify:track:song": {"track_type": "AUDIO"}
            }
        });
        assert_eq!(playback_audio_uri(&v, "spotify:track:song"), None);
        assert_eq!(playback_audio_uri(&v, "spotify:track:alternate"), None);
    }

    #[test]
    fn reads_alternative_releases_from_track_metadata() {
        let gid = |id: &str| {
            let digits = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
            id.chars()
                .fold(0u128, |n, c| n * 62 + digits.find(c).unwrap() as u128)
                .to_be_bytes()
        };
        let mut alternative = Vec::new();
        field_bytes(&mut alternative, 1, &gid("4UgQtwlW2Kd6fyv3y6DQ3e"));
        let mut invalid = Vec::new();
        field_bytes(&mut invalid, 1, &[1, 2, 3]);
        let mut track = Vec::new();
        field_bytes(&mut track, 1, &gid("2LtCEKs68u3RpNh4wybCF8"));
        field_string(&mut track, 2, "Hotel");
        field_bytes(&mut track, 13, &invalid);
        field_bytes(&mut track, 13, &alternative);
        assert_eq!(
            parse_alternatives(&track).unwrap(),
            vec!["spotify:track:4UgQtwlW2Kd6fyv3y6DQ3e"]
        );
        assert_eq!(track_uri_from_gid(&[0; 16]).unwrap(), format!("spotify:track:{}", "0".repeat(22)));
    }

    #[test]
    fn quality_format_ranks() {
        assert_eq!(AudioQuality::Auto.rank(22), None);
        assert_eq!(AudioQuality::Auto.rank(2), Some(0));
        assert_eq!(AudioQuality::Auto.rank(0), Some(2));
        assert_eq!(AudioQuality::Lossless.rank(16), Some(1));
        assert_eq!(AudioQuality::Lossless.rank(2), Some(2));
        assert_eq!(AudioQuality::Lossless.rank(0), Some(4));
        assert_eq!(AudioQuality::VeryHigh.rank(2), Some(0));
        assert_eq!(AudioQuality::VeryHigh.rank(16), None);
        assert_eq!(AudioQuality::High.rank(1), Some(0));
        assert_eq!(AudioQuality::High.rank(0), Some(1));
        assert_eq!(AudioQuality::Normal.rank(0), Some(0));
        assert_eq!(AudioQuality::Low.rank(0), Some(0));
        assert_eq!(AudioQuality::from_index(0), AudioQuality::Auto);
        assert_eq!(AudioQuality::from_index(4), AudioQuality::VeryHigh);
        assert_eq!(AudioQuality::from_index(5), AudioQuality::Lossless);
        assert_eq!(AudioQuality::High.cache_tag(), "high");
    }

    #[test]
    fn every_quality_survives_being_selected() {
        for quality in AudioQuality::ALL {
            set_audio_quality(quality);
            assert_eq!(audio_quality(), quality);
        }
        set_audio_quality(AudioQuality::Auto);
    }

    #[test]
    fn remembered_audio_is_kept_per_quality() {
        let sp = SpClient::new(ApiClient::new(""));
        let audio = GrowingAudio::in_memory();
        audio.push(&vec![9u8; 256]).unwrap();
        audio.finish();
        let key = |q: AudioQuality| format!("{}|spotify:track:remembered", q.cache_tag());
        sp.memory_put(&key(AudioQuality::Low), 0, &audio);
        assert!(sp.memory_get(&key(AudioQuality::Lossless)).is_none());
        assert!(sp.memory_get(&key(AudioQuality::Low)).is_some());
    }

    #[tokio::test]
    async fn pinned_download_is_read_without_network_or_auth() {
        let dir = std::env::temp_dir().join(format!(
            "rustify-spclient-pin-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = AudioCache::new(&dir, 1024);
        let uri = "spotify:track:pinned-offline";
        let data = vec![6u8; 256];
        cache.put_pinned(uri, 2, &data).unwrap();
        let sp = SpClient::new(ApiClient::new(""));
        let (format, out) = sp
            .fetch_decrypted_ogg_cached(uri, Some(&cache))
            .await
            .expect("pinned audio");
        assert_eq!(format, 2);
        assert_eq!(&*out, &data);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
