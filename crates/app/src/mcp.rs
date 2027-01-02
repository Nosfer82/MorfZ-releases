//! Lets AI agents use this program: the Model Context Protocol over stdin and stdout, one JSON message a line.
//! The same file is in every app; the master copy is `E:\projects\apps\mcp\mcp.rs`. What the tools do is in `agent.rs`.
use serde_json::{Value, json};
use std::{io::{BufRead, Write}, sync::{Arc, atomic::{AtomicUsize, Ordering}}, time::{Duration, Instant}};

/// What a tool may do to the user's things; the agent's program shows it to them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Does {
    /// Only looks.
    Reads,
    /// Makes or changes something, without taking anything away.
    Changes,
    /// Can remove or replace something.
    Removes,
}

pub struct Tool {
    pub name: &'static str,
    pub does: Does,
    pub about: &'static str,
    /// JSON Schema of the arguments.
    pub input: Value,
    pub open_world: bool,
}

impl Tool {
    #[allow(dead_code)]
    pub fn online(mut self) -> Self {
        self.open_world = true;
        self
    }
}

/// `args`: name, type, description; a "!" before the name makes it required. Types: string, integer, number, boolean, strings, integers.
pub fn tool(name: &'static str, does: Does, about: &'static str, args: &[(&str, &str, &str)]) -> Tool {
    let mut p = serde_json::Map::new();
    let mut need = vec![];
    for (n, kind, about) in args {
        let key = n.trim_start_matches('!');
        if key.len() < n.len() {
            need.push(key.to_string());
        }
        p.insert(key.into(), match *kind {
            "strings" => json!({"type": "array", "items": {"type": "string"}, "description": about}),
            "integers" => json!({"type": "array", "items": {"type": "integer"}, "description": about}),
            k => json!({"type": k, "description": about}),
        });
    }
    Tool { name, does, about, input: json!({"type": "object", "properties": p, "required": need, "additionalProperties": false}), open_world: false }
}

pub trait Agent: Send + Sync + 'static {
    const NAME: &'static str;
    /// How the tools belong together; the agent reads it once.
    const GUIDE: &'static str;
    fn tools(&self) -> Vec<Tool>;
    fn call(&self, tool: &str, args: &Value) -> Result<Value, String>;
    /// The agent is gone: stop what still runs.
    fn end(&self) {}
}

/// A wrong or misspelled argument is an error: a forgotten "confirm" must never pass in silence.
fn check(schema: &Value, args: &Value) -> Result<(), String> {
    let Some(given) = args.as_object() else { return Err("The arguments must be an object.".into()) };
    for n in schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        if given.get(n).is_none_or(Value::is_null) {
            return Err(format!("\"{n}\" is missing."));
        }
    }
    for (k, v) in given {
        let Some(s) = schema["properties"].get(k) else {
            let known: Vec<_> = schema["properties"].as_object().into_iter().flatten().map(|x| x.0.as_str()).collect();
            return Err(format!("There is no argument \"{k}\". Known: {}.", known.join(", ")));
        };
        let is = |kind: &Value, v: &Value| match kind.as_str() {
            Some("string") => v.is_string(),
            Some("integer") => v.is_i64() || v.is_u64(),
            Some("number") => v.is_number(),
            Some("boolean") => v.is_boolean(),
            Some("array") => v.is_array(),
            _ => true,
        };
        if !v.is_null() && !(is(&s["type"], v) && v.as_array().into_iter().flatten().all(|x| is(&s["items"]["type"], x))) {
            return Err(format!("\"{k}\" must be {}.", if s["type"] == "array" { format!("a list of {}s", s["items"]["type"].as_str().unwrap_or("")) } else { format!("a {}", s["type"].as_str().unwrap_or("")) }));
        }
    }
    Ok(())
}

fn listed(t: &Tool) -> Value {
    json!({"name": t.name, "description": t.about, "inputSchema": t.input, "annotations": {"readOnlyHint": t.does == Does::Reads, "destructiveHint": t.does == Does::Removes, "openWorldHint": t.open_world}})
}

