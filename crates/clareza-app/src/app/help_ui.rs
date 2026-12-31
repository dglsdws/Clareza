//! The Help button: opens, in the browser, the page of the site about the tab
//! in use.

use std::path::Path;

use clareza_core::help::Page;

use super::report_ui::open_file;
use super::{ClarezaApp, RibbonTab};
use crate::colorize::ColorMode;
use crate::dock::Pane;
use crate::measure::MeasureMode;
use crate::section::SectionMode;

impl ClarezaApp {
    pub(super) fn open_help(&self) {
        open_file(Path::new(&self.help_page().address()));
    }

    /// Of the open window or of what is in use in the tab; with nothing, the
    /// first page of the tab.
    pub(super) fn help_page(&self) -> Page {
        let windows = [
            (self.settings.open, Page::Settings),
            (self.clean.open, Page::Cleaning),
            (self.report.open, Page::Report),
        ];
        if let Some((_, page)) = windows.into_iter().find(|(open, _)| *open) {
            return page;
        }
        let open = |panes: &[(Pane, Page)], first: Page| {
            let found = panes.iter().find(|(p, _)| self.pane_visible(*p));
            found.map_or(first, |(_, page)| *page)
        };
        match self.ribbon_tab {
            RibbonTab::Home if self.walking() || self.walker.placing => Page::WalkAndFly,
            RibbonTab::Home => open(
                &[(Pane::SelectionSets, Page::Selection)],
                Page::CameraAndViews,
            ),
            RibbonTab::Inspect if self.project.measure.mode != MeasureMode::Off => {
                Page::Measurement
            }
            RibbonTab::Inspect if self.project.section.mode != SectionMode::Off => Page::Section,
            RibbonTab::Inspect if self.inspect_colors() => Page::Colors,
            RibbonTab::Inspect => Page::Section,
            RibbonTab::Verify if self.pane_visible(Pane::Clashes) && self.showing_duplicates() => {
                Page::Duplicates
            }
            RibbonTab::Verify => open(
                &[
                    (Pane::Ids, Page::Ids),
                    (Pane::Rules, Page::Rules),
                    (Pane::Integrity, Page::Integrity),
                ],
                Page::CheckAll,
            ),
            RibbonTab::Coordinate => open(
                &[
                    (Pane::Issues, Page::Issues),
                    (Pane::Revisions, Page::Revisions),
                ],
                Page::Clashes,
            ),
            RibbonTab::Data if self.edit.enabled => Page::Editing,
            RibbonTab::Data => Page::Table,
            RibbonTab::View => Page::Panels,
            RibbonTab::Extensions | RibbonTab::Own => Page::Scripts,
        }
    }

    /// The colors in the view come from the Inspect tab.
    pub(super) fn inspect_colors(&self) -> bool {
        !matches!(
            self.project.colors,
            ColorMode::Original
                | ColorMode::ByIds
                | ColorMode::ByRules
                | ColorMode::ByIntegrity
                | ColorMode::ByClash
                | ColorMode::ByDiff
        )
    }
}
