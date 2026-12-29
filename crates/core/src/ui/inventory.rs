//! The section that shows and changes the inventory.

use std::cell::Cell;

use super::Ui;
use super::editing::Editing;
use super::sorting::{Column, Sorting};
use super::state::State;
use crate::game::engine::Name;
use crate::game::inventory::{Game, Inventory, Item, Outcome, Stack, StackKey};
use crate::lang::{t, tf};
use crate::log;
use crate::settings::Settings;

/// How often the trainer looks for the inventory in the game before it gives up
const MOST_ATTEMPTS: u32 = 5;
const SHOW_ALL: &str = "ShowAllItems";

/// A row of the table. An item that can be added has the amount 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: StackKey,
    pub text: String,
    pub count: i32,
    pub grams: i64,
}

impl Row {
    pub fn is_owned(&self) -> bool {
        self.count > 0
    }
}

pub struct InventoryView {
    game: Cell<Option<Game>>,
    attempts: Cell<u32>,
    /// All items that can be added
    items: State<Vec<Item>>,
    /// The rows that fit the search
    rows: State<Vec<Row>>,
    pub sorting: State<Sorting>,
    /// `None` until a save is loaded
    inventory: State<Option<Inventory>>,
    /// The table shows all items, not only those in the inventory
    pub shows_all: Cell<bool>,
    pub editing: Editing,
}

impl InventoryView {
    pub fn load(settings: &Settings) -> Self {
        Self {
            game: Cell::default(),
            attempts: Cell::default(),
            items: State::default(),
            rows: State::default(),
            sorting: State::new(Sorting::load(settings)),
            inventory: State::default(),
            shows_all: Cell::new(settings.flag(SHOW_ALL, false)),
            editing: Editing::default(),
        }
    }

    pub fn game(&self) -> Option<Game> {
        self.game.get()
    }

    pub fn row(&self, index: usize) -> Option<Row> {
        self.rows.with(|rows| rows.get(index).cloned())
    }

    pub fn find_row(&self, key: StackKey) -> Option<(usize, Row)> {
        self.rows.with(|rows| {
            let index = rows.iter().position(|row| row.key == key)?;
            Some((index, rows[index].clone()))
        })
    }
}

/// The amount in a field, `None` if there is no number.
pub fn parse_count(text: &str) -> Option<i32> {
    text.trim().parse().ok().filter(|&count| count >= 0)
}

/// Whether a text contains all words.
fn is_match(text: &str, words: &str) -> bool {
    let text = text.to_lowercase();
    words
        .to_lowercase()
        .split_whitespace()
        .all(|word| text.contains(word))
}

fn kilograms(grams: i64) -> String {
    format!("{:.1} kg", grams as f64 / 1000.0)
}

/// The rows for the stacks.
fn make_rows(stacks: &[Stack], items: &[Item], name_of: impl Fn(Name) -> String) -> Vec<Row> {
    let row = |stack: &Stack| {
        let item = items.iter().find(|item| item.name == stack.key.name);
        Row {
            key: stack.key,
            text: item.map_or_else(|| name_of(stack.key.name), |item| item.text.clone()),
            count: stack.count,
            grams: item.map_or(0, |item| i64::from(item.grams) * i64::from(stack.count)),
        }
    };
    stacks.iter().map(row).collect()
}

/// Rows for the items that are not in the inventory.
fn missing_rows(stacks: &[Stack], items: &[Item]) -> Vec<Row> {
    let is_missing = |item: &&Item| stacks.iter().all(|stack| stack.key.name != item.name);
    let row = |item: &Item| Row {
        key: StackKey::new(item.name),
        text: item.text.clone(),
        count: 0,
        grams: 0,
    };
    items.iter().filter(is_missing).map(row).collect()
}

/// An inventory for the picture of the window.
fn sample() -> (Vec<Item>, Inventory) {
    const ITEMS: [(&str, i32, i32); 6] = [
        ("Basic Repair Kit", 500, 10),
        ("Copper Wire", 1400, 24),
        ("Polyberry", 100, 583),
        ("Tankite", 1000, 19),
        ("Wheat", 100, 233),
        ("Wood", 1000, 0),
    ];
    let name = |index: usize| Name([index as u32, 0]);
    let items = ITEMS.iter().enumerate().map(|(index, item)| Item {
        name: name(index),
        text: item.0.to_owned(),
        grams: item.1,
    });
    let stacks = ITEMS.iter().enumerate().map(|(index, item)| Stack {
        key: StackKey::new(name(index)),
        count: item.2,
    });
    let inventory = Inventory {
        stacks: stacks.filter(|stack| stack.count > 0).collect(),
        grams: ITEMS.iter().map(|item| item.1 * item.2).sum(),
        most_grams: 350_000,
    };
    (items.collect(), inventory)
}

