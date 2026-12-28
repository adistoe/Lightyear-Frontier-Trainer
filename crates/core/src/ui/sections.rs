//! The sections that can be folded.

/// The numbers are part of the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Activity,
}

impl Section {
    pub const COUNT: usize = 1;
    pub const ALL: [Self; Self::COUNT] = [Self::Activity];

    pub fn title(self) -> &'static str {
        match self {
            Self::Activity => "Activity",
        }
    }

    /// The key in the settings that tells whether it is open.
    pub fn key(self) -> String {
        format!("Open{}", self as usize)
    }

    /// Whether it is open the first time.
    pub fn starts_open(self) -> bool {
        match self {
            Self::Activity => true,
        }
    }
}
