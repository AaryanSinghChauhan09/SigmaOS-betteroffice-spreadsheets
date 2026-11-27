#![forbid(unsafe_code)]
use clap::{Parser, Subcommand};
#[derive(Parser)]
#[command(name = "betteroffice-sheets", about = "SigmaOS BetterOffice spreadsheet")]
struct Cli { #[command(subcommand)] cmd: Commands }
#[derive(Subcommand)]
enum Commands { List, Status }
fn main() {
    let cli = Cli::parse();
    match cli.cmd {
        Commands::List   => println!("betteroffice-sheets: no entries configured."),
        Commands::Status => println!("betteroffice-sheets: ready."),
    }
}
