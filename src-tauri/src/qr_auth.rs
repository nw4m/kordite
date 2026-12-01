// Discord Remote Auth (QR Login) implementation
// Protocol: wss://remote-auth-gateway.discord.gg/?v=2
// Flow: connect → hello → init(pubkey) → nonce_proof → pending_remote_init(fingerprint)
//       → [user scans QR] → pending_ticket(encrypted_user) → pending_login(ticket) → get token

use anyhow::{anyhow, Result};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use futures_util::{SinkExt, StreamExt};
use rsa::{RsaPrivateKey, RsaPublicKey, pkcs8::EncodePublicKey, Pkcs1v15Encrypt};
use rsa::pkcs8::der::pem::LineEnding;
use serde_json::{json, Value};
use tokio::sync::mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message};

const GW: &str = "wss://remote-auth-gateway.discord.gg/?v=2";

#[derive(Debug)]
pub enum QrEvent {
    /// QR code URL ready - display this as a QR code
    QrUrl(String),
    /// User scanned, show their username while they confirm on phone  
    UserScanned { username: String, avatar: String },
    /// Login complete - got the token
    Token(String),
    /// Error or cancelled
    Error(String),
}

pub async fn start_qr_auth(tx: mpsc::Sender<QrEvent>) -> Result<()> {
    // generate RSA 2048 key pair
    let mut rng = rand::thread_rng();
    let private_key = RsaPrivateKey::new(&mut rng, 2048)?;
    let public_key = RsaPublicKey::from(&private_key);

    // export public key as PEM, strip headers, join lines
    let pem = public_key.to_public_key_pem(LineEnding::LF)?;
    let pub_key_b64: String = pem
        .lines()
        .filter(|l| !l.starts_with("-----"))
        .collect::<Vec<_>>()
        .join("");

    // connect to remote auth gateway
    let (mut ws, _) = connect_async(GW).await
        .map_err(|e| anyhow!("WebSocket connect failed: {e}"))?;

    let mut heartbeat_interval: u64 = 30000;

    loop {
        tokio::select! {
            msg = ws.next() => {
                let msg = match msg {
                    Some(Ok(m)) => m,
                    Some(Err(e)) => { tx.send(QrEvent::Error(e.to_string())).await.ok(); break; }
                    None => { tx.send(QrEvent::Error("connection closed".into())).await.ok(); break; }
                };

                let text = match msg {
                    Message::Text(t) => t.to_string(),
                    Message::Close(_) => { tx.send(QrEvent::Error("server closed connection".into())).await.ok(); break; }
                    _ => continue,
                };

                let v: Value = serde_json::from_str(&text)?;
                let op = v["op"].as_str().unwrap_or("");

                match op {
                    "hello" => {
                        heartbeat_interval = v["heartbeat_interval"].as_u64().unwrap_or(30000);
                        // send init with our public key
                        let init = json!({ "op": "init", "encoded_public_key": pub_key_b64 });
                        ws.send(Message::Text(init.to_string().into())).await?;
                    }

                    "nonce_proof" => {
                        // decrypt the nonce with our private key, hash it, send back
                        let encrypted_nonce = v["encrypted_nonce"].as_str().unwrap_or("");
                        let nonce_bytes = B64.decode(encrypted_nonce)?;
                        let decrypted = private_key.decrypt(Pkcs1v15Encrypt, &nonce_bytes)
                            .map_err(|e| anyhow!("nonce decrypt failed: {e}"))?;
                        // hash with SHA256
                        use sha2::{Sha256, Digest};
                        let hash = Sha256::digest(&decrypted);
                        // base64url encode (no padding)
                        let proof = base64_url_encode(&hash);
                        let reply = json!({ "op": "nonce_proof", "proof": proof });
                        ws.send(Message::Text(reply.to_string().into())).await?;
                    }

                    "pending_remote_init" => {
                        let fingerprint = v["fingerprint"].as_str().unwrap_or("");
                        let qr_url = format!("https://discord.com/ra/{}", fingerprint);
                        tx.send(QrEvent::QrUrl(qr_url)).await.ok();
                    }

                    "pending_ticket" => {
                        // user scanned the QR - decrypt their info
                        let encrypted_user = v["encrypted_user_payload"].as_str().unwrap_or("");
                        let user_bytes = B64.decode(encrypted_user).unwrap_or_default();
                        let decrypted = private_key.decrypt(Pkcs1v15Encrypt, &user_bytes)
                            .unwrap_or_default();
                        let user_str = String::from_utf8_lossy(&decrypted);
                        // format: "id:discriminator:avatar_hash:username"
                        let parts: Vec<&str> = user_str.splitn(4, ':').collect();
                        let (user_id, _, avatar_hash, username) = if parts.len() == 4 {
                            (parts[0], parts[1], parts[2], parts[3])
                        } else {
                            ("", "", "", user_str.as_ref())
                        };
                        let avatar_url = if !avatar_hash.is_empty() && !user_id.is_empty() {
                            format!("https://cdn.discordapp.com/avatars/{}/{}.png?size=64", user_id, avatar_hash)
                        } else {
                            String::new()
                        };
                        tx.send(QrEvent::UserScanned {
                            username: username.to_string(),
                            avatar: avatar_url,
                        }).await.ok();
                    }

                    "pending_login" => {
                        // get ticket, exchange for token
                        let ticket = v["ticket"].as_str().unwrap_or("");
                        match exchange_ticket(ticket).await {
                            Ok(tok) => { tx.send(QrEvent::Token(tok)).await.ok(); }
                            Err(e)  => { tx.send(QrEvent::Error(e.to_string())).await.ok(); }
                        }
                        break;
                    }

                    "cancel" => {
                        tx.send(QrEvent::Error("cancelled on phone".into())).await.ok();
                        break;
                    }

                    _ => {}
                }
            }

            _ = tokio::time::sleep(tokio::time::Duration::from_millis(heartbeat_interval)) => {
                ws.send(Message::Text(r#"{"op":"heartbeat"}"#.into())).await.ok();
            }
        }
    }

    Ok(())
}

async fn exchange_ticket(ticket: &str) -> Result<String> {
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) discord/1.0.9013 Chrome/108.0.5359.215 Electron/22.3.26 Safari/537.36")
        .build()?;

    let res: Value = client
        .post("https://discord.com/api/v10/users/@me/remote-auth/login")
        .header("Content-Type", "application/json")
        .json(&json!({ "ticket": ticket }))
        .send().await?
        .json().await?;

    res.get("encrypted_token")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| anyhow!("no token in response: {:?}", res))
}

fn base64_url_encode(data: &[u8]) -> String {
    B64.encode(data)
        .replace('+', "-")
        .replace('/', "_")
        .trim_end_matches('=')
        .to_string()
}
