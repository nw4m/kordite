//! Kordite - lightweight Discord client
//! Uses wry + tao directly (no Tauri framework).
//! HTML/CSS/JS embedded at compile time, IPC via ipc_handler.

mod api;
mod gateway;
mod models;
mod session;
mod updater;
mod qr_auth;

use std::sync::{Arc, Mutex};
use serde_json::{json, Value};
use base64::Engine as _;
use tao::{
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop, EventLoopBuilder},
    window::WindowBuilder,
};
use wry::WebViewBuilder;

// ── embedded frontend ─────────────────────────────────────────────────────────
static INDEX_HTML: &str = include_str!("../../ui/index.html");
static APP_JS:     &str = include_str!("../../ui/app.js");
static STYLE_CSS:  &str = include_str!("../../ui/style.css");

#[derive(Clone, Default)]
struct State {
    token: Arc<Mutex<String>>,
}

fn main() {
    env_logger::init();

    #[cfg(target_os = "linux")]
    unsafe {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
        std::env::set_var("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS", "1");
    }

    let state = State::default();

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap(),
    );

    // channel: Rust → WebView JS eval
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let tx = Arc::new(Mutex::new(tx));

    // start gateway listener
    {
        let s2 = state.clone();
        let t2 = tx.clone();
        rt.spawn(async move { gateway_loop(s2, t2).await; });
    }

    let html = build_html();

    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    // forward mpsc → event loop
    std::thread::spawn(move || {
        while let Ok(msg) = rx.recv() {
            proxy.send_event(msg).ok();
        }
    });

    let window = WindowBuilder::new()
        .with_title("Kordite")
        .with_inner_size(tao::dpi::LogicalSize::new(1020.0_f64, 660.0_f64))
        .with_min_inner_size(tao::dpi::LogicalSize::new(680.0_f64, 440.0_f64))
        .build(&event_loop)
        .expect("window");

    let state2 = state.clone();
    let rt2 = rt.clone();
    let tx2 = tx.clone();

    // On Linux wry needs a gtk::Fixed container with explicit bounds
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let webview = {
        use gtk::prelude::*;
        use tao::platform::unix::WindowExtUnix;
        use wry::{Rect, WebViewBuilderExtUnix};
        use wry::dpi::{LogicalPosition, LogicalSize};

        let fixed = gtk::Fixed::new();
        let vbox = window.default_vbox().expect("vbox");
        vbox.pack_start(&fixed, true, true, 0);
        fixed.show_all();

        let size = window.inner_size().to_logical::<u32>(window.scale_factor());

        WebViewBuilder::new()
            .with_bounds(Rect {
                position: LogicalPosition::new(0, 0).into(),
                size: LogicalSize::new(size.width, size.height).into(),
            })
            .with_html(&html)
            .with_ipc_handler(move |msg| {
                let body = msg.body().to_string();
                if body.starts_with("{\"id\"") {
                    handle_ipc(body, state2.clone(), rt2.clone(), tx2.clone());
                } else {
                    eprintln!("[JS] {body}");
                }
            })
            .build_gtk(&fixed)
            .expect("webview")
    };

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let webview = WebViewBuilder::new()
        .with_html(html)
        .with_ipc_handler(move |msg| {
            handle_ipc(msg.body().to_string(), state2.clone(), rt2.clone(), tx2.clone());
        })
        .build(&window)
        .expect("webview");

    event_loop.run(move |event, _, cf| {
        *cf = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                *cf = ControlFlow::Exit;
            }
            Event::WindowEvent { event: WindowEvent::Resized(size), .. } => {
                #[cfg(not(any(target_os = "windows", target_os = "macos")))]
                {
                    use wry::{Rect, dpi::{LogicalPosition, LogicalSize}};
                    let logical = size.to_logical::<u32>(window.scale_factor());
                    webview.set_bounds(Rect {
                        position: LogicalPosition::new(0, 0).into(),
                        size: LogicalSize::new(logical.width, logical.height).into(),
                    }).ok();
                }
            }
            Event::UserEvent(js) => {
                webview.evaluate_script(&js).ok();
            }
            _ => {}
        }
    });
}

