use rust_sc2::SC2Result;

fn main() -> SC2Result<()> {
    let cli = rusc2::Cli::parse_from_env().unwrap_or_else(|e| {
        eprintln!("error: {e}");
        std::process::exit(2);
    });
    rusc2::run_batch(&cli)
}
