//! Chaque langue fournit tous les textes.

#![allow(clippy::unwrap_used)]

use std::{collections::BTreeSet, path::Path};

use deep_belt::{
    content::{Content, Sources},
    texts::{LOCALES, load},
};
use simwright::content::Problem;

#[test]
fn every_language_is_complete() {
    let problems: Vec<String> = load()
        .unwrap()
        .problems()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_file_is_listed() {
    let files = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/locales")).unwrap();
    assert_eq!(files.count(), LOCALES.len());
}

/// Ce qu'attend un fichier de contenu est une phrase anglaise, qui sert aussi de clé de traduction.
#[test]
fn expected_phrases_are_translated() {
    let texts = load().unwrap();
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/content");
    let sources = Sources::read(Path::new(root)).unwrap();
    let mut seen = BTreeSet::new();
    // Remplacer chaque valeur par une mauvaise, l'une après l'autre, déclenche toutes les phrases.
    for kind in 0..7 {
        let files = |sources: &Sources| {
            [
                &sources.ships,
                &sources.systems,
                &sources.scenarios,
                &sources.engines,
                &sources.tanks,
                &sources.couches,
                &sources.robots,
            ][kind]
                .clone()
        };
        let text = files(&sources)[0].text.clone();
        for (index, line) in text.lines().enumerate() {
            let Some((name, _)) = line.split_once(" = ") else {
                continue;
            };
            for bad in ["[]", "{}", "-1", "\"space:nowhere\"", "9_000_000_000"] {
                let mut broken = sources.clone();
                let file = [
                    &mut broken.ships,
                    &mut broken.systems,
                    &mut broken.scenarios,
                    &mut broken.engines,
                    &mut broken.tanks,
                    &mut broken.couches,
                    &mut broken.robots,
                ];
                let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
                lines[index] = format!("{name} = {bad}");
                file.into_iter().nth(kind).unwrap()[0].text = lines.join("\n");
                for error in Content::load(&broken).err().unwrap_or_default() {
                    if let Problem::Expected(phrase) = error.problem {
                        seen.insert(phrase);
                    }
                }
            }
        }
    }
    assert!(seen.len() >= 17, "{seen:?}");
    for phrase in seen {
        let french = texts.text("fr", phrase, &[]);
        assert!(phrase == "1" || french != phrase, "{phrase}");
    }
}
