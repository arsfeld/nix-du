mod cli;
mod format;
mod graph;
mod progress;
mod store;
mod tree;
mod ui;

use anyhow::Result;
use clap::Parser;

fn main() -> Result<()> {
    let args = cli::Args::parse();
    ui::run(args)
}
