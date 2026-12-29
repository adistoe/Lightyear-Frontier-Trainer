//! Describes classes of the game and the state of its objects for the diagnostics. Only reads.

use super::engine::{Array, Engine, Name};

/// Offsets in version 4.27 of the engine
mod offset {
    pub const OBJECT_NAME: usize = 0x18;
    pub const FUNCTION_FLAGS: usize = 0xB0;
    pub const PARAMETERS_SIZE: usize = 0xB6;
    // Properties
    pub const KIND: usize = 0x8;
    pub const PROPERTY_NAME: usize = 0x28;
    pub const COUNT: usize = 0x38;
    pub const FLAGS: usize = 0x40;
    pub const OFFSET: usize = 0x4C;
    /// What a property has in addition, such as the class of an object or the type of a list
    pub const DETAIL: usize = 0x78;
    pub const SECOND_DETAIL: usize = 0x80;
}

const IS_PARAMETER: usize = 0x80;
const IS_OUTPUT: usize = 0x100;
const IS_RESULT: usize = 0x400;

/// What functions can be, by their flags
const FUNCTION_KINDS: [(u32, &str); 5] = [
    (0x2000, "static"),
    (0x20_0000, "server"),
    (0x100_0000, "client"),
    (0x4000, "multicast"),
    (0x800_0000, "event"),
];

/// Protects against types that contain themselves
const MOST_LEVELS: u32 = 4;

/// A property of a class or a parameter of a function.
pub struct Property {
    address: usize,
    /// Its type in the engine, such as "FloatProperty"
    kind: String,
    pub name: String,
    pub offset: usize,
    flags: usize,
}

impl Engine {
    fn full_name(&self, address: usize) -> Option<String> {
        let name = self.memory.read::<Name>(address)?;
        let text = self.name_text(name)?;
        // The engine stores the number at the end plus 1.
        Some(match name.0[1] {
            0 => text,
            number => format!("{text}_{}", number - 1),
        })
    }

    /// The name of an object or a class, "?" if it cannot be read.
    pub fn object_name(&self, object: usize) -> String {
        self.full_name(object + offset::OBJECT_NAME)
            .unwrap_or_else(|| "?".into())
    }

    fn property_at(&self, address: usize) -> Option<Property> {
        let kind = self.pointer(address + offset::KIND)?;
        let place = self.memory.read::<i32>(address + offset::OFFSET)?;
        Some(Property {
            address,
            kind: self.full_name(kind)?,
            name: self.full_name(address + offset::PROPERTY_NAME)?,
            offset: usize::try_from(place).ok()?,
            flags: self.memory.read(address + offset::FLAGS)?,
        })
    }

    /// The properties of a class without those of the classes it is based on, or the parameters of
    /// a function.
    pub fn properties(&self, owner: usize) -> impl Iterator<Item = Property> {
        self.property_addresses(owner)
            .filter_map(|address| self.property_at(address))
    }

    /// The type of a property as the game would write it.
    pub fn type_text(&self, property: &Property) -> String {
        let text = self.type_within(property, MOST_LEVELS);
        match self.memory.read::<i32>(property.address + offset::COUNT) {
            Some(count) if count > 1 => format!("{text}[{count}]"),
            _ => text,
        }
    }

    fn type_within(&self, property: &Property, levels: u32) -> String {
        let kind = property.kind.trim_end_matches("Property");
        let named = |place: usize| {
            self.pointer(property.address + place)
                .map(|object| self.object_name(object))
        };
        let inner = |place: usize| {
            levels
                .checked_sub(1)
                .zip(self.pointer(property.address + place))
                .and_then(|(levels, at)| Some(self.type_within(&self.property_at(at)?, levels)))
                .unwrap_or_else(|| "?".into())
        };
        match kind {
            "Struct" | "Byte" => named(offset::DETAIL).unwrap_or_else(|| kind.into()),
            "Enum" => named(offset::SECOND_DETAIL).unwrap_or_else(|| kind.into()),
            "Object" => format!("{}*", named(offset::DETAIL).unwrap_or_else(|| "?".into())),
            "Class" | "SoftClass" | "WeakObject" | "LazyObject" | "SoftObject" | "Interface" => {
                // Classes have the one they are based on in second place.
                let place = if kind.ends_with("Class") {
                    offset::SECOND_DETAIL
                } else {
                    offset::DETAIL
                };
                let of = named(place).unwrap_or_else(|| "?".into());
                format!("{kind}<{of}>")
            }
            "Array" | "Set" => format!("{kind}<{}>", inner(offset::DETAIL)),
            "Map" => format!(
                "Map<{}, {}>",
                inner(offset::DETAIL),
                inner(offset::SECOND_DETAIL)
            ),
            _ => kind.into(),
        }
    }