fn answer<A: Agent>(a: &A, tools: &[Tool], method: &str, p: &Value) -> Result<Value, (i32, String)> {
    const KNOWN: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
    match method {
        "initialize" => {
            let v = p["protocolVersion"].as_str().filter(|v| KNOWN.contains(v)).unwrap_or(KNOWN[0]);
            Ok(json!({"protocolVersion": v, "capabilities": {"tools": {}}, "serverInfo": {"name": A::NAME, "version": env!("CARGO_PKG_VERSION")}, "instructions": A::GUIDE}))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tools.iter().map(listed).collect::<Vec<_>>()})),
        "tools/call" => {
            let name = p["name"].as_str().unwrap_or("");
            let t = tools.iter().find(|t| t.name == name).ok_or((-32602, format!("There is no tool \"{name}\".")))?;
            let none = json!({});
            let args = if p["arguments"].is_null() { &none } else { &p["arguments"] };
            // One tool that breaks must not take the others with it.
            let r = check(&t.input, args).and_then(|_| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| a.call(name, args))).unwrap_or(Err("This tool stopped because of an error of its own.".into())));
            Ok(match r {
                Ok(v) => json!({"content": [{"type": "text", "text": v.as_str().map_or_else(|| v.to_string(), str::to_string)}]}),
                Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
            })
        }
        m => Err((-32601, format!("Unknown method {m}"))),
    }
}

/// Works until the agent's program closes the line. Every call has its own thread, so a long one does not hold up the others.
pub fn run<A: Agent>(agent: A) {
    use std::io::Read;
    const MAX_LINE: u64 = 4 << 20;
    const MAX_BUSY: usize = 16;
    struct Busy(Arc<AtomicUsize>);
    impl Drop for Busy {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }
    let agent = Arc::new(agent);
    let tools = Arc::new(agent.tools());
    let busy = Arc::new(AtomicUsize::new(0));
    let stdin = std::io::stdin();
    let mut reader = std::io::BufReader::new(stdin.lock());
    loop {
        let mut buf = Vec::new();
        let n = match reader.by_ref().take(MAX_LINE + 1).read_until(b'\n', &mut buf) {
            Ok(n) => n,
            Err(_) => break,
        };
        if n == 0 {
            break;
        }
        if buf.len() as u64 > MAX_LINE && !buf.ends_with(b"\n") {
            // Drain the rest of the oversized line without keeping it in memory.
            let mut drop_buf = Vec::new();
            loop {
                drop_buf.clear();
                match reader.read_until(b'\n', &mut drop_buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) if drop_buf.ends_with(b"\n") => break,
                    Ok(_) => continue,
                }
            }
            send(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "Message too large."}}));
            continue;
        }
        let Ok(line) = std::str::from_utf8(&buf) else {
            send(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "This is not UTF-8."}}));
            continue;
        };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(q) = serde_json::from_str::<Value>(line.trim_start_matches('\u{feff}')) else {
            send(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "This is not JSON."}}));
            continue;
        };
        // A notice needs no answer.
        let (Some(id), Some(method)) = (q.get("id").filter(|i| !i.is_null()).cloned(), q["method"].as_str().map(str::to_string)) else { continue };
        if busy.load(Ordering::SeqCst) >= MAX_BUSY {
            send(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": "Too many requests at once."}}));
            continue;
        }
        let (a, t, b) = (agent.clone(), tools.clone(), busy.clone());
        busy.fetch_add(1, Ordering::SeqCst);
        std::thread::spawn(move || {
            let _guard = Busy(b);
            send(match answer(&*a, &t, &method, &q["params"]) {
                Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
                Err((code, message)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}),
            });
        });
    }
    agent.end();
    let end = Instant::now() + Duration::from_secs(5);
    while busy.load(Ordering::SeqCst) > 0 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
}
fn send(v: Value) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{v}").and_then(|_| o.flush());
}

/// Refuses UNC (`\\server\share`), device (`\\.\...`, `\\?\...`), relative, and `..` paths.
#[allow(dead_code)]
pub fn is_safe_path(p: &std::path::Path) -> bool {
    let raw = p.as_os_str().to_string_lossy();
    if raw.is_empty() || raw.starts_with(r"\\") || raw.starts_with("//") || !p.is_absolute() {
        return false;
    }
    if p.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return false;
    }
    #[cfg(windows)]
    {
        if !matches!(p.components().next(), Some(std::path::Component::Prefix(pre)) if matches!(pre.kind(), std::path::Prefix::Disk(_))) {
            return false;
        }
    }
    true
}

