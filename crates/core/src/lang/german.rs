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
    // Pages
    ("Settings", "Einstellungen"),
    ("{0} active", "{0} aktiv"),
    (
        "Keep this page open (Shift+click)",
        "Diese Seite offen halten (Umschalt+Klick)",
    ),
    ("Switch off all options", "Alle Optionen ausschalten"),
    ("Restart the trainer", "Trainer neu starten"),
    (
        "Write a file for problem reports",
        "Datei für Fehlerberichte schreiben",
    ),
    ("Abilities", "Fähigkeiten"),
    ("Teleports", "Teleports"),
    ("Protection and supplies", "Schutz und Vorräte"),
    ("Movement and weight", "Bewegung und Gewicht"),
    ("Costs", "Kosten"),
    ("Crops and resources", "Pflanzen und Rohstoffe"),
    ("Weather and money", "Wetter und Geld"),
    // Connection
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
    // Options
    ("Player", "Spieler"),
    ("Mech", "Mech"),
    ("World", "Welt"),
    ("Movement speed:", "Bewegungstempo:"),
    ("Unlimited jumps", "Unbegrenzte Sprünge"),
    (
        "Full jetpack power everywhere",
        "Überall volle Jetpack-Leistung",
    ),
    ("Carrying capacity:", "Tragegewicht:"),
    ("Unlimited fuel", "Unbegrenzter Treibstoff"),
    ("Unlimited thrusters", "Unbegrenzte Schubdüsen"),
    ("Unlimited forward jumps", "Unbegrenzte Vorwärtssprünge"),
    ("Unlimited water", "Unbegrenztes Wasser"),
    (
        "Unlimited teleports home",
        "Unbegrenzt nach Hause teleportieren",
    ),
    ("God mode for the player", "Gottmodus für den Spieler"),
    ("God mode for the mech", "Gottmodus für den Mech"),
    (
        "Repair the mech and its tools",
        "Mech und Werkzeuge reparieren",
    ),
    (
        "The mech and its tools are repaired.",
        "Der Mech und seine Werkzeuge sind repariert.",
    ),
    (
        "The mech cannot be repaired right now.",
        "Der Mech lässt sich gerade nicht reparieren.",
    ),
    ("Speed of the day:", "Tempo der Tageszeit:"),
    ("Speed of the game:", "Tempo des Spiels:"),
    ("Freeze the time of day", "Tageszeit einfrieren"),
    ("{0}: on", "{0}: ein"),
    ("{0}: off", "{0}: aus"),
    ("Money", "Geld"),
    ("Money: {0}", "Geld: {0}"),
    ("Set money", "Geld setzen"),
    (
        "Load a save to change the money. Only the host can change it.",
        "Lade einen Spielstand, um das Geld zu ändern. Nur der Host kann es ändern.",
    ),
    (
        "Greyed out: only for the host",
        "Ausgegraut: nur für den Host",
    ),
    (
        "The money cannot be changed right now.",
        "Das Geld lässt sich gerade nicht ändern.",
    ),
    (
        "This version of the game does not fit the options.",
        "Diese Version des Spiels passt nicht zu den Optionen.",
    ),
    ("Farm", "Farm"),
    ("The mech does not tip over", "Der Mech kippt nicht um"),
    ("Full speed with a trailer", "Volles Tempo mit Anhänger"),
    (
        "Free building and crafting",
        "Kostenlos bauen und herstellen",
    ),
    (
        "Plant without using up seeds",
        "Pflanzen ohne Samenverbrauch",
    ),
    (
        "Send deliveries without items",
        "Lieferungen ohne Gegenstände senden",
    ),
    (
        "Unlimited fuel for generators",
        "Unbegrenzter Treibstoff für Generatoren",
    ),
    ("Tools do not wear out", "Werkzeuge nutzen sich nicht ab"),
    ("Flight speed:", "Flugtempo:"),
    ("Harvest from crops:", "Ernteertrag:"),
    ("Yield of resources:", "Rohstoffertrag:"),
    // Actions
    ("Repair", "Reparieren"),
    ("Set upright", "Aufrichten"),
    ("Water", "Giessen"),
    ("Grow", "Wachsen"),
    ("Fertilize", "Düngen"),
    ("Weather", "Wetter"),
    ("Set the mech upright", "Mech aufrichten"),
    (
        "The mech stands upright again.",
        "Der Mech steht wieder aufrecht.",
    ),
    ("Water all crops", "Alle Pflanzen giessen"),
    ("Let all crops grow", "Alle Pflanzen wachsen lassen"),
    ("Fertilize all crops", "Alle Pflanzen düngen"),
    ("Nitrogenic", "Stickstoff"),
    ("Phosphoric", "Phosphor"),
    ("Potassic", "Kalium"),
    (
        "The game waters all crops.",
        "Das Spiel giesst alle Pflanzen.",
    ),
    (
        "The game lets all crops grow.",
        "Das Spiel lässt alle Pflanzen wachsen.",
    ),
    (
        "The game fertilizes all crops.",
        "Das Spiel düngt alle Pflanzen.",
    ),
    (
        "The crops cannot be changed right now.",
        "Die Pflanzen lassen sich gerade nicht ändern.",
    ),
    ("Set weather", "Wetter setzen"),
    ("The weather changes: {0}", "Das Wetter ändert sich: {0}"),
    (
        "The weather cannot be changed right now.",
        "Das Wetter lässt sich gerade nicht ändern.",
    ),
    (
        "This version of the game does not fit the actions.",
        "Diese Version des Spiels passt nicht zu den Aktionen.",
    ),
    // Places
    (
        "Teleport with a middle click on the map",
        "Teleportieren per Mittelklick auf die Karte",
    ),
    ("Map: {0}", "Karte: {0}"),
    ("Waypoint", "Wegpunkt"),
    ("Stamp", "Stempel"),
    ("Point on the map", "Punkt auf der Karte"),
    (
        "There is no ground at this place. You are taken back.",
        "An diesem Ort gibt es keinen Boden. Du wirst zurückgebracht.",
    ),
    ("Teleport", "Teleportieren"),
    ("Place", "Ort"),
    ("Chosen place", "Gewählter Ort"),
    ("Save", "Speichern"),
    ("Delete", "Löschen"),
    ("Name of the place", "Name des Orts"),
    ("Save this place", "Diesen Ort speichern"),
    ("Place {0}", "Ort {0}"),
    ("Place saved: {0}", "Ort gespeichert: {0}"),
    ("Delete place", "Ort löschen"),
    ("Delete the place {0}?", "Den Ort {0} löschen?"),
    ("Teleport: {0} …", "Teleport: {0} …"),
    ("You have arrived: {0}", "Du bist angekommen: {0}"),
    (
        "The teleport did not work.",
        "Der Teleport hat nicht geklappt.",
    ),
    ("This is not possible right now.", "Das geht gerade nicht."),
    (
        "This is not possible while the mech is docked.",
        "Das geht nicht, solange der Mech angedockt ist.",
    ),
    (
        "This is not possible in a vault.",
        "Das geht nicht in einer Vault.",
    ),
    (
        "This is not possible during the intro.",
        "Das geht nicht während des Intros.",
    ),
    (
        "This is not possible while you carry too much.",
        "Das geht nicht, solange du zu viel trägst.",
    ),
    (
        "This is not possible while you hold a large item.",
        "Das geht nicht, solange du einen grossen Gegenstand hältst.",
    ),
    (
        "This is not possible while you tow a trailer.",
        "Das geht nicht, solange du einen Anhänger ziehst.",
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
    ("Search item", "Gegenstand suchen"),
    ("Show all items", "Alle Gegenstände zeigen"),
    (
        "Click an amount to change it. To add an item, search for it.\n\nShift+click a title to sort by several columns.",
        "Klick auf eine Menge ändert sie. Neues findest du mit der Suche.\n\nUmschalt+Klick auf Titel sortiert nach mehreren Spalten.",
    ),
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
