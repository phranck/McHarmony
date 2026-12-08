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

/// Whether a section can be collapsed, and whether it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fold {
    /// The section cannot be collapsed, such as a section of the sidebar.
    Fixed,
    /// The section of this kind shows its body, and a click on its title collapses it.
    Open(SectionKind),
    /// The section of this kind shows its title only, and a click on its title opens it.
    Collapsed(SectionKind),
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

    /// Returns `fold` with the state this set gives its kind: [`Fold::Collapsed`] for a kind it
    /// holds, [`Fold::Open`] for any other kind, and [`Fold::Fixed`] unchanged.
    #[must_use]
    pub fn apply(&self, fold: Fold) -> Fold {
        match fold {
            Fold::Fixed => Fold::Fixed,
            Fold::Open(kind) | Fold::Collapsed(kind) if self.0.contains(&kind) => {
                Fold::Collapsed(kind)
            }
            Fold::Open(kind) | Fold::Collapsed(kind) => Fold::Open(kind),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind of section the detail column has.
    const KINDS: [SectionKind; 6] = [
        SectionKind::Device,
        SectionKind::Commands,
        SectionKind::Devices,
        SectionKind::Keys,
        SectionKind::Screen,
        SectionKind::Gestures,
    ];

    /// Every section starts open.
    #[test]
    fn starts_with_every_section_open() {
        let collapsed = CollapsedSections::default();
        for kind in KINDS {
            assert_eq!(collapsed.apply(Fold::Open(kind)), Fold::Open(kind));
        }
    }

    /// Toggling a kind collapses its sections and only those, and toggling it again opens them.
    #[test]
    fn toggles_one_kind_of_section() {
        let mut collapsed = CollapsedSections::default();
        collapsed.toggle(SectionKind::Commands);
        assert_eq!(
            collapsed.apply(Fold::Open(SectionKind::Commands)),
            Fold::Collapsed(SectionKind::Commands)
        );
        assert_eq!(
            collapsed.apply(Fold::Open(SectionKind::Keys)),
            Fold::Open(SectionKind::Keys)
        );
        collapsed.toggle(SectionKind::Commands);
        assert_eq!(
            collapsed.apply(Fold::Collapsed(SectionKind::Commands)),
            Fold::Open(SectionKind::Commands)
        );
    }

    /// A section that cannot be collapsed stays fixed whatever is collapsed.
    #[test]
    fn leaves_a_fixed_section_fixed() {
        let mut collapsed = CollapsedSections::default();
        for kind in KINDS {
            collapsed.toggle(kind);
        }
        assert_eq!(collapsed.apply(Fold::Fixed), Fold::Fixed);
    }
}
