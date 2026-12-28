//! The section that shows and changes the inventory.

use std::cell::Cell;

use windows_sys::Win32::UI::Controls::{LVIS_SELECTED, NMLISTVIEW};

use super::Ui;
use super::dialog::Suggested;
use super::state::State;
use crate::game::engine::Name;
use crate::game::inventory::{Game, Inventory, Item, Outcome, Stack, StackKey, compare};
use crate::lang::{t, tf};
use crate::log;

/// How often the trainer looks for the inventory in the game before it gives up
const MOST_ATTEMPTS: u32 = 5;

/// A row of the table.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    key: StackKey,
    text: String,
    count: i32,
    grams: i64,
}

#[derive(Default)]
pub struct InventoryView {
    game: Cell<Option<Game>>,
    attempts: Cell<u32>,
    /// All items that can be added
    items: State<Vec<Item>>,
    rows: State<Vec<Row>>,
    /// `None` until a save is loaded
    inventory: State<Option<Inventory>>,
    /// The table changes, but the player has not selected anything
    is_filling: Cell<bool>,
}

/// The amount in a field, `None` if there is no number.
fn parse_count(text: &str) -> Option<i32> {
    text.trim().parse().ok().filter(|&count| count >= 0)
}

/// The items whose texts contain all words, by their index.
fn search(items: &[Item], words: &str) -> Vec<usize> {
    let words = words.to_lowercase();
    let is_match = |item: &Item| {
        let text = item.text.to_lowercase();
        words.split_whitespace().all(|word| text.contains(word))
    };
    (0..items.len())
        .filter(|&index| is_match(&items[index]))
        .collect()
}

fn kilograms(grams: i64) -> String {
    format!("{:.1} kg", grams as f64 / 1000.0)
}

/// The rows for the stacks, sorted by their texts.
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
    let mut rows: Vec<Row> = stacks.iter().map(row).collect();
    rows.sort_by(|a, b| compare(&a.text, &b.text));
    rows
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
    fn find_game(&self) -> Option<Game> {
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
            self.show_items();
        }
    }

    /// Fills the list of items with those that match the search.
    pub fn show_items(&self) {
        let items = self.inventory.items.get();
        let combo = self.controls.items;
        let found = search(&items, &self.controls.search.text());
        combo.0.set_redraw(false);
        combo.clear();
        for index in found {
            combo.add(&items[index].text, index);
        }
        combo.select(0);
        combo.0.set_redraw(true);
        combo.0.invalidate();
        self.update_inventory_buttons();
    }

    fn show_inventory(&self, inventory: Option<Inventory>) {
        let view = &self.inventory;
        let items = view.items.get();
        let name_of = |name| match view.game.get() {
            Some(game) => game.engine_name(name),
            None => String::new(),
        };
        let stacks = inventory
            .as_ref()
            .map_or(&[][..], |inventory| &inventory.stacks);
        let rows = make_rows(stacks, &items, name_of);
        view.inventory.set(inventory);
        if *view.rows.get() != rows {
            self.show_rows(rows);
        }
        self.show_weight();
        self.update_inventory_buttons();
    }

    /// Replaces the rows of the table; the selected item stays selected.
    fn show_rows(&self, rows: Vec<Row>) {
        let (view, table) = (&self.inventory, self.controls.inventory);
        let selected = self.selected_stack().map(|row| row.key);
        view.is_filling.set(true);
        table.resize(rows.len());
        for (index, row) in rows.iter().enumerate() {
            table.set_cell(index, 0, &row.text);
            table.set_cell(index, 1, &row.count.to_string());
            table.set_cell(index, 2, &kilograms(row.grams));
        }
        let index = rows.iter().position(|row| Some(row.key) == selected);
        view.rows.set(rows);
        if table.selected_rows().first().copied() != index {
            table.select_none();
            if let Some(index) = index {
                table.focus_row(index);
            }
        }
        view.is_filling.set(false);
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

    fn chosen_item(&self) -> Option<Item> {
        let index = self.controls.items.selected_data()?;
        self.inventory.items.with(|items| items.get(index).cloned())
    }

    fn update_inventory_buttons(&self) {
        let controls = &self.controls;
        let is_loaded = self.inventory.inventory.with(Option::is_some);
        let is_selected = is_loaded && self.selected_stack().is_some();
        for control in [controls.count, controls.set_count, controls.delete] {
            control.enable(is_selected);
        }
        controls
            .add
            .enable(is_loaded && controls.items.selected().is_some());
    }

    /// Shows the amount of the item that the player has selected.
    pub fn on_inventory_change(&self, change: &NMLISTVIEW) {
        let was_selected = change.uOldState & LVIS_SELECTED != 0;
        let is_selected = change.uNewState & LVIS_SELECTED != 0;
        if self.inventory.is_filling.get() || was_selected == is_selected {
            return;
        }
        let count = self.selected_stack().map(|row| row.count.to_string());
        self.controls.count.set_text(&count.unwrap_or_default());
        self.update_inventory_buttons();
    }

    /// The Enter key in one of the fields.
    pub fn on_enter(&self) {
        if self.controls.count.has_focus() {
            self.set_count();
        } else if self.controls.search.has_focus() || self.controls.add_count.has_focus() {
            self.add_item();
        }
    }

    pub fn set_count(&self) {
        let (Some(row), Some(game)) = (self.selected_stack(), self.inventory.game.get()) else {
            return;
        };
        let Some(count) = parse_count(&self.controls.count.text()) else {
            self.status(t("Enter an amount."));
            return;
        };
        if count == 0 {
            self.delete_item();
            return;
        }
        let item = self.item(row.key.name);
        let count = item.map_or(count, |item| count.min(item.most()));
        self.finish_change(&row.text, game.set_count(row.key, count));
        self.controls.count.set_text(&count.to_string());
    }

    pub fn delete_item(&self) {
        let (Some(row), Some(game)) = (self.selected_stack(), self.inventory.game.get()) else {
            return;
        };
        let question = tf(
            "Delete {0} x {1} from the inventory? This cannot be undone.",
            &[&row.count, &row.text],
        );
        if self.ask(t("Delete item"), &question, Suggested::Yes) {
            self.finish_change(&row.text, game.set_count(row.key, 0));
        }
    }

    pub fn add_item(&self) {
        let (Some(item), Some(game)) = (self.chosen_item(), self.inventory.game.get()) else {
            return;
        };
        match parse_count(&self.controls.add_count.text()) {
            Some(count) if count > 0 => {
                let outcome = game.add(StackKey::new(item.name), count, item.most());
                self.finish_change(&item.text, outcome);
            }
            _ => self.status(t("Enter an amount.")),
        }
    }

    fn item(&self, name: Name) -> Option<Item> {
        let items = self.inventory.items.get();
        items.iter().find(|item| item.name == name).cloned()
    }

    /// Tells the player how a change went.
    fn finish_change(&self, text: &str, outcome: Outcome) {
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
        let (items, _) = sample();
        assert_eq!(search(&items, "").len(), items.len());
        assert_eq!(search(&items, "WHEAT"), [4]);
        assert_eq!(search(&items, "kit basic"), [0]);
        assert!(search(&items, "wheat wood").is_empty());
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
        let rows = make_rows(&stacks, &items, |_| "Amber".to_owned());
        assert_eq!(rows[0].text, "Amber");
        assert_eq!(rows[1].text, "Basic Repair Kit");
        assert_eq!(rows[1].grams, 5000);
        assert_eq!(kilograms(rows[1].grams), "5.0 kg");
    }
}
