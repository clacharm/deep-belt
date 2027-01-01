//! Textes du jeu. Les fichiers de langue sont dans `locales/`.

use simwright::{
    content,
    localization::{Error, Translations},
};

/// Une ligne par langue. Le premier fichier est la référence.
pub const LOCALES: &[&str] = &[
    include_str!("../locales/en.toml"),
    include_str!("../locales/fr.toml"),
];

/// Langue affichée quand celle de l'utilisateur n'existe pas.
pub const REFERENCE: &str = "en";

/// Traduit une erreur de contenu, avec son fichier, sa ligne et son champ.
#[must_use]
pub fn diagnostic(texts: &Translations, language: &str, error: &content::Diagnostic) -> String {
    error.translate(|key, arguments| texts.text(language, key, arguments))
}

/// Lit les fichiers de langue inclus dans le programme, et ceux du moteur.
///
/// # Errors
/// Refuse un fichier de langue invalide. Un test le vérifie avant publication.
pub fn load() -> Result<Translations, Error> {
    Translations::new(REFERENCE, LOCALES.iter().chain(content::LOCALES).copied())
}
