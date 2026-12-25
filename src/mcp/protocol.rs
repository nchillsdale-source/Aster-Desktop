//! Aster's MCP wire format. The transport bounds and splits the input into
//! lines. This module owns no files, sockets, command runner or output stream.
//! The only way to reach the desktop is a validated, named tool request.
//!
//! MCP 2026-07-28 uses per-request negotiation. Older clients negotiate once
//! over stdio. Keep the two paths separate so a modern discovery probe cannot
//! make later, unversioned requests eligible to run tools.
//! https://modelcontextprotocol.io/specification/2026-07-28/basic/versioning

use serde_json::{json, Value};

const MODERN: &str = "2026-07-28";
const BATCH_VERSION: &str = "2025-03-26";
const CLASSIC: [&str; 4] = ["2025-11-25", "2025-06-18", BATCH_VERSION, "2024-11-05"];
const VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
const CLIENT: &str = "io.modelcontextprotocol/clientInfo";
const GUIDE: &str = "aster://guide";

pub(super) struct Protocol {
    guide: String,
    tools: Vec<Value>,
    // Some(version) means initialize succeeded. Only a subsequent valid
    // notifications/initialized makes the classic client ready.
    classic: Option<&'static str>,
    ready: bool,
}

// Decode the whole envelope before the transport starts any operation.
// The one pending tool retains the reply ID even while later requests
// (e.g. a ping) are answered independently.
#[derive(Default)]
pub(super) struct Incoming {
    pub(super) reply: Option<Value>,
    pub(super) tool: Option<Invocation>,
    pub(super) cancelled: Vec<Value>,
}

enum Dispatch {
    Reply(Value),
    Tool(Invocation),
}

pub(super) struct Invocation {
    pub(super) id: Value,
    pub(super) name: String,
    pub(super) args: Value,
    modern: bool,
    batch: Option<Vec<Value>>,
}

impl Invocation {
    /// Cancellation suppresses the matching tool response. Other replies
    /// in the same March 2025 batch still belong to the client.
    pub(super) fn finish(self, answer: Option<Result<String, String>>) -> Option<Value> {
        let reply = answer.map(|answer| {
            let (is_error, text) = match answer {
                Ok(text) => (false, text),
                Err(message) => (true, message),
            };
            let mut result =
                json!({ "content": [{ "type": "text", "text": text }], "isError": is_error });
            if self.modern {
                stamp(&mut result);
            }
            response(self.id, Ok(result))
        });
        if let Some(mut replies) = self.batch {
            replies.extend(reply);
            (!replies.is_empty()).then_some(Value::Array(replies))
        } else {
            reply
        }
    }
}

fn stamp(result: &mut Value) {
    result["resultType"] = "complete".into();
    result["_meta"]["io.modelcontextprotocol/serverInfo"] = server_info();
}

fn valid_id(id: &Value) -> bool {
    id.is_string() || id.is_i64() || id.is_u64()
}

type Reply = Result<Value, Value>;

fn error(code: i32, message: &str) -> Value {
    json!({ "code": code, "message": message })
}

fn invalid(message: &str) -> Value {
    error(-32602, message)
}

fn response(id: Value, reply: Reply) -> Value {
    // Move the potentially large tool result into its envelope.
    let mut body = json!({ "jsonrpc": "2.0" });
    body["id"] = id;
    match reply {
        Ok(result) => body["result"] = result,
        Err(error) => body["error"] = error,
    }
    body
}

fn server_info() -> Value {
    json!({ "name": "aster-desktop", "version": env!("CARGO_PKG_VERSION") })
}

fn client_info(info: &Value) -> bool {
    info["name"].is_string() && info["version"].is_string()
}

fn valid_params(params: &Value) -> bool {
    params.is_object()
        && params.get("_meta").is_none_or(|meta| {
            meta.is_object()
                && meta
                    .get("progressToken")
                    .is_none_or(|v| v.is_string() || v.is_number())
        })
}

