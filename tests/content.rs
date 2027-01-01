//! Contenus livrés, erreurs signalées et changement de soute sans recompilation.
#![allow(clippy::unwrap_used)]

use std::{fs, path::Path, process::Command};

use deep_belt::{
    content::{Content, Source, Sources},
    texts,
};
use simwright::units::Mass;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/content");
const SHIP: &str = "schema_version = 1\nid = \"space:ecope\"\ncargo_capacity_kg = 20000\ndry_mass_kg = 30000\nthrust_n = 5000\n";

fn source(name: &str, text: &str) -> Source {
    Source {
        name: name.to_owned(),
        text: text.to_owned(),
    }
}

fn errors(materials: &[(&str, &str)], ships: &[(&str, &str)]) -> Vec<String> {
    let all = |files: &[(&str, &str)]| files.iter().map(|(name, text)| source(name, text)).collect();
    let sources = Sources {
        materials: all(materials),
        ships: all(ships),
        ..Sources::default()
    };
    let errors = Content::load(&sources).unwrap_err();
    errors.iter().map(ToString::to_string).collect()
}

#[test]
fn shipped_content_is_valid_and_named() {
    let content = Content::load(&Sources::read(Path::new(ROOT)).unwrap()).unwrap();
    assert_eq!(content.materials().count(), 12);
    assert_eq!(
        content.ship("space:ecope").unwrap().cargo_capacity,
        Mass::from_kilograms(20_000).unwrap()
    );
    let texts = texts::load().unwrap();
    let keys = content
        .materials()
        .map(|material| &material.key)
        .chain(content.ships().map(|ship| &ship.key))
        .chain(content.scenarios().map(|scenario| &scenario.key))
        .chain(
            content
                .systems()
                .flat_map(|system| system.bodies.iter().map(|body| &body.key)),
        );
    for key in keys {
        for language in texts.languages() {
            assert!(
                !texts.text(language, key, &[]).contains(key.as_str()),
                "{language}: {key}"
            );
        }
    }
}

#[test]
fn ship_errors_give_their_place() {
    for (text, expected) in [
        (SHIP.replace("20000", "-20"), "s.toml:3: cargo_capacity_kg"),
        (SHIP.replace("20000", "0"), "s.toml:3: cargo_capacity_kg"),
        (SHIP.replace("20000", "20.5"), "s.toml:3: cargo_capacity_kg"),
        // Trop grand pour une masse du moteur.
        (
            SHIP.replace("20000", "9000000000000000000"),
            "s.toml:3: cargo_capacity_kg",
        ),
        // Mauvaise unité : champ inconnu, et champ attendu absent.
        (
            SHIP.replace("_kg = 20000", "_t = 20"),
            "s.toml:3: cargo_capacity_t",
        ),
        (SHIP.replace("space:ecope", "Ecope"), "s.toml:2: id"),
        (SHIP.replace("= 30000", "= 0"), "s.toml:4: dry_mass_kg"),
        (SHIP.replace("= 5000", "= -1"), "s.toml:5: thrust_n"),
        (
            SHIP.replace("version = 1", "version = 2"),
            "s.toml:1: schema_version",
        ),
        (SHIP.replace("id = ", "id "), "s.toml:2"),
        (String::new(), "s.toml:1: schema_version"),
    ] {
        let found = errors(&[], &[("s.toml", &text)]);
        assert!(found[0].starts_with(expected), "{expected} / {found:?}");
    }
    assert_eq!(errors(&[], &[("s.toml", "")]).len(), 5);
}

#[test]
fn duplicates_are_refused_and_all_errors_come_together() {
    let ore = "schema_version = 1\n[[resources]]\nid = \"space:ice\"\nunit = \"kilogram\"\nquantum_mg = 1_000_000\n";
    let found = errors(
        &[("a.toml", ore), ("b.toml", ore)],
        &[("s.toml", SHIP), ("t.toml", SHIP)],
    );
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("b.toml:"), "{found:?}");
    assert!(
        found[1].starts_with("t.toml:2: id") && found[1].contains("s.toml:2"),
        "{found:?}"
    );
}

/// Le même exécutable lit une autre capacité après modification du fichier.
#[test]
fn hold_changes_without_recompiling() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("content");
    for kind in ["materials", "ships", "systems", "scenarios"] {
        fs::create_dir_all(root.join(kind)).unwrap();
    }
    fs::copy(
        Path::new(ROOT).join("materials/raw.toml"),
        root.join("materials/raw.toml"),
    )
    .unwrap();
    let run = |ship: &str| {
        fs::write(root.join("ships/ecope.toml"), ship).unwrap();
        Command::new(env!("CARGO_BIN_EXE_deep-belt"))
            .args(["validate", "--lang", "fr"])
            .arg(&root)
            .output()
            .unwrap()
    };
    for capacity in ["20000", "35000"] {
        let output = run(&SHIP.replace("20000", capacity));
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(output.status.success());
        assert!(
            text.contains(&format!("Vaisseau : L’Écope, soute de {capacity} kg")),
            "{text}"
        );
        assert!(text.contains("Minerai de fer"), "{text}");
    }
    let refused = run(&SHIP.replace("20000", "-20"));
    assert!(!refused.status.success() && refused.stdout.is_empty());
    let text = String::from_utf8(refused.stderr).unwrap();
    assert!(
        text.starts_with("Erreur : ")
            && text.contains("ecope.toml:3: cargo_capacity_kg: ")
            && text.contains("un nombre entier positif de kilogrammes"),
        "{text}"
    );
}

#[test]
fn missing_folder_is_reported() {
    let output = Command::new(env!("CARGO_BIN_EXE_deep-belt"))
        .args(["validate", "does-not-exist", "--lang", "en"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("does-not-exist")
    );
}
