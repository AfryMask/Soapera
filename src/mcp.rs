//! 把 tools 递给各个 agent：本机的一个小接口。每个 agent 一个钥匙，拿着谁的钥匙就只有谁的 tools。
use crate::{stage::Core, tools};
use serde_json::{Value, json};
use std::{io::Read, sync::Arc};

pub fn serve(core: Arc<Core>, http: tiny_http::Server) {
    let http = Arc::new(http);
    std::thread::spawn(move || {
        for mut q in http.incoming_requests() {
            let core = core.clone();
            std::thread::spawn(move || {
                let key = q.url().trim_start_matches('/').to_string();
                let who = core.keys.lock().get(&key).cloned();
                let foreign = q.headers().iter().any(|h| h.field.equiv("Origin"));
                let (Some(who), false) = (who, foreign) else {
                    return drop(q.respond(tiny_http::Response::empty(403)));
                };
                if *q.method() != tiny_http::Method::Post {
                    return drop(q.respond(tiny_http::Response::empty(405)));
                }
                let mut b = String::new();
                if q.as_reader().take(4_000_000).read_to_string(&mut b).is_err() {
                    return drop(q.respond(tiny_http::Response::empty(400)));
                }
                let Ok(m) = serde_json::from_str::<Value>(&b) else {
                    return drop(q.respond(tiny_http::Response::empty(400)));
                };
                let Some(id) = m.get("id") else { return drop(q.respond(tiny_http::Response::empty(202))) };
                let p = &m["params"];
                let r = match m["method"].as_str().unwrap_or("") {
                    "initialize" => Ok(
                        json!({"protocolVersion": p["protocolVersion"], "capabilities": {"tools": {}}, "serverInfo": {"name": "game", "version": "1"}}),
                    ),
                    "ping" => Ok(json!({})),
                    "tools/list" => Ok(json!({"tools": tools::list(&who)})),
                    "tools/call" if core.stopped(&key) => Ok(
                        json!({"content": [{"type": "text", "text": "没做成：导演叫停了，这份活不要了。什么都别再做，只回“好”"}], "isError": true}),
                    ),
                    "tools/call" => Ok(
                        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            tools::call(&core, &who, p["name"].as_str().unwrap_or(""), &p["arguments"])
                        }))
                        .unwrap_or_else(|_| Err("引擎没看懂这一回交的东西，照格式再来一次".into()))
                        {
                            Ok(c) => json!({"content": c}),
                            Err(e) => {
                                json!({"content": [{"type": "text", "text": format!("没做成：{e}")}], "isError": true})
                            }
                        },
                    ),
                    _ => Err(()),
                };
                let out = match r {
                    Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
                    Err(()) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "没有这个"}}),
                };
                let head = tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap();
                let _ = q.respond(tiny_http::Response::from_string(out.to_string()).with_header(head));
            });
        }
    });
}
