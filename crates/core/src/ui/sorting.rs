//! The order of the inventory: a click on a column title sorts by it.

use std::cmp::Ordering;

use super::inventory::Row;
use crate::game::inventory::compare;
use crate::settings::Settings;

const KEY: &str = "SortBy";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Item,
    Amount,
    Weight,
}

impl Column {
    /// From left to right
    pub const ALL: [Self; 3] = [Self::Item, Self::Amount, Self::Weight];

    pub fn title(self) -> &'static str {
        match self {
            Self::Item => "Item",
            Self::Amount => "Amount",
            Self::Weight => "Weight",
        }
    }

    fn compare(self, a: &Row, b: &Row) -> Ordering {
        match self {
            Self::Item => compare(&a.text, &b.text),
            Self::Amount => a.count.cmp(&b.count),
            Self::Weight => a.grams.cmp(&b.grams),
        }
    }
}

/// The columns that decide, the most important first, and whether they are descending.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sorting(Vec<(Column, bool)>);

impl Sorting {
    pub fn load(settings: &Settings) -> Self {
        let mut keys: Vec<(Column, bool)> = Vec::new();
        for entry in settings.text(KEY).split('|') {
            let (title, is_down) = match entry.strip_prefix('-') {
                Some(title) => (title, true),
                None => (entry, false),
            };
            let column = Column::ALL
                .into_iter()
                .find(|column| column.title() == title);
            if let Some(column) = column
                && keys.iter().all(|&(known, _)| known != column)
            {
                keys.push((column, is_down));
            }
        }
        Self(keys)
    }

    pub fn store(&self, settings: &Settings) {
        if self.0.is_empty() {
            settings.remove(KEY);
            return;
        }
        let entry = |&(column, is_down): &(Column, bool)| {
            format!("{}{}", if is_down { "-" } else { "" }, column.title())
        };
        let entries: Vec<String> = self.0.iter().map(entry).collect();
        settings.set(KEY, entries.join("|"));
    }

    /// A click sorts by one column: ascending, descending, off. With `more` it does the same for
    /// one more column, which decides between rows that are the same so far.
    pub fn click(&mut self, column: Column, more: bool) {
        let keys = &mut self.0;
        match keys.iter().position(|&(known, _)| known == column) {
            Some(at) if more || keys.len() == 1 => {
                if keys[at].1 {
                    keys.remove(at);
                } else {
                    keys[at].1 = true;
                }
            }
            _ => {
                if !more {
                    keys.clear();
                }
                keys.push((column, false));
            }
        }
    }

    /// Sorts the rows. The names decide between equal ones, and items that can be added come last.
    pub fn sort(&self, rows: &mut [Row]) {
        rows.sort_by(|a, b| {
            let keys = self
                .0
                .iter()
                .map(|&(column, is_down)| {
                    let order = column.compare(a, b);
                    if is_down { order.reverse() } else { order }
                })
                .find(|order| order.is_ne());
            b.is_owned()
                .cmp(&a.is_owned())
                .then_with(|| keys.unwrap_or_else(|| Column::Item.compare(a, b)))
        });
    }

    /// The arrow in front of a title, with its position if there are several.
    pub fn mark(&self, column: Column) -> String {
        let Some(at) = self.0.iter().position(|&(known, _)| known == column) else {
            return String::new();
        };
        let arrow = if self.0[at].1 { '↓' } else { '↑' };
        if self.0.len() > 1 {
            format!("{arrow}{} ", at + 1)
        } else {
            format!("{arrow} ")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::testing::TempSettings;

    #[test]
    fn clicks() {
        let mut sorting = Sorting::default();
        sorting.click(Column::Amount, false);
        assert_eq!(sorting.mark(Column::Amount), "↑ ");
        sorting.click(Column::Amount, false);
        assert_eq!(sorting.mark(Column::Amount), "↓ ");
        sorting.click(Column::Item, true);
        assert_eq!(sorting.mark(Column::Amount), "↓1 ");
        assert_eq!(sorting.mark(Column::Item), "↑2 ");
        sorting.click(Column::Amount, true);
        assert_eq!(sorting, Sorting(vec![(Column::Item, false)]));
        sorting.click(Column::Weight, false);
        assert_eq!(sorting, Sorting(vec![(Column::Weight, false)]));
        sorting.click(Column::Weight, false);
        sorting.click(Column::Weight, false);
        assert_eq!(sorting, Sorting::default());
    }

    #[test]
    fn is_kept() {
        let settings = TempSettings::new();
        assert_eq!(Sorting::load(&settings), Sorting::default());
        let sorting = Sorting(vec![(Column::Weight, true), (Column::Item, false)]);
        sorting.store(&settings);
        assert_eq!(Sorting::load(&settings), sorting);
        settings.set(KEY, "Item|Unknown|-Item");
        assert_eq!(
            Sorting::load(&settings),
            Sorting(vec![(Column::Item, false)])
        );
        Sorting::default().store(&settings);
        assert_eq!(settings.text(KEY), "");
    }
}
