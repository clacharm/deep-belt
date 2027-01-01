use std::process::ExitCode;

use clap::Parser;

#[derive(Parser)]
#[command(
    version,
    about = "Estime un trajet avec retournement à mi-distance, hors gravité."
)]
struct Arguments {
    /// Distance en kilomètres
    distance_km: f64,
    /// Accélération en multiples de la gravité standard
    #[arg(long, default_value_t = 0.1)]
    gravite: f64,
}

fn main() -> ExitCode {
    let args = Arguments::parse();
    match deep_belt::navigation::transfer(args.distance_km * 1000.0, args.gravite * 9.80665) {
        Ok((seconds, peak)) => {
            println!(
                "Durée : {:.2} h | Vitesse maximale : {:.2} km/s",
                seconds / 3600.0,
                peak / 1000.0
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Erreur : {error}");
            ExitCode::FAILURE
        }
    }
}
