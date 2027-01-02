//! Lecture contrôlée d'un fichier TOML propre au jeu, avec les diagnostics du moteur.

use simwright::{
    content::{Diagnostic, Problem, SCHEMA_VERSION, reader::is_key},
    units::Mass,
};
use toml::de::{DeTable, DeValue};

use crate::content::Source;

/// Lit un fichier et rassemble ses erreurs.
pub(crate) struct Reader<'a> {
    source: &'a Source,
    errors: &'a mut Vec<Diagnostic>,
}

/// Une table, son chemin dans le fichier et sa ligne.
pub(crate) struct Fields<'t, 'i> {
    table: &'t DeTable<'i>,
    path: String,
    pub(crate) line: usize,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(source: &'a Source, errors: &'a mut Vec<Diagnostic>) -> Self {
        Self { source, errors }
    }

    pub(crate) fn parse(&mut self) -> Option<DeTable<'a>> {
        match DeTable::parse(&self.source.text) {
            Ok(table) => Some(table.into_inner()),
            Err(error) => {
                let line = self.line_at(error.span().map_or(0, |span| span.start));
                self.report(line, "", Problem::Syntax(error.message().to_owned()));
                None
            }
        }
    }

    /// Contrôle les champs de la racine et la version du format.
    pub(crate) fn root<'t, 'i>(&mut self, table: &'t DeTable<'i>, allowed: &[&str]) -> Fields<'t, 'i> {
        let fields = self.fields(table, String::new(), 1, allowed);
        self.read(&fields, "schema_version", "1", |value| {
            integer(value).filter(|version| *version == SCHEMA_VERSION)
        });
        fields
    }

    fn fields<'t, 'i>(
        &mut self,
        table: &'t DeTable<'i>,
        path: String,
        line: usize,
        allowed: &[&str],
    ) -> Fields<'t, 'i> {
        let fields = Fields { table, path, line };
        for (name, value) in table {
            let name = name.get_ref().as_ref();
            if !allowed.contains(&name) {
                self.report(
                    self.line_at(value.span().start),
                    &fields.at(name),
                    Problem::Unknown,
                );
            }
        }
        fields
    }

    /// Lit un champ obligatoire. Rend sa valeur et sa ligne.
    pub(crate) fn read<T>(
        &mut self,
        fields: &Fields<'_, '_>,
        name: &str,
        expected: &'static str,
        parse: impl FnOnce(&DeValue<'_>) -> Option<T>,
    ) -> Option<(T, usize)> {
        let Some((value, offset)) = fields.get(name) else {
            self.report(fields.line, &fields.at(name), Problem::Missing);
            return None;
        };
        let line = self.line_at(offset);
        let parsed = parse(value);
        if parsed.is_none() {
            self.report(line, &fields.at(name), Problem::Expected(expected));
        }
        Some((parsed?, line))
    }

    /// Lit une liste obligatoire de tables.
    pub(crate) fn list<'t, 'i>(
        &mut self,
        fields: &Fields<'t, 'i>,
        name: &str,
        allowed: &[&str],
    ) -> Vec<Fields<'t, 'i>> {
        let Some((value, offset)) = fields.get(name) else {
            self.report(fields.line, &fields.at(name), Problem::Missing);
            return Vec::new();
        };
        let Some(items) = value.as_array() else {
            self.report(
                self.line_at(offset),
                &fields.at(name),
                Problem::Expected("a list"),
            );
            return Vec::new();
        };
        let mut found = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let path = format!("{}[{index}]", fields.at(name));
            let line = self.line_at(item.span().start);
            match item.get_ref().as_table() {
                Some(table) => found.push(self.fields(table, path, line, allowed)),
                None => self.report(line, &path, Problem::Expected("a table")),
            }
        }
        found
    }

    /// Lit une table obligatoire.
    pub(crate) fn table<'t, 'i>(
        &mut self,
        fields: &Fields<'t, 'i>,
        name: &str,
        allowed: &[&str],
    ) -> Option<Fields<'t, 'i>> {
        let Some((value, offset)) = fields.get(name) else {
            self.report(fields.line, &fields.at(name), Problem::Missing);
            return None;
        };
        let (line, path) = (self.line_at(offset), fields.at(name));
        let Some(table) = value.as_table() else {
            self.report(line, &path, Problem::Expected("a table"));
            return None;
        };
        Some(self.fields(table, path, line, allowed))
    }

    pub(crate) fn report(&mut self, line: usize, path: &str, problem: Problem) {
        self.errors.push(Diagnostic {
            file: self.source.name.clone(),
            line,
            path: path.to_owned(),
            problem,
        });
    }

    fn line_at(&self, offset: usize) -> usize {
        1 + self
            .source
            .text
            .bytes()
            .take(offset)
            .filter(|byte| *byte == b'\n')
            .count()
    }
}

impl<'t, 'i> Fields<'t, 'i> {
    /// Chemin d'un champ de cette table.
    pub(crate) fn at(&self, name: &str) -> String {
        if self.path.is_empty() {
            name.to_owned()
        } else {
            format!("{}.{name}", self.path)
        }
    }

    pub(crate) fn get(&self, name: &str) -> Option<(&'t DeValue<'i>, usize)> {
        self.table
            .iter()
            .find(|(key, _)| key.get_ref() == name)
            .map(|(_, value)| (value.get_ref(), value.span().start))
    }
}

/// Nombre entier, zéro compris.
pub(crate) fn integer(value: &DeValue<'_>) -> Option<u64> {
    let integer = value.as_integer()?;
    u64::from_str_radix(integer.as_str(), integer.radix()).ok()
}

/// Nombre entier strictement positif.
pub(crate) fn positive(value: &DeValue<'_>) -> Option<u64> {
    integer(value).filter(|number| *number > 0)
}

/// Trois nombres entiers, positifs ou négatifs.
pub(crate) fn vector(value: &DeValue<'_>) -> Option<[i64; 3]> {
    let numbers: Option<Vec<i64>> = value
        .as_array()?
        .iter()
        .map(|item| {
            let integer = item.get_ref().as_integer()?;
            i64::from_str_radix(integer.as_str(), integer.radix()).ok()
        })
        .collect();
    numbers?.try_into().ok()
}

/// Masse écrite en kilogrammes entiers, zéro compris.
pub(crate) fn kilograms(value: &DeValue<'_>) -> Option<Mass> {
    integer(value).and_then(Mass::from_kilograms)
}

/// Identifiant `espace:nom`, en minuscules ASCII, chiffres et soulignements.
pub(crate) fn key(value: &DeValue<'_>) -> Option<String> {
    value.as_str().filter(|text| is_key(text)).map(str::to_owned)
}
