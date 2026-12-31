//! The documentation site: the address of the page about each part of Clareza.

/// The site, ending in `/`. In English, the pages are at its root. The file
/// `version.json`, also there, has the number of the latest version.
pub const SITE: &str = "https://dglsdws.github.io/clareza-docs/";
/// The other languages of the site, each in a folder with its code.
const TRANSLATED: [&str; 1] = ["pt-BR"];

/// A page that the program opens, almost all of them from the Help button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Install,
    CameraAndViews,
    WalkAndFly,
    Selection,
    Section,
    Measurement,
    Colors,
    CheckAll,
    Ids,
    Rules,
    Integrity,
    Duplicates,
    Clashes,
    Issues,
    Revisions,
    Table,
    Editing,
    Panels,
    Scripts,
    Settings,
    Cleaning,
    Report,
}

impl Page {
    pub const ALL: [Self; 22] = [
        Self::Install,
        Self::CameraAndViews,
        Self::WalkAndFly,
        Self::Selection,
        Self::Section,
        Self::Measurement,
        Self::Colors,
        Self::CheckAll,
        Self::Ids,
        Self::Rules,
        Self::Integrity,
        Self::Duplicates,
        Self::Clashes,
        Self::Issues,
        Self::Revisions,
        Self::Table,
        Self::Editing,
        Self::Panels,
        Self::Scripts,
        Self::Settings,
        Self::Cleaning,
        Self::Report,
    ];

    /// Inside the site; the same in every language.
    pub fn path(self) -> &'static str {
        match self {
            Self::Install => "getting-started/install",
            Self::CameraAndViews => "home/camera-and-views",
            Self::WalkAndFly => "home/walk-and-fly",
            Self::Selection => "home/selection-and-visibility",
            Self::Section => "inspect/section",
            Self::Measurement => "inspect/measurement",
            Self::Colors => "inspect/colors",
            Self::CheckAll => "check/check-all",
            Self::Ids => "check/ids",
            Self::Rules => "check/rules",
            Self::Integrity => "check/integrity",
            Self::Duplicates => "check/duplicates",
            Self::Clashes => "coordinate/clashes",
            Self::Issues => "coordinate/issues",
            Self::Revisions => "coordinate/revisions",
            Self::Table => "data/table",
            Self::Editing => "data/editing",
            Self::Panels => "view/panels",
            Self::Scripts => "extensions/scripts",
            Self::Settings => "file/settings",
            Self::Cleaning => "data/cleaning",
            Self::Report => "check/report",
        }
    }

    /// Address in the language in use. One that the site does not have opens in
    /// English. `CLAREZA_DOCS` swaps the site, to see changes before publishing.
    pub fn address(self) -> String {
        let site = std::env::var("CLAREZA_DOCS");
        let site = site.as_deref().unwrap_or(SITE);
        self.address_in(site, clareza_i18n::language())
    }

    fn address_in(self, site: &str, language: Option<&str>) -> String {
        let site = site.trim_end_matches('/');
        let path = self.path();
        match language.filter(|l| TRANSLATED.contains(l)) {
            Some(folder) => format!("{site}/{folder}/{path}"),
            None => format!("{site}/{path}"),
        }
    }
}

#[cfg(test)]
#[path = "help_tests.rs"]
mod tests;
