use anyhow::Result;
use asset_library::{config, server};
use clap::Parser;

/// 素材庫：在本機瀏覽、搜尋與整理圖片、影音、設計檔。
#[derive(Parser)]
#[command(version)]
struct Cli {
    #[command(flatten)]
    options: config::Options,
}

fn main() -> Result<()> {
    server::serve(config::Config::from_options(Cli::parse().options)?)
}