fn build_html() -> String {
    let ipc_shim = r#"<script>
window._cb = {};
window._id = 1;

// redirect console to ipc for debugging
const _log = console.log, _err = console.error, _warn = console.warn;
console.log = (...a) => { _log(...a); try { window.ipc.postMessage('LOG: ' + a.join(' ')); } catch(_) {} };
console.error = (...a) => { _err(...a); try { window.ipc.postMessage('ERR: ' + a.join(' ')); } catch(_) {} };
window.onerror = (msg, src, line, col, err) => { 
  document.body.style.background = '#1a0000';
  document.body.innerHTML = '<pre style="color:red;padding:20px;font-size:14px">JS ERROR: ' + msg + '\n' + src + ':' + line + ':' + col + '\n' + (err && err.stack || '') + '</pre>';
  try { window.ipc.postMessage('ONERROR: ' + msg + ' @' + src + ':' + line); } catch(_) {} 
};
window.onunhandledrejection = (e) => { try { window.ipc.postMessage('REJECT: ' + e.reason); } catch(_) {} };

window.__TAURI__ = {
  core: {
    invoke: (cmd, args) => new Promise((res, rej) => {
      const id = window._id++;
      window._cb[id] = { res, rej };
      window.ipc.postMessage(JSON.stringify({ id, cmd, args: args || {} }));
    })
  },
  event: {
    listen: (ev, cb) => {
      if (!window._ev) window._ev = {};
      (window._ev[ev] = window._ev[ev] || []).push(cb);
      return Promise.resolve(() => {});
    },
    emit: () => Promise.resolve()
  }
};
window._korditeEvent = (ev, payload) => {
  ((window._ev || {})[ev] || []).forEach(cb => cb({ payload }));
};
window._korditeResolve = (id, ok, data) => {
  const cb = window._cb[id];
  if (!cb) return;
  delete window._cb[id];
  ok ? cb.res(data) : cb.rej(data);
};
console.log('IPC shim loaded, __TAURI__ ready');
// test basic JS
try {
  const x = {a: {b: 1}};
  const y = x?.a?.b;
  console.log('optional chaining ok: ' + y);
  const z = null ?? 'default';
  console.log('nullish ok: ' + z);
  async function t() { return 42; }
  t().then(v => console.log('async ok: ' + v));
} catch(e) {
  window.ipc.postMessage('SHIMTEST ERR: ' + e);
}
</script>"#;

    let mut html = INDEX_HTML.to_string();

    // inject our CSS
    html = html.replace(
        r#"<link rel="stylesheet" href="style.css">"#,
        &format!("<style>{STYLE_CSS}</style>"),
    );
    // inject ipc shim + our JS
    html = html.replace(
        r#"<script src="app.js"></script>"#,
        &format!("{ipc_shim}<script>{APP_JS}</script>"),
    );

    html
}

