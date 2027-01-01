//! InnerTube client definitions and request body builders for direct YouTube
//! Music search and audio streaming. Pure logic only: no network, no process spawn.

use serde_json::{json, Value};

/// YouTube Music search endpoint (WEB_REMIX client).
pub const YT_MUSIC_SEARCH_API: &str =
    "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
/// YouTube player endpoint. Some clients return plain audio URLs without JS.
pub const YT_PLAYER_API: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
/// Filter parameter for "Songs" only in a YouTube Music search.
pub const YT_SONGS_FILTER: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D";
/// Browser user agent for the YouTube Music web client.
pub const WEB_REMIX_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
/// Longest item that still counts as a song (not a mix or an album upload).
pub const MAX_SONG_MS: u64 = 20 * 60 * 1000;

const ANDROID_VR_UA: &str = "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12; en_US; Quest 3 Build/SQ3A.220605.009.A1) gzip";
const VISIONOS_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
const IOS_PRODUCER_UA: &str =
    "com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";
const IOS_UA: &str =
    "com.google.ios.youtube/21.26.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";

/// A YouTube player client that can return direct audio URLs without a JS runtime.
#[derive(Clone, Copy, Debug)]
pub struct PlayerClient {
    pub key: &'static str,
    /// Value for the `X-YouTube-Client-Name` header.
    pub number: &'static str,
    pub client_version: &'static str,
    pub user_agent: &'static str,
}

/// Direct audio clients in the order LiteTune tries them.
///
/// VISIONOS is first: the cloud test got plain audio URLs from it, and its
/// googlevideo URLs accepted Range requests at every offset (needed for seek).
/// IOS_PRODUCER is second: plain AAC URLs that also accepted Range requests.
/// ANDROID_VR is third: it gives plain audio URLs too, but from some networks
/// googlevideo redirects or refuses Range requests at later offsets on its
/// URLs, so it is a fallback. IOS is last because its URLs often need a JS
/// decipher step and are skipped unless they come with a plain URL.
pub const PLAYER_CLIENTS: &[PlayerClient] = &[
    PlayerClient {
        key: "visionos",
        number: "101",
        client_version: "1.02",
        user_agent: VISIONOS_UA,
    },
    PlayerClient {
        key: "ios_producer",
        number: "92",
        client_version: "0.147.945",
        user_agent: IOS_PRODUCER_UA,
    },
    PlayerClient {
        key: "android_vr",
        number: "28",
        client_version: "1.65.10",
        user_agent: ANDROID_VR_UA,
    },
    PlayerClient {
        key: "ios",
        number: "5",
        client_version: "21.26.4",
        user_agent: IOS_UA,
    },
];

fn client_json(key: &str, visitor_data: Option<&str>) -> Value {
    let mut client = match key {
        "android_vr" => json!({
            "clientName": "ANDROID_VR",
            "clientVersion": "1.65.10",
            "deviceMake": "Oculus",
            "deviceModel": "Quest 3",
            "androidSdkVersion": 32,
            "userAgent": ANDROID_VR_UA,
            "osName": "Android",
            "osVersion": "12L",
            "hl": "en",
            "gl": "US"
        }),
        "visionos" => json!({
            "clientName": "VISIONOS",
            "clientVersion": "1.02",
            "deviceMake": "Apple",
            "deviceModel": "RealityDevice17,1",
            "userAgent": VISIONOS_UA,
            "osName": "visionOS",
            "osVersion": "26.5.23O471",
            "hl": "en",
            "gl": "US"
        }),
        "ios_producer" => json!({
            "clientName": "IOS_PRODUCER",
            "clientVersion": "0.147.945",
            "deviceMake": "Apple",
            "deviceModel": "iPhone16,2",
            "userAgent": IOS_PRODUCER_UA,
            "osName": "iPhone",
            "osVersion": "18.3.2.22D82",
            "hl": "en",
            "gl": "US"
        }),
        _ => json!({
            "clientName": "IOS",
            "clientVersion": "21.26.4",
            "deviceMake": "Apple",
            "deviceModel": "iPhone16,2",
            "userAgent": IOS_UA,
            "osName": "iPhone",
            "osVersion": "18.3.2.22D82",
            "hl": "en",
            "gl": "US"
        }),
    };
    if let Some(v) = visitor_data.filter(|v| !v.trim().is_empty()) {
        client["visitorData"] = Value::String(v.to_string());
    }
    client
}

impl PlayerClient {
    /// JSON body for a `/youtubei/v1/player` request.
    pub fn player_body(&self, video_id: &str, visitor_data: Option<&str>) -> String {
        json!({
            "context": { "client": client_json(self.key, visitor_data) },
            "videoId": video_id,
            "contentCheckOk": true,
            "racyCheckOk": true
        })
        .to_string()
    }
}

/// JSON body for a YouTube Music song search.
pub fn search_body(query: &str) -> String {
    json!({
        "context": { "client": {
            "clientName": "WEB_REMIX",
            "clientVersion": "1.20250101.01.00",
            "hl": "en",
            "gl": "US"
        } },
        "query": query,
        "params": YT_SONGS_FILTER
    })
    .to_string()
}
