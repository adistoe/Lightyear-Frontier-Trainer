//! The sections that can be folded.

/// The numbers are part of the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Activity,
    Inventory,
    Player,
    Mech,
    World,
    Farm,
}

impl Section {
    pub const COUNT: usize = 6;
    /// By their numbers
    pub const ALL: [Self; Self::COUNT] = [
        Self::Activity,
        Self::Inventory,
        Self::Player,
        Self::Mech,
        Self::World,
        Self::Farm,
    ];
    /// From top to bottom
    pub const SHOWN: [Self; Self::COUNT] = [
        Self::Player,
        Self::Mech,
        Self::Farm,
        Self::World,
        Self::Inventory,
        Self::Activity,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Activity => "Activity",
            Self::Inventory => "Inventory",
            Self::Player => "Player",
            Self::Mech => "Mech",
            Self::World => "World",
            Self::Farm => "Farm",
        }
    }

    /// The key in the settings that tells whether it is open.
    pub fn key(self) -> String {
        format!("Open{}", self as usize)
    }

    /// Whether it is open the first time.
    pub fn starts_open(self) -> bool {
        match self {
            Self::Activity | Self::Inventory | Self::Player => true,
            Self::Mech | Self::World | Self::Farm => true,
        }
    }
}