// ── IPC ───────────────────────────────────────────────────────────────────────
#[derive(serde::Deserialize)]
struct Req { id: u64, cmd: String, #[serde(default)] args: Value }

fn handle_ipc(body: String, state: State, rt: Arc<tokio::runtime::Runtime>,
              tx: Arc<Mutex<std::sync::mpsc::Sender<String>>>) {
    let req: Req = match serde_json::from_str(&body) {
        Ok(r) => r,
        Err(e) => { log::error!("ipc parse: {e}"); return; }
    };
    let (id, cmd, args) = (req.id, req.cmd, req.args);
    rt.spawn(async move {
        let result = dispatch(cmd, args, state, tx.clone()).await;
        let js = match result {
            Ok(v)  => format!("window._korditeResolve({id},true,{v})"),
            Err(e) => format!("window._korditeResolve({id},false,{})", json!(e)),
        };
        tx.lock().unwrap().send(js).ok();
    });
}

async fn dispatch(cmd: String, args: Value, state: State,
                  _tx: Arc<Mutex<std::sync::mpsc::Sender<String>>>) -> Result<Value, String> {
    let token = || state.token.lock().unwrap().clone();

    match cmd.as_str() {
        "check_saved_token" => Ok(json!(session::load_token())),

        "login" => {
            let t = args["token"].as_str().ok_or("missing token")?.to_string();
            let me = api::ApiClient::new(t.clone()).map_err(|e| e.to_string())?
                .get_me().await.map_err(|e| e.to_string())?;
            session::save_token(&t).map_err(|e| e.to_string())?;
            *state.token.lock().unwrap() = t;
            Ok(serde_json::to_value(me).unwrap())
        }

        "login_email" => {
            let (e, p) = (s(&args, "email")?, s(&args, "password")?);

            // get fingerprint first
            let fp_resp = discord_post_raw("https://discord.com/api/v10/experiments").await.unwrap_or_default();
            let fingerprint = fp_resp.get("fingerprint")
                .and_then(|v| v.as_str()).unwrap_or("").to_string();

            let body = json!({
                "login": e, "password": p,
                "undelete": false, "login_source": null, "gift_code_sku_id": null
            });
            let j = discord_post_with_fp("https://discord.com/api/v10/auth/login", body, &fingerprint).await?;

            if let Some(tok) = j.get("token").and_then(|v| v.as_str()) {
                return Ok(json!(tok));
            }
            if j.get("mfa").and_then(|v| v.as_bool()).unwrap_or(false) {
                // return ticket so JS can use it directly without a second call
                let ticket = j.get("ticket").and_then(|v| v.as_str()).unwrap_or("").to_string();
                return Err(format!("mfa_required:{}", ticket));
            }
            if j.get("captcha_key").is_some() {
                return Err("captcha_required: please use token login instead".into());
            }
            Err(j.get("message").and_then(|v| v.as_str()).unwrap_or("Login failed").to_string())
        }

        "login_email_raw" => {
            // kept for compatibility but login_email now returns ticket in error
            let (e, p) = (s(&args, "email")?, s(&args, "password")?);
            let fp_resp = discord_post_raw("https://discord.com/api/v10/experiments").await.unwrap_or_default();
            let fingerprint = fp_resp.get("fingerprint").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let body = json!({"login":e,"password":p,"undelete":false,"login_source":null,"gift_code_sku_id":null});
            discord_post_with_fp("https://discord.com/api/v10/auth/login", body, &fingerprint).await
        }

        // start QR login - streams events back via push_tx
        "start_qr_login" => {
            let push = _tx.clone();
            // spawn a thread (not tokio task) for the QR auth since RSA isn't Send
            std::thread::spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all().build().unwrap();
                rt.block_on(async move {
                    let (ev_tx, mut ev_rx) = tokio::sync::mpsc::channel(8);
                    tokio::task::spawn_local(async move {
                        qr_auth::start_qr_auth(ev_tx).await.ok();
                    });
                    while let Some(ev) = ev_rx.recv().await {
                        let js = match ev {
                            qr_auth::QrEvent::QrUrl(url) => {
                                let qr_data = make_qr_data_url(&url);
                                format!("window._korditeEvent('qr_url',{{\"url\":{},\"qr\":{}}})",
                                    serde_json::to_string(&url).unwrap(),
                                    serde_json::to_string(&qr_data).unwrap())
                            }
                            qr_auth::QrEvent::UserScanned { username, avatar } =>
                                format!("window._korditeEvent('qr_scanned',{{\"username\":{},\"avatar\":{}}})",
                                    serde_json::to_string(&username).unwrap(),
                                    serde_json::to_string(&avatar).unwrap()),
                            qr_auth::QrEvent::Token(tok) =>
                                format!("window._korditeEvent('qr_token',{{\"token\":{}}})",
                                    serde_json::to_string(&tok).unwrap()),
                            qr_auth::QrEvent::Error(e) =>
                                format!("window._korditeEvent('qr_error',{{\"message\":{}}})",
                                    serde_json::to_string(&e).unwrap()),
                        };
                        push.lock().unwrap().send(js).ok();
                    }
                });
            });
            Ok(json!(null))
        }

        "login_mfa" => {
            let (ticket, code) = (s(&args, "ticket")?, s(&args, "code")?);
            let j = discord_post("https://discord.com/api/v10/auth/mfa/totp",
                json!({"ticket":ticket,"mfa_type":"totp","data":code.trim()})).await?;
            if let Some(tok) = j.get("token").and_then(|v| v.as_str()) { return Ok(json!(tok)); }
            Err(j.get("message").and_then(|v| v.as_str()).unwrap_or("MFA failed").to_string())
        }

        "logout" => {
            session::delete_token().map_err(|e| e.to_string())?;
            *state.token.lock().unwrap() = String::new();
            Ok(json!(null))
        }