/// A path the agent gave. It has no folder of its own that the user knows, so only whole local paths count.
pub fn path(args: &Value, name: &str) -> Result<std::path::PathBuf, String> {
    let p = std::path::PathBuf::from(args[name].as_str().unwrap_or("").trim());
    if is_safe_path(&p) { Ok(p) } else { Err(format!("\"{name}\" must be a whole local path, such as C:\\Folder\\file.")) }
}
#[allow(dead_code)]
pub fn count(args: &Value, name: &str, usual: usize, most: usize) -> usize {
    args[name].as_u64().map_or(usual, |n| n as usize).clamp(1, most)
}
/// Bytes in words, beside the exact number.
#[allow(dead_code)]
pub fn size(b: u64) -> String {
    let (mut v, mut u) = (b as f64, 0);
    while v >= 1024.0 && u < 4 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 { format!("{b} B") } else { format!("{v:.1} {}", ["B", "KB", "MB", "GB", "TB"][u]) }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Toy;
    impl Agent for Toy {
        const NAME: &'static str = "Toy";
        const GUIDE: &'static str = "Say hello.";
        fn tools(&self) -> Vec<Tool> {
            vec![tool("greet", Does::Reads, "Greets.", &[("!name", "string", "Who"), ("times", "integer", "How often")]), tool("wipe", Does::Removes, "Wipes.", &[("ids", "strings", "Which")])]
        }
        fn call(&self, tool: &str, a: &Value) -> Result<Value, String> {
            if tool == "wipe" { panic!("broken") }
            Ok(json!({"hello": a["name"]}))
        }
    }
    fn ask(method: &str, p: Value) -> Result<Value, (i32, String)> {
        answer(&Toy, &Toy.tools(), method, &p)
    }
    #[test]
    fn speaks_the_protocol() {
        assert_eq!(ask("initialize", json!({"protocolVersion": "2025-06-18"})).unwrap()["protocolVersion"], "2025-06-18");
        assert_eq!(ask("initialize", json!({"protocolVersion": "1999-01-01"})).unwrap()["protocolVersion"], "2025-11-25");
        let l = ask("tools/list", Value::Null).unwrap();
        assert_eq!((&l["tools"][0]["annotations"]["readOnlyHint"], &l["tools"][1]["annotations"]["destructiveHint"]), (&json!(true), &json!(true)));
        assert_eq!(ask("no/such", Value::Null).unwrap_err().0, -32601);
        assert_eq!(ask("tools/call", json!({"name": "x"})).unwrap_err().0, -32602);
    }
    #[test]
    fn wrong_arguments_and_broken_tools_are_told() {
        let c = |n: &str, a: Value| { let r = ask("tools/call", json!({"name": n, "arguments": a})).unwrap(); (r["isError"] == true, r["content"][0]["text"].as_str().unwrap().to_string()) };
        assert_eq!(c("greet", json!({"name": "Νίκος"})), (false, r#"{"hello":"Νίκος"}"#.into()));
        assert!(c("greet", json!({})).1.contains("missing"));
        assert!(c("greet", json!({"name": "a", "tmes": 2})).1.contains("no argument"));
        assert!(c("greet", json!({"name": 5})).0 && c("wipe", json!({"ids": [1]})).0);
        assert!(c("wipe", json!({"ids": ["a"]})).1.contains("error of its own"));
    }
    #[test]
    fn only_whole_local_paths() {
        assert!(path(&json!({"p": r"C:\Folder\file.txt"}), "p").is_ok());
        for bad in [r"\\attacker\share\x", r"//attacker/share/x", r"\\.\PhysicalDrive0", r"\\?\C:\a", r"C:\a\..\b", r"relative\a", ""] {
            assert!(path(&json!({"p": bad}), "p").is_err(), "{bad}");
        }
    }
}