    /// The value of a property, `None` if its type has no short text. Texts may be private, such
    /// as the name of the player, so only their length is told.
    pub fn value_text(&self, object: usize, property: &Property) -> Option<String> {
        let (memory, address) = (self.memory, object + property.offset);
        let number = |text: Option<String>| Some(text.unwrap_or_else(|| "not readable".into()));
        match property.kind.as_str() {
            "BoolProperty" => {
                // Several of them can share a byte.
                let [_, byte, _, mask] =
                    memory.read::<[u8; 4]>(property.address + offset::DETAIL)?;
                let value = memory.read::<u8>(address + usize::from(byte));
                number(value.map(|value| (value & mask != 0).to_string()))
            }
            "ByteProperty" | "EnumProperty" => {
                number(memory.read::<u8>(address).map(|v| v.to_string()))
            }
            "IntProperty" => number(memory.read::<i32>(address).map(|v| v.to_string())),
            "UInt32Property" => number(memory.read::<u32>(address).map(|v| v.to_string())),
            "Int64Property" => number(
                memory
                    .read::<usize>(address)
                    .map(|v| (v as i64).to_string()),
            ),
            "UInt64Property" => number(memory.read::<usize>(address).map(|v| v.to_string())),
            "FloatProperty" => number(memory.read::<f32>(address).map(|v| v.to_string())),
            "NameProperty" => number(self.full_name(address)),
            "ObjectProperty" => Some(match self.pointer(address) {
                None => "none".into(),
                Some(value) => {
                    let class = self.class_of(value).map(|class| self.object_name(class));
                    format!(
                        "{} ({})",
                        self.object_name(value),
                        class.as_deref().unwrap_or("?")
                    )
                }
            }),
            "ArrayProperty" => number(
                memory
                    .read::<Array>(address)
                    .map(|v| format!("{} entries", v.len())),
            ),
            "StrProperty" => number(
                memory
                    .read::<Array>(address)
                    .map(|v| format!("{} characters", v.len().saturating_sub(1))),
            ),
            _ => None,
        }
    }

    /// A function with its parameters, such as "Server_SetMoney(Int Money) server, size 0x4".
    pub fn signature(&self, function: usize) -> String {
        let (mut parameters, mut result) = (Vec::new(), String::new());
        for property in self.properties(function) {
            let kind = self.type_text(&property);
            if property.flags & IS_RESULT != 0 {
                result = format!(" -> {kind}");
            } else if property.flags & IS_PARAMETER != 0 {
                let out = if property.flags & IS_OUTPUT != 0 {
                    "out "
                } else {
                    ""
                };
                parameters.push(format!("{out}{kind} {}", property.name));
            }
        }
        let flags = self.memory.read::<u32>(function + offset::FUNCTION_FLAGS);
        let flags = flags.unwrap_or(0);
        let kinds: String = FUNCTION_KINDS
            .into_iter()
            .filter(|(flag, _)| flags & flag != 0)
            .map(|(_, text)| format!(" {text}"))
            .collect();
        let size = self
            .memory
            .read::<u16>(function + offset::PARAMETERS_SIZE)
            .unwrap_or(0);
        format!(
            "{}({}){result}{kinds}, size {size:#x}",
            self.object_name(function),
            parameters.join(", ")
        )
    }

    /// Follows properties by their names, separated by dots. A list leads to its first entry.
    pub fn follow(&self, object: usize, path: &str) -> Result<usize, String> {
        path.split('.').try_fold(object, |object, name| {
            let property = self
                .class_of(object)
                .into_iter()
                .flat_map(|class| self.family(class))
                .flat_map(|class| self.properties(class))
                .find(|property| property.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| format!("property {name} not found"))?;
            let address = object + property.offset;
            let value = if property.kind == "ArrayProperty" {
                let list = self.memory.read::<Array>(address);
                list.and_then(|list| self.items::<usize>(list)?.first().copied())
                    .filter(|&value| value != 0)
            } else {
                self.pointer(address)
            };
            value.ok_or_else(|| format!("{name} is empty"))
        })
    }
}