impl Ui {
    /// Finds the inventory in the game, but does not try it forever.
    pub fn find_game(&self) -> Option<Game> {
        let view = &self.inventory;
        if view.game.get().is_some() || view.attempts.get() >= MOST_ATTEMPTS {
            return view.game.get();
        }
        view.attempts.set(view.attempts.get() + 1);
        match Game::find() {
            Ok(game) => {
                log!("Inventory found");
                view.game.set(Some(game));
            }
            Err(missing) => {
                log!("Inventory: {missing} not found");
                if view.attempts.get() == MOST_ATTEMPTS {
                    self.report(t(
                        "This version of the game does not fit the inventory editor.",
                    ));
                }
            }
        }
        view.game.get()
    }

    /// Shows the current inventory.
    pub fn refresh_inventory(&self) {
        if self.setup.off_screen && self.is_ready() {
            let (items, inventory) = sample();
            self.set_items(items);
            self.show_inventory(Some(inventory));
            return;
        }
        let game = if self.is_ready() {
            self.find_game()
        } else {
            None
        };
        let inventory = game.and_then(|game| game.inventory());
        if let Some(game) = game
            && inventory.is_some()
            && self.inventory.items.with(Vec::is_empty)
        {
            let items = game.items();
            log!("{} items", items.len());
            self.set_items(items);
        }
        self.show_inventory(inventory);
    }

    fn set_items(&self, items: Vec<Item>) {
        if *self.inventory.items.get() != items {
            self.inventory.items.set(items);
        }
    }

    /// Limits the table to the items that match, also those that can be added.
    pub fn on_search(&self) {
        self.controls
            .clear
            .enable(!self.controls.search.text().is_empty());
        self.show_table();
    }

    pub fn toggle_all_items(&self) {
        let shows_all = &self.inventory.shows_all;
        shows_all.set(!shows_all.get());
        self.settings.set_flag(SHOW_ALL, shows_all.get());
        self.controls.show_all.invalidate();
        self.show_table();
    }

    pub fn clear_search(&self) {
        self.controls.search.focus();
        self.controls.search.set_text("");
    }

    /// A click on a column title; `more` adds the column to those that sort already.
    pub fn sort_inventory(&self, column: usize, more: bool) {
        let Some(&column) = Column::ALL.get(column) else {
            return;
        };
        let sorting = &self.inventory.sorting;
        sorting.update(|sorting| sorting.click(column, more));
        sorting.with(|sorting| sorting.store(&self.settings));
        self.show_inventory_titles();
        self.show_table();
    }

    pub fn show_inventory_titles(&self) {
        let sorting = self.inventory.sorting.get();
        for (index, column) in Column::ALL.into_iter().enumerate() {
            let title = format!("{}{}", sorting.mark(column), t(column.title()));
            self.controls.inventory.set_column_title(index, &title);
        }
    }

    fn show_inventory(&self, inventory: Option<Inventory>) {
        self.inventory.inventory.set(inventory);
        self.show_table();
        self.show_weight();
    }

    /// Shows the inventory with the current search and order.
    fn show_table(&self) {
        let view = &self.inventory;
        // The rows stay where they are while the player types.
        if view.editing.is_open() {
            return;
        }
        let inventory = view.inventory.get();
        let items = view.items.get();
        let name_of = |name| match view.game.get() {
            Some(game) => game.engine_name(name),
            None => String::new(),
        };
        let stacks = inventory
            .as_ref()
            .as_ref()
            .map_or(&[][..], |inventory| &inventory.stacks);
        let mut rows = make_rows(stacks, &items, name_of);
        let words = self.controls.search.text();
        let is_loaded = inventory.is_some();
        if is_loaded && (view.shows_all.get() || !words.trim().is_empty()) {
            rows.extend(missing_rows(stacks, &items));
        }
        rows.retain(|row| is_match(&row.text, &words));
        view.sorting.with(|sorting| sorting.sort(&mut rows));
        if *view.rows.get() != rows {
            self.show_rows(rows);
        }
    }

