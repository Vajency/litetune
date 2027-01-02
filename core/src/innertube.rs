//! InnerTube client definitions and request body builders for direct YouTube
//! Music search and audio streaming. Pure logic only: no network, no process spawn.

use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// YouTube Music search endpoint (WEB_REMIX client).
pub const YT_MUSIC_SEARCH_API: &str =
    "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
/// Filter parameter for "Songs" only in a YouTube Music search.
pub const YT_SONGS_FILTER: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D";
/// Browser user agent for the YouTube Music web client.
pub const WEB_REMIX_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
/// Longest item that still counts as a song (not a mix or an album upload).
pub const MAX_SONG_MS: u64 = 20 * 60 * 1000;
/// Header some mobile clients need. Without it YouTube can answer HTTP 400.
pub const API_FORMAT_VERSION: &str = "2";

/// A YouTube player client. LiteTune asks all of them at the same time and
/// keeps the first one that returns a plain audio URL.
#[derive(Clone, Copy, Debug)]
pub struct PlayerClient {
    /// Short name used in the error details.
    pub key: &'static str,
    /// `clientName` in the request body.
    pub client_name: &'static str,
    /// `X-YouTube-Client-Name` header value.
    pub number: &'static str,
    pub client_version: &'static str,
    pub user_agent: &'static str,
    /// Use `youtubei.googleapis.com` (true) or `www.youtube.com` (false).
    pub googleapis: bool,
    pub client_screen: Option<&'static str>,
    pub platform: Option<&'static str>,
    pub device_make: Option<&'static str>,
    pub device_model: Option<&'static str>,
    pub os_name: Option<&'static str>,
    pub os_version: Option<&'static str>,
    pub android_sdk: Option<u32>,
    /// `thirdParty.embedUrl` for embedded players.
    pub embed_url: Option<&'static str>,
    /// Top-level `params` value sent in the player request body. Some clients
    /// need `2AMB` to return stream URLs that play past the first minute.
    pub player_params: Option<&'static str>,
}

const VISIONOS_UA: &str = "com.google.visionos.youtube/1.04(RealityDevice17,1; U; CPU visionOS 26_6_0 like Mac OS X; en_US)";
const VISIONOS_SAFARI_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
const IOS_UA: &str =
    "com.google.ios.youtube/21.26.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";
const ANDROID_VR_UA: &str = "com.google.android.apps.youtube.vr.oculus/1.64.34 (Linux; U; Android 12; en_US; Quest 3; Build/SQ3A.220605.009.A1; Cronet/107.0.5284.2)";
const ANDROID_UA: &str = "com.google.android.youtube/21.26.36 (Linux; U; Android 15; en_US) gzip";
const CHROME_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
const SAFARI_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Safari/605.1.15";
const MWEB_UA: &str = "Mozilla/5.0 (iPad; CPU OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1";
const TV_SIMPLY_UA: &str = "Mozilla/5.0 (PlayStation; PlayStation 4/12.00) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/13.0 Safari/605.1.15";

/// Clients LiteTune races in parallel. VISIONOS first (the client NewPipe uses
/// for anonymous audio without JavaScript). The rest are fallbacks
/// for the case where one client gets a sign-in check and another does not.
/// Order here is also the order of the error details.
pub const PLAYER_CLIENTS: &[PlayerClient] = &[
    PlayerClient {
        key: "visionos",
        client_name: "VISIONOS",
        number: "101",
        client_version: "1.04",
        user_agent: VISIONOS_UA,
        googleapis: true,
        client_screen: Some("WATCH"),
        platform: Some("MOBILE"),
        device_make: Some("Apple"),
        device_model: Some("RealityDevice17,1"),
        os_name: Some("visionOS"),
        os_version: Some("26.6.0.23O770"),
        android_sdk: None,
        embed_url: None,
        player_params: None,
    },
    PlayerClient {
        key: "visionos_safari",
        client_name: "VISIONOS",
        number: "101",
        client_version: "1.02",
        user_agent: VISIONOS_SAFARI_UA,
        googleapis: true,
        client_screen: Some("WATCH"),
        platform: Some("MOBILE"),
        device_make: Some("Apple"),
        device_model: Some("RealityDevice17,1"),
        os_name: Some("visionOS"),
        os_version: Some("26.5.23O471"),
        android_sdk: None,
        embed_url: None,
        player_params: None,
    },
    PlayerClient {
        key: "ios",
        client_name: "IOS",
        number: "5",
        client_version: "21.26.4",
        user_agent: IOS_UA,
        googleapis: false,
        client_screen: None,
        platform: None,
        device_make: Some("Apple"),
        device_model: Some("iPhone16,2"),
        os_name: Some("iPhone"),
        os_version: Some("18.3.2.22D82"),
        android_sdk: None,
        embed_url: None,
        player_params: Some("2AMB"),
    },
    PlayerClient {
        key: "web_embedded",
        client_name: "WEB_EMBEDDED_PLAYER",
        number: "56",
        client_version: "2.20261222.00.00",
        user_agent: CHROME_UA,
        googleapis: false,
        client_screen: None,
        platform: Some("DESKTOP"),
        device_make: None,
        device_model: None,
        os_name: None,
        os_version: None,
        android_sdk: None,
        embed_url: Some("https://www.youtube.com/"),
        player_params: None,
    },
    PlayerClient {
        key: "tv_simply",
        client_name: "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
        number: "75",
        client_version: "1.0",
        user_agent: TV_SIMPLY_UA,
        googleapis: false,
        client_screen: None,
        platform: None,
        device_make: None,
        device_model: None,
        os_name: None,
        os_version: None,
        android_sdk: None,
        embed_url: None,
        player_params: None,
    },
    PlayerClient {
        key: "mweb",
        client_name: "MWEB",
        number: "2",
        client_version: "2.20261222.00.00",
        user_agent: MWEB_UA,
        googleapis: false,
        client_screen: Some("WATCH"),
        platform: None,
        device_make: None,
        device_model: None,
        os_name: None,
        os_version: None,
        android_sdk: None,
        embed_url: None,
        player_params: None,
    },
    PlayerClient {
        key: "android",
        client_name: "ANDROID",
        number: "3",
        client_version: "21.26.36",
        user_agent: ANDROID_UA,
        googleapis: false,
        client_screen: None,
        platform: None,
        device_make: None,
        device_model: None,
        os_name: Some("Android"),
        os_version: Some("15"),
        android_sdk: Some(35),
        embed_url: None,
        player_params: Some("2AMB"),
    },
    PlayerClient {
        key: "web_safari",
        client_name: "WEB",
        number: "1",
        client_version: "2.20261222.00.00",
        user_agent: SAFARI_UA,
        googleapis: false,
        client_screen: Some("WATCH"),
        platform: Some("DESKTOP"),
        device_make: None,
        device_model: None,
        os_name: None,
        os_version: None,
        android_sdk: None,
        embed_url: None,
        player_params: None,
    },
];

