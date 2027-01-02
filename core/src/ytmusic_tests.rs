//! Tests for the direct YouTube Music request builders and parsers.

mod tests {
use crate::innertube::*;
use crate::ytmusic::*;
use serde_json::Value;

    #[test]
    fn parses_music_search_songs_only() {
        let json = r#"{
            "contents": {"sectionListRenderer": {"contents": [{"musicShelfRenderer": {
                "contents": [
                    {"musicResponsiveListItemRenderer": {
                        "flexColumns": [
                            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                                {"text": "Blinding Lights", "navigationEndpoint": {"watchEndpoint": {"videoId": "J7p4bzqLvCw"}}}
                            ]}}},
                            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                                {"text": "The Weeknd"}, {"text": " \u2022 "}, {"text": "Blinding Lights"}, {"text": " \u2022 "}, {"text": "3:22"}
                            ]}}}
                        ]
                    }},
                    {"musicResponsiveListItemRenderer": {
                        "flexColumns": [
                            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                                {"text": "Take My Breath (Extended Version)", "navigationEndpoint": {"watchEndpoint": {"videoId": "gEW65UUwuow"}}}
                            ]}}},
                            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                                {"text": "The Weeknd"}, {"text": " \u2022 "}, {"text": "Take My Breath"}, {"text": " \u2022 "}, {"text": "5:52"}
                            ]}}}
                        ]
                    }},
                    {"musicResponsiveListItemRenderer": {
                        "flexColumns": [
                            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                                {"text": "The Weeknd 1 Hour Mix"}
                            ]}}},
                            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                                {"text": "Some Channel"}, {"text": " \u2022 "}, {"text": "1:02:10"}
                            ]}}}
                        ]
                    }},
                    {"musicResponsiveListItemRenderer": {
                        "flexColumns": [
                            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                                {"text": "No Video Id Song"}
                            ]}}},
                            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                                {"text": "Someone"}, {"text": " \u2022 "}, {"text": "2:00"}
                            ]}}}
                        ]
                    }},
                    {"musicResponsiveListItemRenderer": {
                        "overlay": {"musicItemThumbnailOverlayRenderer": {"content": {"musicPlayButtonRenderer": {
                            "playNavigationEndpoint": {"watchEndpoint": {"videoId": "VcNFJE6k2_Q"}}
                        }}}},
                        "flexColumns": [
                            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Take My Breath (Single Version)"}]}}},
                            {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [
                                {"text": "The Weeknd"}, {"text": " \u2022 "}, {"text": "3:41"}
                            ]}}}
                        ]
                    }}
                ]
            }}]}}
        }"#;
        let list = parse_music_search_json(json).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].id, "yt:J7p4bzqLvCw");
        assert_eq!(list[0].title, "Blinding Lights");
        assert_eq!(list[0].artist, "The Weeknd");
        assert_eq!(list[0].duration_ms, 202_000);
        assert_eq!(list[1].duration_ms, 352_000);
        assert_eq!(list[2].video_id, "VcNFJE6k2_Q");
        assert_eq!(list[2].duration_ms, 221_000);
        assert!(parse_music_search_json("{}").is_err());
        assert!(parse_music_search_json("not json").is_err());
        assert_eq!(parse_clock_ms("3:22"), Some(202_000));
        assert_eq!(parse_clock_ms("1:02:10"), Some(3_730_000));
        assert_eq!(parse_clock_ms("no"), None);
    }

    #[test]
    fn parses_player_json_and_picks_aac_audio() {
        let json = r#"{
            "playabilityStatus": {"status": "OK"},
            "videoDetails": {"lengthSeconds": "213"},
            "streamingData": {"adaptiveFormats": [
                {"itag": 251, "mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 136544, "url": "https://example.test/opus", "contentLength": "3433755", "approxDurationMs": "213061"},
                {"itag": 140, "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 130677, "url": "https://example.test/aac", "contentLength": "3449447", "approxDurationMs": "213089"},
                {"itag": 137, "mimeType": "video/mp4; codecs=\"avc1.640028\"", "bitrate": 4000000, "url": "https://example.test/video"},
                {"itag": 141, "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 300000, "signatureCipher": "s=abc&url=https%3A%2F%2Fexample.test%2Fcipher"}
            ]}
        }"#;
        let audio = parse_player_json(json).unwrap();
        assert_eq!(audio.url, "https://example.test/aac");
        assert_eq!(audio.mime, "audio/mp4; codecs=\"mp4a.40.2\"");
        assert_eq!(audio.bitrate, 130_677);
        assert_eq!(audio.content_length, 3_449_447);
        assert_eq!(audio.duration_ms, 213_089);

        // Opus only: use it.
        let opus_only = r#"{"playabilityStatus":{"status":"OK"},"streamingData":{"adaptiveFormats":[
            {"itag":251,"mimeType":"audio/webm; codecs=\"opus\"","bitrate":136544,"url":"https://example.test/opus"}
        ]}}"#;
        let audio = parse_player_json(opus_only).unwrap();
        assert_eq!(audio.url, "https://example.test/opus");
        assert_eq!(audio.duration_ms, 0);
    }

    #[test]
    fn reports_player_errors_plainly() {
        let blocked = r#"{"playabilityStatus":{"status":"LOGIN_REQUIRED","reason":"Sign in to confirm you're not a bot"}}"#;
        let err = parse_player_json(blocked).unwrap_err();
        assert_eq!(err, "Sign in to confirm you're not a bot");

        let empty = r#"{"playabilityStatus":{"status":"OK"},"streamingData":{"adaptiveFormats":[]}}"#;
        assert_eq!(
            parse_player_json(empty).unwrap_err(),
            "YouTube did not return audio for this track."
        );
        assert!(parse_player_json("not json").is_err());
    }

    #[test]
    fn builds_search_and_player_bodies() {
        let search: Value = serde_json::from_str(&search_body("the weeknd")).unwrap();
        assert_eq!(search["query"], "the weeknd");
        assert_eq!(search["params"], YT_SONGS_FILTER);
        assert_eq!(search["context"]["client"]["clientName"], "WEB_REMIX");

        assert!(PLAYER_CLIENTS.len() >= 8);
        let keys: Vec<&str> = PLAYER_CLIENTS.iter().map(|c| c.key).collect();
        assert_eq!(keys[0], "visionos");
        assert!(keys.contains(&"ios"));
        assert!(keys.contains(&"web_embedded"));

        let cpn = generate_cpn();
        assert_eq!(cpn.len(), 16);
        assert!(cpn
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        assert_ne!(generate_cpn(), generate_cpn());

        for client in PLAYER_CLIENTS {
            assert!(!client.number.is_empty());
            assert!(!client.client_version.is_empty());
            let visitor: Value = serde_json::from_str(&client.visitor_body()).unwrap();
            assert_eq!(
                visitor["context"]["client"]["clientName"],
                client.client_name
            );
            assert_eq!(
                visitor["context"]["client"]["clientVersion"],
                client.client_version
            );
            let body: Value =
                serde_json::from_str(&client.player_body("dQw4w9WgXcQ", Some("visitor-1"), &cpn))
                    .unwrap();
            assert_eq!(body["videoId"], "dQw4w9WgXcQ");
            assert_eq!(body["cpn"], cpn);
            assert_eq!(
                body["context"]["client"]["clientVersion"],
                client.client_version
            );
            assert_eq!(body["context"]["client"]["visitorData"], "visitor-1");
            assert!(body["context"]["client"]["clientName"].is_string());
            if let Some(embed) = client.embed_url {
                assert_eq!(body["context"]["thirdParty"]["embedUrl"], embed);
            }
            let url = client.player_url("abc", 1700000000000);
            if client.googleapis {
                assert!(url.starts_with("https://youtubei.googleapis.com/youtubei/v1/player?"));
                assert!(url.contains("&id=abc"));
                assert!(client.visitor_url().starts_with("https://youtubei.googleapis.com/"));
            } else {
                assert!(url.starts_with("https://www.youtube.com/youtubei/v1/player?"));
                assert!(client.visitor_url().starts_with("https://www.youtube.com/"));
            }
        }
        let plain: Value = serde_json::from_str(&PLAYER_CLIENTS[0].player_body("abc", None, &cpn))
            .unwrap();
        assert!(plain["context"]["client"].get("visitorData").is_none());
        let visionos: Value = serde_json::from_str(&PLAYER_CLIENTS[0].player_body("abc", Some("v"), &cpn)).unwrap();
        assert_eq!(visionos["context"]["client"]["clientScreen"], "WATCH");
        assert_eq!(visionos["context"]["client"]["osName"], "visionOS");
        assert_eq!(visionos["context"]["client"]["deviceModel"], "RealityDevice17,1");
    }
}
