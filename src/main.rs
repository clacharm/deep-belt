use std::process::ExitCode;

use clap::{Arg, ArgAction, CommandFactory, FromArgMatches, Parser};
use deep_belt::{navigation::transfer, texts};
use simwright::localization::requested_language;

// Les textes de l'aide viennent de `locales/`, clés `help.<nom du champ>`.
#[derive(Parser)]
#[command(version)]
struct Arguments {
    #[arg(value_name = "KM")]
    distance: f64,
    #[arg(long, visible_alias = "gravite", value_name = "G", default_value_t = 0.1)]
    gravity: f64,
    #[arg(long, value_name = "CODE")]
    lang: Option<String>,
}

/// Remplace les textes de l'aide par ceux de la langue choisie.
fn localized(command: clap::Command, say: impl Fn(&str) -> String) -> clap::Command {
    let template = format!(
        "{{about}}\n\n{} {{usage}}\n\n{}\n{{positionals}}\n\n{}\n{{options}}",
        say("help.usage"),
        say("help.arguments"),
        say("help.options")
    );
    command
        .about(say("help.about"))
        .help_template(template)
        .disable_help_flag(true)
        .disable_version_flag(true)
        .arg(Arg::new("help").short('h').long("help").action(ArgAction::Help))
        .arg(
            Arg::new("version")
                .short('V')
                .long("version")
                .action(ArgAction::Version),
        )
        .mut_args(|argument| {
            let key = format!("help.{}", argument.get_id());
            argument.help(say(&key))
        })
}

fn main() -> ExitCode {
    let texts = match texts::load() {
        Ok(texts) => texts,
        Err(error) => {
            eprintln!("locales: {error}");
            return ExitCode::FAILURE;
        }
    };
    let request = requested_language(std::env::args(), |name| std::env::var(name).ok());
    let language = texts.choose(&request);
    let matches = localized(Arguments::command(), |key| texts.text(language, key, &[])).get_matches();
    let args = Arguments::from_arg_matches(&matches).unwrap_or_else(|error| error.exit());
    match transfer(args.distance * 1000.0, args.gravity * 9.80665) {
        Ok((seconds, peak)) => {
            let hours = format!("{:.2}", seconds / 3600.0);
            let speed = format!("{:.2}", peak / 1000.0);
            println!(
                "{}",
                texts.text(language, "flight.result", &[("hours", &hours), ("speed", &speed)])
            );
            ExitCode::SUCCESS
        }
        Err(_) => {
            eprintln!("{}", texts.text(language, "flight.invalid", &[]));
            ExitCode::FAILURE
        }
    }
}