fn client_json(client: &PlayerClient, visitor_data: Option<&str>) -> Value {
    let mut map = serde_json::Map::new();
    map.insert("clientName".into(), json!(client.client_name));
    map.insert("clientVersion".into(), json!(client.client_version));
    if let Some(v) = client.client_screen {
        map.insert("clientScreen".into(), json!(v));
    }
    if let Some(v) = client.platform {
        map.insert("platform".into(), json!(v));
    }
    if let Some(v) = visitor_data.filter(|v| !v.trim().is_empty()) {
        map.insert("visitorData".into(), json!(v));
    }
    if let Some(v) = client.device_make {
        map.insert("deviceMake".into(), json!(v));
    }
    if let Some(v) = client.device_model {
        map.insert("deviceModel".into(), json!(v));
    }
    if let Some(v) = client.os_name {
        map.insert("osName".into(), json!(v));
    }
    if let Some(v) = client.os_version {
        map.insert("osVersion".into(), json!(v));
    }
    if let Some(v) = client.android_sdk {
        map.insert("androidSdkVersion".into(), json!(v));
    }
    map.insert("hl".into(), json!("en"));
    map.insert("gl".into(), json!("US"));
    map.insert("utcOffsetMinutes".into(), json!(0));
    Value::Object(map)
}

impl PlayerClient {
    /// Request body for the visitor id call. YouTube wants a real visitor id
    /// before it gives a player answer.
    pub fn visitor_body(&self) -> String {
        json!({
            "context": { "client": client_json(self, None) },
            "request": { "internalExperimentFlags": [], "useSsl": true }
        })
        .to_string()
    }

    /// JSON body for a `/youtubei/v1/player` request.
    pub fn player_body(&self, video_id: &str, visitor_data: Option<&str>, cpn: &str) -> String {
        let mut context = serde_json::Map::new();
        context.insert("client".into(), client_json(self, visitor_data));
        if let Some(url) = self.embed_url {
            context.insert("thirdParty".into(), json!({ "embedUrl": url }));
        }
        let mut body = json!({
            "context": Value::Object(context),
            "videoId": video_id,
            "contentCheckOk": true,
            "racyCheckOk": true,
            "cpn": cpn,
            "playbackContext": { "contentPlaybackContext": { "html5Preplay": false } }
        });
        if let Some(params) = self.player_params {
            body["params"] = json!(params);
        }
        body.to_string()
    }

    /// Full player endpoint URL. VISIONOS also sends `t` and `id` in the query.
    pub fn player_url(&self, video_id: &str, now_ms: u64) -> String {
        if self.googleapis {
            format!(
                "https://youtubei.googleapis.com/youtubei/v1/player?prettyPrint=false&t={now_ms}&id={video_id}"
            )
        } else {
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false".to_string()
        }
    }

    /// Full visitor id endpoint URL.
    pub fn visitor_url(&self) -> &'static str {
        if self.googleapis {
            "https://youtubei.googleapis.com/youtubei/v1/visitor_id?prettyPrint=false"
        } else {
            "https://www.youtube.com/youtubei/v1/visitor_id?prettyPrint=false"
        }
    }
}

/// Make a random 16 character `cpn` (content playback nonce), like the
/// official clients send.
pub fn generate_cpn() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut x = now ^ COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed).rotate_left(17);
    let mut out = String::with_capacity(16);
    for _ in 0..16 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.push(ALPHABET[(x % 64) as usize] as char);
    }
    out
}

/// JSON body for a YouTube Music song search.
pub fn search_body(query: &str) -> String {
    json!({
        "context": { "client": {
            "clientName": "WEB_REMIX",
            "clientVersion": "1.20261222.00.00",
            "clientScreen": "WATCH",
            "hl": "en",
            "gl": "US"
        } },
        "query": query,
        "params": YT_SONGS_FILTER
    })
    .to_string()
}
