use serde_json::{Value, json};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use super::discovery::Module;

pub struct Analyzer {
    child: Child,
    outgoing: Sender<Value>,
    incoming: Receiver<io::Result<Value>>,
    folder: Value,
    next_id: u64,
}

impl Analyzer {
    pub fn start(root: &Path, modules: &[Module]) -> io::Result<Self> {
        let root = root.canonicalize()?;
        let uri = Self::uri(&root)?;
        let name = root.file_name().and_then(|s| s.to_str()).unwrap_or("/");
        let folder = json!({"uri": uri, "name": name});
        let mut child = Command::new(Self::executable(&root)).current_dir(&root)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn()?;
        let stdout = child.stdout.take().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let (send, incoming) = mpsc::channel();
        let (outgoing, writes) = mpsc::channel::<Value>();
        let errors = send.clone();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let message = Self::read_message(&mut reader);
                let failed = message.is_err();
                if send.send(message).is_err() || failed { break }
            }
        });
        thread::spawn(move || {
            for message in writes {
                let bytes = message.to_string();
                let result = write!(stdin, "Content-Length: {}\r\n\r\n", bytes.len())
                    .and_then(|()| stdin.write_all(bytes.as_bytes())).and_then(|()| stdin.flush());
                if let Err(error) = result {
                    let _ = errors.send(Err(error));
                    break;
                }
            }
        });
        let mut server = Self {
            child, outgoing, incoming, folder, next_id: 0,
        };
        let deadline = Instant::now() + Duration::from_secs(180);
        let initialize = json!({
            "processId": std::process::id(), "rootUri": uri, "workspaceFolders": [&server.folder],
            "capabilities": {
                "general": {"positionEncodings": ["utf-8"]},
                "experimental": {"serverStatusNotification": true},
                "workspace": {"workspaceFolders": true},
                "textDocument": {"definition": {"linkSupport": true}}
            },
            "initializationOptions": {"checkOnSave": false}
        });
        let result = server.request("initialize", &initialize, deadline)?;
        if result["capabilities"]["positionEncoding"] != "utf-8" {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "LSP positionEncoding"));
        }
        server.send(json!({"jsonrpc":"2.0","method":"initialized","params":{}}))?;
        let mut open = HashSet::new();
        for module in modules {
            if open.insert(&module.path) {
                let document = json!({
                    "uri": Self::uri(&module.path)?, "languageId": "rust",
                    "version": 1, "text": &*module.source
                });
                server.send(json!({
                    "jsonrpc": "2.0", "method": "textDocument/didOpen",
                    "params": {"textDocument": document}
                }))?;
            }
        }
        loop {
            let message = server.receive(deadline)?;
            if message["method"] == "experimental/serverStatus"
                && message["params"]["quiescent"] == true {
                let status = &message["params"];
                if status["health"] == "error" { return Err(io::Error::other(status.to_string())) }
                break;
            }
        }
        Ok(server)
    }

    pub fn definition(&mut self, path: &Path, line: usize, column: usize) -> io::Result<Option<(PathBuf, usize, usize)>> {
        let params = json!({
            "textDocument":{"uri":Self::uri(path)?}, "position":{"line":line,"character":column}
        });
        let deadline = Instant::now() + Duration::from_secs(30);
        let result = self.request("textDocument/definition", &params, deadline)?;
        let locations = result.as_array().map(Vec::as_slice)
            .unwrap_or(std::slice::from_ref(&result));
        let mut found = None;
        for location in locations {
            let uri = location.get("targetUri").or(location.get("uri"));
            let Some(uri) = uri.and_then(Value::as_str) else { continue };
            let Some(path) = Self::path(uri)? else { continue };
            let range = location.get("targetSelectionRange").unwrap_or(&location["range"]);
            let position = &range["start"];
            let location = (
                path.canonicalize().unwrap_or(path),
                position["line"].as_u64().ok_or(io::ErrorKind::InvalidData)? as usize,
                position["character"].as_u64().ok_or(io::ErrorKind::InvalidData)? as usize,
            );
            if found.as_ref().is_some_and(|previous| previous != &location) { return Ok(None) }
            found = Some(location);
        }
        Ok(found)
    }

    fn executable(root: &Path) -> PathBuf {
        // Resolve the binary separately from Cargo's choice of toolchain in the analyzed workspace.
        let stable = ["which", "--toolchain", "stable", "rust-analyzer"];
        for args in [&["which", "rust-analyzer"][..], &stable] {
            if let Ok(output) = Command::new("rustup").args(args).current_dir(root).output()
                && output.status.success()
                && let Ok(path) = std::str::from_utf8(&output.stdout) {
                return PathBuf::from(path.trim());
            }
        }
        "rust-analyzer".into()
    }

    fn uri(path: &Path) -> io::Result<String> {
        let path = path.to_str().ok_or(io::ErrorKind::InvalidInput)?;
        let mut path = path.replace(std::path::MAIN_SEPARATOR, "/");
        if std::path::MAIN_SEPARATOR == '\\' {
            if let Some(unc) = path.strip_prefix("//?/UNC/") { path = format!("//{unc}") }
            else if let Some(drive) = path.strip_prefix("//?/") { path = drive.to_owned() }
        }
        let mut uri = String::from("file://");
        if let Some(unc) = path.strip_prefix("//") { path = unc.to_owned() }
        else if !path.starts_with('/') { uri.push('/') }
        for byte in path.bytes() {
            if byte.is_ascii_alphanumeric() || b"/:-._~".contains(&byte) {
                uri.push(char::from(byte));
            } else { write!(uri, "%{byte:02X}").unwrap() }
        }
        Ok(uri)
    }

    fn path(uri: &str) -> io::Result<Option<PathBuf>> {
        let Some(path) = uri.strip_prefix("file://") else { return Ok(None) };
        let path = if let Some(local) = path.strip_prefix("localhost/") { format!("/{local}") }
            else if path.starts_with('/') { path.to_owned() }
            else if std::path::MAIN_SEPARATOR == '\\' { format!("//{path}") }
            else { return Ok(None) };
        let mut bytes = path.bytes();
        let mut decoded = Vec::new();
        while let Some(byte) = bytes.next() {
            if byte == b'%' {
                let mut digit = || bytes.next().and_then(|c| char::from(c).to_digit(16))
                    .ok_or(io::ErrorKind::InvalidData);
                decoded.push((digit()? * 16 + digit()?) as u8);
            } else { decoded.push(byte) }
        }
        let path = String::from_utf8(decoded).map_err(io::Error::other)?;
        let path = if std::path::MAIN_SEPARATOR == '\\' && path.as_bytes().get(2) == Some(&b':') {
            &path[1..]
        } else { &path };
        Ok(Some(PathBuf::from(path)))
    }

    fn read_message(reader: &mut BufReader<ChildStdout>) -> io::Result<Value> {
        let mut length = None;
        let mut headers = reader.by_ref().take(8192);
        loop {
            let mut line = String::new();
            if headers.read_line(&mut line)? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            if line.trim().is_empty() { break }
            if let Some((key, value)) = line.split_once(':')
                && key.eq_ignore_ascii_case("Content-Length") {
                length = Some(value.trim().parse::<usize>().map_err(io::Error::other)?);
            }
        }
        let size = length.filter(|size| *size <= 64 * 1024 * 1024)
            .ok_or(io::ErrorKind::InvalidData)?;
        let mut bytes = vec![0; size];
        reader.read_exact(&mut bytes)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    fn send(&self, message: Value) -> io::Result<()> {
        self.outgoing.send(message).map_err(|_| io::ErrorKind::BrokenPipe.into())
    }

    fn receive(&self, deadline: Instant) -> io::Result<Value> {
        let remaining = deadline.checked_duration_since(Instant::now())
            .ok_or(io::ErrorKind::TimedOut)?;
        let message = self.incoming.recv_timeout(remaining).map_err(|e| match e {
            RecvTimeoutError::Timeout => io::ErrorKind::TimedOut,
            RecvTimeoutError::Disconnected => io::ErrorKind::BrokenPipe,
        })??;
        if let (Some(method), Some(id)) = (message["method"].as_str(), message.get("id")) {
            let result = match method {
                "workspace/workspaceFolders" => json!([&self.folder]),
                "workspace/configuration" => {
                    let items = message["params"]["items"].as_array()
                        .ok_or(io::ErrorKind::InvalidData)?;
                    items.iter().map(|item| match item["section"].as_str() {
                        Some("rust-analyzer") => json!({"checkOnSave":false}),
                        Some("rust-analyzer.checkOnSave") => json!(false),
                        _ => Value::Null,
                    }).collect()
                }
                "window/workDoneProgress/create" | "client/registerCapability"
                | "client/unregisterCapability" | "window/showMessageRequest" => Value::Null,
                _ => {
                    self.send(json!({
                        "jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":method}
                    }))?;
                    return Ok(message);
                }
            };
            self.send(json!({"jsonrpc":"2.0","id":id,"result":result}))?;
        }
        Ok(message)
    }

    fn request(&mut self, method: &str, params: &Value, deadline: Instant) -> io::Result<Value> {
        loop {
            self.next_id += 1;
            self.send(json!({"jsonrpc":"2.0","id":self.next_id,"method":method,"params":params}))?;
            loop {
                let message = self.receive(deadline)?;
                if message.get("method").is_some() || message["id"] != self.next_id { continue }
                if let Some(error) = message.get("error") {
                    if matches!(error["code"].as_i64(), Some(-32801 | -32802)) { break }
                    return Err(io::Error::other(error.to_string()));
                }
                return message.get("result").cloned().ok_or(io::ErrorKind::InvalidData.into());
            }
        }
    }
}

impl Drop for Analyzer {
    fn drop(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(2);
        if self.request("shutdown", &Value::Null, deadline).is_ok() {
            let _ = self.send(json!({"jsonrpc":"2.0","method":"exit"}));
            while Instant::now() < deadline {
                if self.child.try_wait().is_ok_and(|s| s.is_some()) { return }
                thread::sleep(Duration::from_millis(10));
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