impl Protocol {
    pub(super) fn new(guide: String, tools: Vec<Value>) -> Self {
        Self {
            guide,
            tools,
            classic: None,
            ready: false,
        }
    }

    // Synchronous adapter for the protocol-only tests. The actual transport
    // may need to service a ping or cancellation before a tool can finish.
    #[cfg(test)]
    fn receive(
        &mut self,
        line: &[u8],
        call: impl FnOnce(&str, Value) -> Result<String, String>,
    ) -> Option<Value> {
        let decoded = self.decode(line);
        if let Some(mut job) = decoded.tool {
            let reply = call(&job.name, job.args.take());
            job.finish(Some(reply))
        } else {
            decoded.reply
        }
    }

    pub(super) fn decode(&mut self, line: &[u8]) -> Incoming {
        let mut incoming = Incoming::default();
        incoming.reply = self.handle(line, &mut incoming);
        incoming
    }

    fn handle(&mut self, line: &[u8], incoming: &mut Incoming) -> Option<Value> {
        let Ok(message) = serde_json::from_slice::<Value>(line) else {
            return Some(response(Value::Null, Err(error(-32700, "Parse error"))));
        };
        let Value::Array(batch) = message else {
            return self.message(message, incoming, true);
        };
        // Only March 2025 allowed batches. Limit response amplification (a
        // single read can return the entire guide) and never partially
        // execute a batch requesting multiple desktop operations.
        if self.classic != Some(BATCH_VERSION) || !(1..=16).contains(&batch.len()) {
            return Some(response(Value::Null, Err(error(-32600, "Invalid batch"))));
        }
        let single = batch
            .iter()
            .filter(|msg| msg.get("id").is_some() && msg["method"] == "tools/call")
            .count()
            == 1;
        let replies: Vec<_> = batch
            .into_iter()
            .filter_map(|msg| self.message(msg, incoming, single))
            .collect();
        if let Some(job) = &mut incoming.tool {
            job.batch = Some(replies);
            None
        } else {
            (!replies.is_empty()).then_some(Value::Array(replies))
        }
    }

    fn message(
        &mut self,
        mut msg: Value,
        incoming: &mut Incoming,
        allow_tool: bool,
    ) -> Option<Value> {
        let bad_request = |id| Some(response(id, Err(error(-32600, "Invalid Request"))));
        let id = msg.get_mut("id").map(Value::take);
        if id.as_ref().is_some_and(|v| !valid_id(v)) {
            return bad_request(Value::Null);
        }
        if msg["jsonrpc"] != "2.0" || msg.get("result").is_some() || msg.get("error").is_some() {
            return bad_request(id.unwrap_or_default());
        }
        let mut params = msg
            .get_mut("params")
            .map(Value::take)
            .unwrap_or_else(|| json!({}));
        let Some(method) = msg["method"].as_str() else {
            return bad_request(id.unwrap_or_default());
        };
        let Some(id) = id else {
            // Never turn a missing ID into a fire-and-forget tool call.
            if valid_params(&params) {
                if method == "notifications/initialized" && self.classic.is_some() {
                    self.ready = true;
                } else if method == "notifications/cancelled"
                    && valid_id(&params["requestId"])
                    && params.get("reason").is_none_or(Value::is_string)
                {
                    incoming.cancelled.push(params["requestId"].take());
                }
            }
            return None;
        };
        match self.dispatch(method, params) {
            Ok(Dispatch::Tool(mut job)) if allow_tool => {
                job.id = id;
                incoming.tool = Some(job);
                None
            }
            Ok(Dispatch::Tool(_)) => Some(response(
                id,
                Err(invalid("Send each tool call in a separate message")),
            )),
            Ok(Dispatch::Reply(result)) => Some(response(id, Ok(result))),
            Err(err) => Some(response(id, Err(err))),
        }
    }

