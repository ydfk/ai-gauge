use std::time::Duration;

use super::{NotificationChannel, NotificationConfig};

pub struct SynologyChatChannel;

impl NotificationChannel for SynologyChatChannel {
    fn send(&self, config: &NotificationConfig, text: &str) -> Result<(), &'static str> {
        let (url, user_id) = validate_destination(config)?;
        let network = "通知发送失败，请检查网络与 ChatBot 地址";
        let rejected = "ChatBot 未确认发送成功，请检查 Token 和用户 ID";
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| network)?;
        let payload = serde_json::json!({ "text": text, "user_ids": [user_id] }).to_string();
        // 不回传原始网络错误，避免错误信息带出含 Token 的 URL。
        let response = client
            .post(url)
            .form(&[("payload", payload)])
            .send()
            .map_err(|_| network)?;
        if !response.status().is_success() {
            return Err(rejected);
        }
        let result: serde_json::Value = response.json().map_err(|_| rejected)?;
        if result.get("success").and_then(|v| v.as_bool()) != Some(true) {
            return Err(rejected);
        }
        Ok(())
    }
}

pub fn validate_destination(
    config: &NotificationConfig,
) -> Result<(reqwest::Url, i64), &'static str> {
    let invalid = "请填写完整的 ChatBot HTTP(S) 地址和有效的数字用户 ID";
    let url = reqwest::Url::parse(config.bot_url.trim()).map_err(|_| invalid)?;
    let has_param = |key: &str, value: &str| url.query_pairs().any(|(k, v)| k == key && v == value);
    if !["http", "https"].contains(&url.scheme())
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || !has_param("api", "SYNO.Chat.External")
        || !has_param("method", "chatbot")
        || !url
            .query_pairs()
            .any(|(k, v)| k == "token" && !v.is_empty())
    {
        return Err(invalid);
    }
    let user_id = config.user_id.trim().parse::<i64>().map_err(|_| invalid)?;
    if user_id <= 0 {
        return Err(invalid);
    }
    Ok((url, user_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enabled() -> NotificationConfig {
        NotificationConfig {
            enabled: true,
            ..Default::default()
        }
    }

    #[test]
    fn bot_response_and_form_encoding() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            thread,
        };
        for (status, body, success) in [
            (200, r#"{"success":true}"#, true),
            (200, r#"{"success":false}"#, false),
            (500, r#"{"success":true}"#, false),
            (200, "bad-json", false),
            (302, r#"{"success":true}"#, false),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let server = thread::spawn(move || {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut request = Vec::new();
                let mut chunk = [0; 4096];
                loop {
                    let count = socket.read(&mut chunk).unwrap();
                    assert!(count > 0);
                    request.extend_from_slice(&chunk[..count]);
                    if let Some(header_end) = request.windows(4).position(|v| v == b"\r\n\r\n") {
                        let headers = String::from_utf8_lossy(&request[..header_end]);
                        let length: usize = headers
                            .lines()
                            .find_map(|line| {
                                let (name, value) = line.split_once(':')?;
                                name.eq_ignore_ascii_case("content-length")
                                    .then(|| value.trim().parse().unwrap())
                            })
                            .unwrap();
                        if request.len() >= header_end + 4 + length {
                            let form: Vec<_> = reqwest::Url::parse(&format!(
                                "http://local/?{}",
                                String::from_utf8_lossy(&request[header_end + 4..])
                            ))
                            .unwrap()
                            .query_pairs()
                            .map(|(k, v)| (k.into_owned(), v.into_owned()))
                            .collect();
                            let payload: serde_json::Value =
                                serde_json::from_str(&form[0].1).unwrap();
                            assert_eq!(form[0].0, "payload");
                            assert_eq!(payload["user_ids"], serde_json::json!([5]));
                            assert_eq!(payload["text"], "✅ 5h 恢复 & + 100%");
                            break;
                        }
                    }
                }
                write!(socket, "HTTP/1.1 {status} Result\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            });
            let config = NotificationConfig {
                bot_url: format!("http://{address}/webapi/entry.cgi?api=SYNO.Chat.External&method=chatbot&version=2&token=%22a%2Bb%22"),
                user_id: "5".into(),
                ..enabled()
            };
            let result = SynologyChatChannel.send(&config, "✅ 5h 恢复 & + 100%");
            assert_eq!(result.is_ok(), success);
            if let Err(message) = result {
                assert!(!message.contains(&config.bot_url));
            }
            server.join().unwrap();
        }
    }

    #[test]
    fn validates_destination_parameters() {
        let mut config = enabled();
        config.bot_url = "file:///tmp/test".into();
        config.user_id = "5".into();
        assert!(validate_destination(&config).is_err());

        config.bot_url =
            "http://localhost/?api=SYNO.Chat.External&method=chatbot&token=secret".into();
        for user in ["name", "0", "-1", "", "5,6"] {
            config.user_id = user.into();
            assert!(validate_destination(&config).is_err());
        }
    }
}