        "get_me"     => api_call(token(), |a| async move { a.get_me().await }).await,
        "get_guilds" => api_call(token(), |a| async move { a.get_guilds().await }).await,
        "get_dms"    => api_call(token(), |a| async move { a.get_dms().await }).await,

        "get_channels" => {
            let gid = s(&args, "guildId")?;
            api_call(token(), |a| async move {
                let mut chs = a.get_channels(&gid).await?;
                chs.sort_by_key(|c| c.position.unwrap_or(0));
                Ok(chs)
            }).await
        }

        "get_messages" => {
            let ch = s(&args, "channelId")?;
            api_call(token(), |a| async move { a.get_messages(&ch, 50).await }).await
        }

        "send_message" => {
            let (ch, content) = (s(&args, "channelId")?, s(&args, "content")?);
            api_call(token(), |a| async move { a.send_message(&ch, &content).await }).await
        }

        // send message with file attachment
        // args: { channelId, content, filename, fileBase64, mimeType }
        "send_file" => {
            let ch       = s(&args, "channelId")?;
            let content  = args["content"].as_str().unwrap_or("").to_string();
            let filename = s(&args, "filename")?;
            let b64      = s(&args, "fileBase64")?;
            let mime     = args["mimeType"].as_str().unwrap_or("application/octet-stream").to_string();
            let bytes    = base64_decode(&b64)?;
            api_call(token(), |a| async move {
                a.send_message_with_file(&ch, &content, &filename, bytes, &mime).await
            }).await
        }

        // get guild members for @ autocomplete
        "get_members" => {
            let guild_id = s(&args, "guildId")?;
            let query    = args["query"].as_str().unwrap_or("").to_string();
            let limit    = args["limit"].as_u64().unwrap_or(10) as u8;
            api_call(token(), |a| async move { a.get_members(&guild_id, &query, limit).await }).await
        }

        // get guild emojis
        "get_emojis" => {
            let guild_id = s(&args, "guildId")?;
            api_call(token(), |a| async move { a.get_emojis(&guild_id).await }).await
        }

        // add reaction
        "add_reaction" => {
            let ch  = s(&args, "channelId")?;
            let mid = s(&args, "messageId")?;
            let em  = s(&args, "emoji")?;
            api_call(token(), |a| async move {
                a.add_reaction(&ch, &mid, &em).await?;
                Ok(serde_json::Value::Null)
            }).await
        }

        // remove reaction
        "remove_reaction" => {
            let ch  = s(&args, "channelId")?;
            let mid = s(&args, "messageId")?;
            let em  = s(&args, "emoji")?;
            api_call(token(), |a| async move {
                a.remove_reaction(&ch, &mid, &em).await?;
                Ok(serde_json::Value::Null)
            }).await
        }

        // edit message
        "edit_message" => {
            let ch      = s(&args, "channelId")?;
            let mid     = s(&args, "messageId")?;
            let content = s(&args, "content")?;
            api_call(token(), |a| async move {
                a.edit_message(&ch, &mid, &content).await
            }).await
        }

        // delete message
        "delete_message" => {
            let ch  = s(&args, "channelId")?;
            let mid = s(&args, "messageId")?;
            api_call(token(), |a| async move {
                a.delete_message(&ch, &mid).await?;
                Ok(serde_json::Value::Null)
            }).await
        }

        // send reply with message reference
        "send_reply" => {
            let ch      = s(&args, "channelId")?;
            let content = s(&args, "content")?;
            let ref_id  = s(&args, "messageReference")?;
            api_call(token(), |a| async move {
                a.send_reply(&ch, &content, &ref_id).await
            }).await
        }

        other => Err(format!("unknown: {other}")),
    }
}

fn s(args: &Value, key: &str) -> Result<String, String> {
    args[key].as_str().ok_or_else(|| format!("missing {key}")).map(|s| s.to_string())
}

fn make_qr_data_url(text: &str) -> String {
    use qrcode::{QrCode, render::svg};
    let code = match QrCode::new(text.as_bytes()) {
        Ok(c) => c,
        Err(_) => return String::new(),
    };
    let svg = code.render::<svg::Color>()
        .min_dimensions(200, 200)
        .dark_color(svg::Color("#ffffff"))
        .light_color(svg::Color("#18181b"))
        .build();
    let b64 = base64::engine::general_purpose::STANDARD.encode(svg.as_bytes());
    format!("data:image/svg+xml;base64,{}", b64)
}

