//! German texts.

pub const TEXTS: &[(&str, &str)] = &[
    // Title bar
    ("Automatic", "Automatisch"),
    ("Language:", "Sprache:"),
    ("Reload", "Neu laden"),
    ("Reloading mod …", "Mod wird neu geladen …"),
    ("Diagnostics", "Diagnose"),
    (
        "Diagnostics saved: LFTrainer-Diagnostics.txt (in the trainer folder)",
        "Diagnose gespeichert: LFTrainer-Diagnostics.txt (im Trainer-Ordner)",
    ),
    (
        "The diagnostics file cannot be written.",
        "Die Diagnose-Datei lässt sich nicht schreiben.",
    ),
    ("Reset all", "Alles zurücksetzen"),
    (
        "Switch off all options, so that the game runs as without the mod?\n\nWhat was already changed in the save stays as it is.",
        "Alle Optionen ausschalten, damit das Spiel wie ohne Mod läuft?\n\nWas im Spielstand bereits geändert wurde, bleibt, wie es ist.",
    ),
    (
        "All options are off. The game runs as without the mod.",
        "Alle Optionen sind aus. Das Spiel läuft wie ohne Mod.",
    ),
    ("Yes", "Ja"),
    ("No", "Nein"),
    // Connection
    ("Connection", "Verbindung"),
    ("not running", "läuft nicht"),
    ("running", "läuft"),
    ("loaded", "geladen"),
    ("waiting", "wartet"),
    ("loading …", "lädt …"),
    ("ready", "bereit"),
    (
        "Start the game and the trainer connects by itself.",
        "Starte das Spiel, der Trainer verbindet sich von selbst.",
    ),
    (
        "The trainer continues as soon as the game answers.",
        "Der Trainer macht weiter, sobald das Spiel antwortet.",
    ),
    ("Everything is ready.", "Alles ist bereit."),
    (
        "Waiting for Lightyear Frontier …",
        "Warte auf Lightyear Frontier …",
    ),
    ("The game is loading …", "Das Spiel lädt …"),
    ("Connected to the game.", "Mit dem Spiel verbunden."),
    (
        "Trainer {0} is connected to the game.",
        "Trainer {0} ist mit dem Spiel verbunden.",
    ),
    // Inventory
    ("Inventory", "Inventar"),
    ("Item", "Gegenstand"),
    ("Amount", "Menge"),
    ("Weight", "Gewicht"),
    ("Weight: {0} of {1}", "Gewicht: {0} von {1}"),
    (
        "Load a save to see your inventory.",
        "Lade einen Spielstand, um dein Inventar zu sehen.",
    ),
    ("Set amount", "Menge setzen"),
    ("Delete", "Löschen"),
    ("Search item", "Gegenstand suchen"),
    ("Add item", "Hinzufügen"),
    ("Enter an amount.", "Gib eine Menge ein."),
    ("Delete item", "Gegenstand löschen"),
    (
        "Delete {0} x {1} from the inventory? This cannot be undone.",
        "{0} x {1} aus dem Inventar löschen? Das lässt sich nicht rückgängig machen.",
    ),
    ("{0} deleted.", "{0} gelöscht."),
    (
        "{0}: the amount is now {1}.",
        "{0}: Die Menge ist jetzt {1}.",
    ),
    (
        "{0}: the game has not confirmed the change yet, the amount is {1}.",
        "{0}: Das Spiel hat die Änderung noch nicht bestätigt, die Menge ist {1}.",
    ),
    (
        "The inventory is not available right now.",
        "Das Inventar ist gerade nicht verfügbar.",
    ),
    (
        "This version of the game does not fit the inventory editor.",
        "Diese Version des Spiels passt nicht zum Inventar-Editor.",
    ),
    // Activity
    ("Activity", "Aktivität"),
    ("Time", "Zeit"),
    ("Event", "Ereignis"),
];
