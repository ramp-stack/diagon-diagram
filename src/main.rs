use std::process::ExitCode;

mod analysis;
mod cli;
use cli::Cli;
mod graph;
mod render;

fn main() -> ExitCode { Cli::run() }