    fn dispatch(&mut self, method: &str, params: Value) -> Result<Dispatch, Value> {
        if !valid_params(&params) {
            return Err(invalid("Expected an object for params and any _meta"));
        }
        let meta = &params["_meta"];
        let modern = method == "server/discover"
            || [VERSION, CAPABILITIES, CLIENT]
                .iter()
                .any(|key| meta.get(*key).is_some());
        if modern {
            // Client identity is informational. Access decisions always
            // belong to Aster's local tool implementation.
            let requested = meta[VERSION]
                .as_str()
                .ok_or_else(|| invalid("Missing MCP protocol version"))?;
            if requested != MODERN {
                let mut err = error(-32022, "Unsupported protocol version");
                err["data"] = json!({"requested": requested, "supported": versions()});
                return Err(err);
            }
            if self.classic.is_some()
                || !meta[CAPABILITIES].is_object()
                || meta.get(CLIENT).is_some_and(|v| !client_info(v))
            {
                return Err(invalid("Invalid per-request MCP metadata"));
            }
        } else if method == "initialize" {
            return self.initialize(&params).map(Dispatch::Reply);
        } else if method == "ping" {
            return Ok(Dispatch::Reply(json!({})));
        } else if !self.ready {
            return Err(error(
                -32600,
                "Complete the MCP initialization handshake first",
            ));
        }

        // Aster always returns one complete page, so it never issues cursors.
        if matches!(
            method,
            "tools/list" | "resources/list" | "resources/templates/list"
        ) && params.get("cursor").is_some()
        {
            return Err(invalid("Invalid cursor"));
        }
        let mut result = match method {
            "server/discover" => {
                let mut result = self.description();
                result["supportedVersions"] = versions();
                result
            }
            "tools/list" => json!({ "tools": self.tools }),
            "tools/call" => return self.tool(params, modern).map(Dispatch::Tool),
            "resources/list" => json!({ "resources": [{
                "uri": GUIDE, "name": "Aster Desktop guide", "mimeType": "text/markdown"
            }] }),
            "resources/templates/list" => json!({ "resourceTemplates": [] }),
            "resources/read" => {
                let uri = params["uri"]
                    .as_str()
                    .ok_or_else(|| invalid("Expected a resource URI"))?;
                // Compare a literal URI. Never resolve user strings as paths.
                if uri != GUIDE {
                    return Err(error(
                        if modern { -32602 } else { -32002 },
                        "Resource not found",
                    ));
                }
                json!({ "contents": [{ "uri": GUIDE, "mimeType": "text/markdown", "text": self.guide }] })
            }
            _ => return Err(error(-32601, "Method not found")),
        };
        if modern {
            stamp(&mut result);
            result["cacheScope"] = "private".into();
            result["ttlMs"] = 0.into();
        }
        Ok(Dispatch::Reply(result))
    }

    fn description(&self) -> Value {
        json!({ "capabilities": { "tools": {}, "resources": {} }, "instructions": self.guide })
    }

    fn initialize(&mut self, params: &Value) -> Reply {
        if self.classic.is_some() {
            return Err(error(-32600, "Already initialized"));
        }
        let requested = params["protocolVersion"]
            .as_str()
            .ok_or_else(|| invalid("Missing protocolVersion"))?;
        if !params["capabilities"].is_object() || !client_info(&params["clientInfo"]) {
            return Err(invalid("Expected clientInfo and capabilities"));
        }
        // Offer the latest handshake-compatible revision if we cannot echo
        // the client's version. The client can then accept or disconnect.
        let version = CLASSIC
            .into_iter()
            .find(|v| *v == requested)
            .unwrap_or(CLASSIC[0]);
        self.classic = Some(version);
        let mut result = self.description();
        result["protocolVersion"] = version.into();
        result["serverInfo"] = server_info();
        Ok(result)
    }