fn base64_decode(s: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    // strip data URL prefix if present (data:image/png;base64,...)
    let s = if let Some(pos) = s.find(',') { &s[pos+1..] } else { s };
    // simple base64 decode without external crate
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut lookup = [0u8; 256];
    for (i, &c) in alphabet.iter().enumerate() { lookup[c as usize] = i as u8; }
    let s = s.replace(['\n', '\r', ' '], "");
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let bytes = s.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        let b0 = lookup[bytes[i] as usize];
        let b1 = lookup[bytes[i+1] as usize];
        let b2 = if bytes[i+2] == b'=' { 0 } else { lookup[bytes[i+2] as usize] };
        let b3 = if bytes[i+3] == b'=' { 0 } else { lookup[bytes[i+3] as usize] };
        out.push((b0 << 2) | (b1 >> 4));
        if bytes[i+2] != b'=' { out.push((b1 << 4) | (b2 >> 2)); }
        if bytes[i+3] != b'=' { out.push((b2 << 6) | b3); }
        i += 4;
    }
    Ok(out)
}

async fn api_call<F, Fut, T>(token: String, f: F) -> Result<Value, String>
where
    F: FnOnce(api::ApiClient) -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<T>>,
    T: serde::Serialize,
{
    let api = api::ApiClient::new(token).map_err(|e| e.to_string())?;
    f(api).await.map_err(|e| e.to_string())
        .map(|v| serde_json::to_value(v).unwrap())
}

async fn discord_post(url: &str, body: Value) -> Result<Value, String> {
    discord_post_with_fp(url, body, "").await
}

async fn discord_post_raw(url: &str) -> Result<Value, String> {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) discord/1.0.9013 Chrome/108.0.5359.215 Electron/22.3.26 Safari/537.36")
        .build().map_err(|e| e.to_string())?
        .get(url)
        .send().await.map_err(|e| e.to_string())?
        .json().await.map_err(|e| e.to_string())
}

async fn discord_post_with_fp(url: &str, body: Value, fingerprint: &str) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) discord/1.0.9013 Chrome/108.0.5359.215 Electron/22.3.26 Safari/537.36")
        .build().map_err(|e| e.to_string())?;

    let mut req = client.post(url)
        .header("Content-Type", "application/json")
        .header("X-Super-Properties", "eyJvcyI6IldpbmRvd3MiLCJicm93c2VyIjoiRGlzY29yZCBDbGllbnQiLCJyZWxlYXNlX2NoYW5uZWwiOiJzdGFibGUiLCJjbGllbnRfdmVyc2lvbiI6IjEuMC45MDEzIiwib3NfdmVyc2lvbiI6IjEwLjAuMjI2MjEiLCJvc19hcmNoIjoieDY0In0=")
        .json(&body);

    if !fingerprint.is_empty() {
        req = req.header("X-Fingerprint", fingerprint);
    }

    let resp = req.send().await.map_err(|e| e.to_string())?;
    if resp.status() == reqwest::StatusCode::NO_CONTENT {
        return Ok(Value::Null);
    }
    resp.json().await.map_err(|e| e.to_string())
}

// ── gateway ───────────────────────────────────────────────────────────────────
async fn gateway_loop(state: State, tx: Arc<Mutex<std::sync::mpsc::Sender<String>>>) {
    loop {
        tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
        let token = state.token.lock().unwrap().clone();
        if token.is_empty() { continue; }

        let gw = gateway::GatewayClient::new(token);
        let mut rx = match gw.connect().await {
            Ok(r) => r,
            Err(e) => { log::error!("gw: {e}"); continue; }
        };

        while let Some(ev) = rx.recv().await {
            let js = match ev {
                gateway::GatewayEvent::MessageCreate(m) =>
                    format!("window._korditeEvent('message_create',{})",
                        serde_json::to_string(&m).unwrap_or_default()),
                gateway::GatewayEvent::MessageDelete { id, channel_id } =>
                    format!("window._korditeEvent('message_delete',{{\"id\":\"{id}\",\"channel_id\":\"{channel_id}\"}})" ),
                gateway::GatewayEvent::Ready { .. } =>
                    "window._korditeEvent('gateway_ready',null)".into(),
                _ => continue,
            };
            tx.lock().unwrap().send(js).ok();
        }
    }
}