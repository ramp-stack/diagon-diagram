use serde_json::Value;
use std::env;
use std::error::Error;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use crate::analysis::Analysis;
use crate::graph::Target;
use crate::render::Render;

pub struct Cli;

impl Cli {
    pub fn run() -> ExitCode {
        match Self::execute() {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("cargo diagram: {error}");
                ExitCode::FAILURE
            }
        }
    }

    fn execute() -> Result<(), Box<dyn Error>> {
        let mut args = env::args_os().skip(1).peekable();
        if args.peek().is_some_and(|arg| arg == "diagram") { args.next(); }
        if let Some(option) = args.next() {
            match option.to_str() {
                Some("--help" | "-h") => {
                    println!("cargo diagram");
                    println!("Generate a workspace diagram from Rust library and binary targets.");
                    println!("Requires rust-analyzer.");
                    println!("With rustup, run: rustup component add rust-analyzer");
                    println!("Open target/diagram/index.html or use the standalone diagram.svg.");
                    return Ok(());
                }
                Some("--version" | "-V") => {
                    println!("cargo diagram {}", env!("CARGO_PKG_VERSION"));
                    return Ok(());
                }
                _ => return Err(format!("unknown option {option:?}. Use --help for usage.").into()),
            }
        }
        let metadata = Self::metadata()?;
        let root_str = metadata["workspace_root"].as_str().ok_or("missing Cargo workspace root")?;
        let root = Path::new(root_str);
        let target_dir = metadata["target_directory"].as_str()
            .ok_or("missing Cargo target directory")?;
        let destination = Path::new(target_dir).join("diagram");
        let targets = Self::targets(&metadata)?;
        eprintln!("Reading Rust definitions and resolving calls in {}…", root.display());
        let graph = Analysis::read(root, &targets)?;
        let title = root.file_name().unwrap_or(root.as_os_str()).to_string_lossy();
        let svg = Render::svg(&title, &graph);
        let html = Render::html(&title, &svg);
        Self::publish(&destination, &svg, &html)?;
        println!("{} boxes, {} arrows", graph.nodes.len(), graph.arrows().count());
        println!("{}", destination.join("index.html").display());
        println!("{}", destination.join("diagram.svg").display());
        Ok(())
    }

    fn metadata() -> Result<Value, Box<dyn Error>> {
        let mut child = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
            .args(["metadata", "--format-version", "1", "--no-deps"])
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn()?;
        let limit = 64 * 1024 * 1024;
        let mut bytes = Vec::new();
        let read = child.stdout.take().unwrap().take(limit + 1).read_to_end(&mut bytes);
        let error = match read {
            Ok(size) if size as u64 > limit => {
                Some("cargo metadata exceeded the 64 MiB limit".into())
            }
            Err(error) => Some(format!("could not read cargo metadata: {error}")),
            Ok(_) => None,
        };
        if let Some(error) = error {
            let _ = child.kill();
            child.wait()?;
            return Err(error.into());
        }
        let status = child.wait()?;
        if !status.success() { return Err(format!("cargo metadata failed with {status}").into()); }
        Ok(serde_json::from_slice(&bytes)?)
    }

    fn targets(metadata: &Value) -> Result<Vec<Target>, Box<dyn Error>> {
        let mut targets = Vec::new();
        for package in metadata["packages"].as_array().ok_or("missing Cargo packages")? {
            for target in package["targets"].as_array().ok_or("missing Cargo targets")? {
                let kinds = target["kind"].as_array().ok_or("missing Cargo target kind")?;
                let library = kinds.iter().filter_map(Value::as_str).any(|kind| {
                    matches!(kind, "lib" | "rlib" | "dylib" | "cdylib" | "staticlib" | "proc-macro")
                });
                if !library && !kinds.iter().any(|kind| kind == "bin") { continue; }
                let name = target["name"].as_str().ok_or("missing Cargo target name")?.to_owned();
                let path_str = target["src_path"].as_str().ok_or("missing Cargo source path")?;
                let path = PathBuf::from(path_str);
                targets.push(Target { name, path, library });
            }
        }
        Ok(targets)
    }

    fn publish(directory: &Path, svg: &str, html: &str) -> io::Result<()> {
        fs::create_dir_all(directory)?;
        let lock = File::options().write(true).read(true).create(true).truncate(false)
            .open(directory.join(".write-lock"))?;
        lock.lock()?;
        for (name, content) in [("diagram.svg", svg), ("index.html", html)] {
            let staging = directory.join(format!(".{name}.tmp"));
            fs::write(&staging, content)?;
            fs::rename(staging, directory.join(name))?;
        }
        Ok(())
    }
}