    /// Replaces the rows of the table; the selected item stays selected.
    fn show_rows(&self, rows: Vec<Row>) {
        let (view, table) = (&self.inventory, self.controls.inventory);
        let selected = self.selected_stack().map(|row| row.key);
        table.set_redraw(false);
        table.resize(rows.len());
        for (index, row) in rows.iter().enumerate() {
            table.set_cell(index, 0, &row.text);
            let cells = if row.is_owned() {
                [row.count.to_string(), kilograms(row.grams), "×".to_owned()]
            } else {
                ["+".to_owned(), String::new(), String::new()]
            };
            for (column, text) in cells.iter().enumerate() {
                table.set_cell(index, column + 1, text);
            }
        }
        let index = rows.iter().position(|row| Some(row.key) == selected);
        view.rows.set(rows);
        if table.selected_rows().first().copied() != index {
            table.select_none();
            if let Some(index) = index {
                table.focus_row(index);
            }
        }
        table.set_redraw(true);
        table.invalidate();
    }

    /// The weight, or why there is no inventory.
    pub fn show_weight(&self) {
        let text = self.inventory.inventory.with(|inventory| match inventory {
            Some(inventory) => tf(
                "Weight: {0} of {1}",
                &[
                    &kilograms(inventory.grams.into()),
                    &kilograms(inventory.most_grams.into()),
                ],
            ),
            None => t("Load a save to see your inventory.").to_owned(),
        });
        self.controls.weight.update_text(&text);
    }

    fn selected_stack(&self) -> Option<Row> {
        let index = *self.controls.inventory.selected_rows().first()?;
        self.inventory.rows.with(|rows| rows.get(index).cloned())
    }

    pub fn item(&self, name: Name) -> Option<Item> {
        let items = self.inventory.items.get();
        items.iter().find(|item| item.name == name).cloned()
    }

    /// Tells the player how a change went.
    pub fn finish_change(&self, text: &str, outcome: Outcome) {
        log!("{text}: {outcome:?}");
        self.report(&match outcome {
            Outcome::Done(0) => tf("{0} deleted.", &[&text]),
            Outcome::Done(count) => tf("{0}: the amount is now {1}.", &[&text, &count]),
            Outcome::Unconfirmed(count) => tf(
                "{0}: the game has not confirmed the change yet, the amount is {1}.",
                &[&text, &count],
            ),
            Outcome::NoInventory => t("The inventory is not available right now.").to_owned(),
        });
        self.refresh_inventory();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts() {
        assert_eq!(parse_count(" 25 "), Some(25));
        assert_eq!(parse_count("0"), Some(0));
        assert_eq!(parse_count("-1"), None);
        assert_eq!(parse_count(""), None);
        assert_eq!(parse_count("99999999999"), None);
    }

    #[test]
    fn searches_all_words() {
        assert!(is_match("Basic Repair Kit", ""));
        assert!(is_match("Basic Repair Kit", "KIT basic"));
        assert!(!is_match("Basic Repair Kit", "kit wood"));
    }

    #[test]
    fn missing_items_come_last() {
        let (items, inventory) = sample();
        let mut rows = make_rows(&inventory.stacks, &items, |_| String::new());
        rows.extend(missing_rows(&inventory.stacks, &items));
        assert_eq!(rows.len(), items.len());
        let mut sorting = Sorting::default();
        for _ in 0..2 {
            sorting.click(Column::Amount, false);
            sorting.sort(&mut rows);
            assert_eq!(rows[5].text, "Wood");
            assert!(!rows[5].is_owned());
        }
    }

    #[test]
    fn rows_are_sorted_and_have_a_weight() {
        let (items, inventory) = sample();
        let unknown = Stack {
            key: StackKey::new(Name([99, 0])),
            count: 1,
        };
        let mut stacks = inventory.stacks;
        stacks.reverse();
        stacks.push(unknown);
        let mut rows = make_rows(&stacks, &items, |_| "Amber".to_owned());
        Sorting::default().sort(&mut rows);
        assert_eq!(rows[0].text, "Amber");
        assert_eq!(rows[1].text, "Basic Repair Kit");
        assert_eq!(rows[1].grams, 5000);
        assert_eq!(kilograms(rows[1].grams), "5.0 kg");
        let mut sorting = Sorting::default();
        sorting.click(Column::Amount, false);
        sorting.click(Column::Amount, false);
        sorting.sort(&mut rows);
        assert_eq!(rows[0].text, "Polyberry");
        assert_eq!(rows[5].text, "Amber");
        rows.retain(|row| is_match(&row.text, "wire COPPER"));
        assert_eq!(rows.len(), 1);
    }
}
