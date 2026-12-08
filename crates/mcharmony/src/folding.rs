//! Which sections of the detail column are collapsed, decided without drawing them.
//!
//! The state belongs to the kind of section rather than to one device or activity, so a kind that
//! is collapsed stays collapsed while the selection changes. It lasts while the app runs, and
//! every kind starts open.

use std::collections::BTreeSet;

/// The kind of a section of the detail column, by which its collapsed state is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SectionKind {
    /// What a device is: its manufacturer, model and kind.
    Device,
    /// A device's commands.
    Commands,
    /// The devices an activity uses.
    Devices,
    /// What the remote's physical keys do.
    Keys,
    /// What the buttons on the touch screen do.
    Screen,
    /// What the gestures do.
    Gestures,
}

/// The kinds of section that are collapsed. The default holds none, so every section starts open.
#[derive(Debug, Default)]
pub struct CollapsedSections(BTreeSet<SectionKind>);

impl CollapsedSections {
    /// Collapses the sections of `kind` when they are open, and opens them when they are collapsed.
    pub fn toggle(&mut self, kind: SectionKind) {
        if !self.0.remove(&kind) {
            self.0.insert(kind);
        }
    }

    /// Returns whether the sections of `kind` are collapsed.
    #[must_use]
    pub fn is_collapsed(&self, kind: SectionKind) -> bool {
        self.0.contains(&kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the kind that follows `kind` in [`every_kind`], or `None` after the last. The match
    /// lists every kind, so a new kind does not compile until it has its place here.
    fn kind_after(kind: SectionKind) -> Option<SectionKind> {
        match kind {
            SectionKind::Device => Some(SectionKind::Commands),
            SectionKind::Commands => Some(SectionKind::Devices),
            SectionKind::Devices => Some(SectionKind::Keys),
            SectionKind::Keys => Some(SectionKind::Screen),
            SectionKind::Screen => Some(SectionKind::Gestures),
            SectionKind::Gestures => None,
        }
    }

    /// Returns every kind of section, starting with [`SectionKind::Device`] and following
    /// [`kind_after`].
    fn every_kind() -> impl Iterator<Item = SectionKind> {
        std::iter::successors(Some(SectionKind::Device), |kind| kind_after(*kind))
    }

    /// Every section starts open.
    #[test]
    fn starts_with_every_section_open() {
        let collapsed = CollapsedSections::default();
        assert!(every_kind().all(|kind| !collapsed.is_collapsed(kind)));
    }

    /// Toggling a kind collapses its sections and only those, and toggling it again opens them.
    #[test]
    fn toggles_one_kind_of_section() {
        let mut collapsed = CollapsedSections::default();
        collapsed.toggle(SectionKind::Commands);
        let collapsed_kinds: Vec<_> = every_kind()
            .filter(|kind| collapsed.is_collapsed(*kind))
            .collect();
        assert_eq!(collapsed_kinds, [SectionKind::Commands]);
        collapsed.toggle(SectionKind::Commands);
        assert!(!collapsed.is_collapsed(SectionKind::Commands));
    }
}
