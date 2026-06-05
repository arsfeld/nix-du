use clap::Parser;

#[derive(Parser, Debug)]
#[command(name = "nix-ncdu", about = "ncdu-like TUI for Nix store derivation sizes")]
pub struct Args {
    /// Start browsing from this store path instead of the derivation index
    #[arg(value_name = "PATH")]
    pub root: Option<String>,
}