    fn tool(&self, mut params: Value, modern: bool) -> Result<Invocation, Value> {
        // Aster provides synchronous tools. It never requests a continuation.
        // Replaying an unexpected continuation as a new action could duplicate
        // a prior operation. All extensions belong inside _meta.
        if params.as_object().is_some_and(|map| {
            map.keys()
                .any(|key| !matches!(key.as_str(), "name" | "arguments" | "_meta"))
        }) {
            return Err(invalid("Only name, arguments and _meta are supported"));
        }
        let args = params
            .get_mut("arguments")
            .map(Value::take)
            .unwrap_or_else(|| json!({}));
        let name = params["name"]
            .as_str()
            .ok_or_else(|| invalid("Expected a tool name"))?;
        if name.is_empty() || !self.tools.iter().any(|t| t["name"] == name) {
            return Err(invalid("Unknown tool"));
        }
        if !args.is_object() {
            return Err(invalid("Expected an arguments object"));
        }
        Ok(Invocation {
            id: Value::Null,
            name: name.to_owned(),
            args,
            modern,
            batch: None,
        })
    }
}

fn versions() -> Value {
    Value::Array(
        std::iter::once(MODERN)
            .chain(CLASSIC)
            .map(Value::from)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Protocol {
        let tool = json!({ "name": "note", "inputSchema": { "type": "object" } });
        Protocol::new("# Local\nGuide".into(), vec![tool])
    }

    fn request(method: &str, params: Value) -> Value {
        json!({ "jsonrpc": "2.0", "method": method, "id": "test", "params": params })
    }

    fn modern(method: &str, params: Value) -> Value {
        let mut msg = request(method, params);
        msg["params"]["_meta"] = json!({ (VERSION): MODERN, (CAPABILITIES): {} });
        msg
    }

    fn init(version: &str) -> Value {
        request(
            "initialize",
            json!({
                "protocolVersion": version, "capabilities": {},
                "clientInfo": { "name": "test", "version": "1" }
            }),
        )
    }

    fn notice() -> Value {
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
    }

    // Treat any unplanned dispatch as a failure, even if the eventual
    // protocol response happened to contain the expected error.
    fn send(p: &mut Protocol, msg: Value) -> Option<Value> {
        p.receive(msg.to_string().as_bytes(), |_, _| {
            panic!("unexpected desktop action")
        })
    }

    fn ask(p: &mut Protocol, msg: Value) -> Value {
        send(p, msg).expect("missing reply")
    }

    fn classic(version: &str) -> Protocol {
        let mut p = fixture();
        let reply = ask(&mut p, init(version));
        assert_eq!(reply["id"], "test");
        assert_eq!(reply["result"]["protocolVersion"], version);
        assert_eq!(reply["result"]["instructions"], p.guide);
        assert!(send(&mut p, notice()).is_none());
        p
    }

    #[test]
    fn invalid_json_and_envelopes_cannot_dispatch() {
        let mut p = classic(CLASSIC[0]);
        for bytes in [&b"{\n"[..], &[0xff], b"{}{}"] {
            let r = p.receive(bytes, |_, _| unreachable!()).unwrap();
            assert_eq!(r["error"]["code"], -32700);
            assert!(r["id"].is_null());
        }
        let call = request("tools/call", json!({ "name": "note" }));
        for broken in [
            Value::Null,
            json!(1),
            json!([]),
            json!([call]),
            json!({}),
            json!({"jsonrpc": "1.0", "method": "ping", "id": 1}),
            json!({"jsonrpc":"2.0","method":3,"id":"x"}),
        ] {
            assert_eq!(ask(&mut p, broken)["error"]["code"], -32600);
        }
        for id in [Value::Null, json!(1.5), json!({}), json!([]), json!(false)] {
            let mut msg = call.clone();
            msg["id"] = id;
            assert_eq!(ask(&mut p, msg)["error"]["code"], -32600);
        }
        assert!(send(
            &mut p,
            json!({
                "jsonrpc": "2.0", "method": "tools/call", "params": { "name": "note" }
            })
        )
        .is_none());
        assert!(send(&mut p, json!({"jsonrpc": "2.0", "method": "other"})).is_none());
        assert_eq!(
            ask(&mut p, request("other", json!({})))["error"]["code"],
            -32601
        );
    }

    #[test]
    fn classic_requires_handshake_in_order_and_valid_types() {
        let mut p = fixture();
        let call = request("tools/call", json!({"name": "note"}));
        assert!(send(&mut p, notice()).is_none());
        let mut malformed = init(CLASSIC[0]);
        malformed["params"]["clientInfo"]["version"] = 8.into();
        assert_eq!(ask(&mut p, malformed)["error"]["code"], -32602);
        assert!(ask(&mut p, call.clone())["error"].is_object());
        let r = ask(&mut p, init("2099-01-01"));
        assert_eq!(r["result"]["protocolVersion"], CLASSIC[0]);
        assert!(ask(&mut p, init(CLASSIC[0]))["error"].is_object());
        let mut malformed = notice();
        malformed["params"] = false.into();
        assert!(send(&mut p, malformed).is_none());
        assert!(ask(&mut p, request("notifications/initialized", json!({})))["error"].is_object());
        assert!(ask(&mut p, call)["error"].is_object());
        for version in CLASSIC {
            let mut p = classic(version);
            let ping = json!({"jsonrpc":"2.0", "id":0, "method":"ping"});
            assert_eq!(
                ask(&mut p, ping),
                json!({"jsonrpc":"2.0","id":0,"result":{}})
            );
            let r = ask(&mut p, request("tools/list", json!({})));
            assert_eq!(r["result"]["tools"], json!(p.tools));
        }
    }

    #[test]
    fn guide_is_the_only_readable_resource() {
        let mut p = classic(CLASSIC[0]);
        let list = ask(&mut p, request("resources/list", json!({})));
        assert_eq!(list["result"]["resources"][0]["uri"], GUIDE);
        let templates = ask(&mut p, request("resources/templates/list", json!({})));
        assert_eq!(templates["result"]["resourceTemplates"], json!([]));
        let r = ask(&mut p, request("resources/read", json!({"uri": GUIDE})));
        assert_eq!(r["result"]["contents"][0]["text"], p.guide);
        let other = json!({"uri": "file:///tmp/other"});
        assert_eq!(
            ask(&mut p, request("resources/read", other))["error"]["code"],
            -32002
        );
        let r = ask(
            &mut p,
            request("resources/list", json!({"cursor":"unexpected"})),
        );
        assert_eq!(r["error"]["code"], -32602);
    }

    #[test]
    fn known_tool_receives_only_arguments_and_reports_application_errors_as_text() {
        let mut p = classic(CLASSIC[0]);
        for params in [
            json!(null),
            json!([]),
            json!({}),
            json!({"name":1}),
            json!({"name":"note","arguments":null}),
            json!({"name":"note","arguments":[]}),
            json!({"name":"note","task":{}}),
            json!({"name":"note","_meta":42}),
            json!({"name":"other"}),
        ] {
            assert_eq!(
                ask(&mut p, request("tools/call", params))["error"]["code"],
                -32602
            );
        }
        let msg = request(
            "tools/call",
            json!({
                "name":"note", "arguments":{"text":"1\n2"}, "_meta":{"progressToken":7}
            }),
        );
        let r = p
            .receive(msg.to_string().as_bytes(), |name, args| {
                assert_eq!(name, "note");
                assert_eq!(args, json!({"text":"1\n2"}));
                Err("Cannot save\nTry again".into())
            })
            .unwrap();
        assert_eq!(
            r["result"],
            json!({
                "isError":true,"content":[{"type":"text","text":"Cannot save\nTry again"}]
            })
        );
        assert!(!r.to_string().contains('\n'));
    }

    #[test]
    fn modern_metadata_applies_to_one_request_even_after_discovery() {
        let mut p = fixture();
        let probe = modern("server/discover", json!({}));
        let r = ask(&mut p, probe.clone());
        assert_eq!(r["result"]["supportedVersions"][0], MODERN);
        assert_eq!(r["result"]["instructions"], p.guide);
        assert_eq!(r["result"]["resultType"], "complete");
        assert_eq!(r["result"]["cacheScope"], "private");
        assert_eq!(r["result"]["ttlMs"], 0);
        let call = modern("tools/call", json!({"name":"note"}));
        for key in [VERSION, CAPABILITIES, CLIENT] {
            let mut incomplete = call.clone();
            incomplete["params"]["_meta"][key] = Value::Null;
            assert_eq!(ask(&mut p, incomplete)["error"]["code"], -32602);
        }
        let mut future = call.clone();
        future["params"]["_meta"][VERSION] = "2099-01-01".into();
        let r = ask(&mut p, future);
        assert_eq!(r["error"]["code"], -32022);
        assert_eq!(r["error"]["data"]["supported"][0], MODERN);
        let r = p
            .receive(call.to_string().as_bytes(), |_, args| {
                assert_eq!(args, json!({}));
                Ok("saved".into())
            })
            .unwrap();
        assert_eq!(r["result"]["isError"], false);
        assert_eq!(r["result"]["resultType"], "complete");
        assert!(r["result"].get("ttlMs").is_none());
        let ordinary = request("tools/call", json!({"name":"note"}));
        assert!(ask(&mut p, ordinary)["error"].is_object());
        let unknown = modern("resources/read", json!({"uri":"aster://guide/suffix"}));
        assert_eq!(ask(&mut p, unknown)["error"]["code"], -32602);
    }

    #[test]
    fn modern_direct_call_runs_once_and_never_replays_a_followup() {
        let mut p = fixture();
        let mut call = modern("tools/call", json!({"name":"note"}));
        let mut dispatches = 0;
        // Discovery is optional. The complete envelope is enough to make
        // the first request, including when the ID is a large integer.
        call["id"] = u64::MAX.into();
        let r = p
            .receive(call.to_string().as_bytes(), |_, _| {
                dispatches += 1;
                Ok("saved".into())
            })
            .unwrap();
        assert_eq!(dispatches, 1);
        assert_eq!(r["id"], u64::MAX);
        assert_eq!(r["result"]["content"][0]["text"], "saved");
        for key in ["requestState", "inputResponses", "argument"] {
            let mut followup = call.clone();
            followup["params"][key] = json!({});
            assert_eq!(ask(&mut p, followup)["error"]["code"], -32602);
        }
        call.as_object_mut().unwrap().remove("id");
        assert!(send(&mut p, call).is_none());
    }

    #[test]
    fn march_batches_have_no_partial_execution_or_notification_replies() {
        let mut p = classic(BATCH_VERSION);
        let call = request("tools/call", json!({"name":"note"}));
        let mut second = call.clone();
        second["id"] = 2.into();
        let r = ask(&mut p, json!([call, second]));
        assert_eq!(r[0]["error"]["code"], -32602);
        assert_eq!(r[1]["error"]["code"], -32602);
        let oversized = Value::Array(vec![call; 17]);
        assert_eq!(ask(&mut p, oversized)["error"]["code"], -32600);
        assert!(send(&mut p, json!([notice()])).is_none());
        let batch = json!([notice(), {"jsonrpc":"2.0","id":1,"method":"ping"}, second]);
        let r = p
            .receive(batch.to_string().as_bytes(), |_, _| Ok("saved".into()))
            .unwrap();
        assert_eq!(r.as_array().unwrap().len(), 2);
        assert_eq!(r[1]["result"]["content"][0]["text"], "saved");
    }
}
