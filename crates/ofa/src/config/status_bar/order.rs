//! `[status_bar] order`: the order of the buttons at the bar's right end,
//! as Settings › Status bar moves them up and down. Names left out keep
//! their default places after the ones listed.
use serde::{Deserialize, Deserializer};

macro_rules! slots {
    ($($variant:ident => $key:literal, $label:literal;)+) => {
        /// One button the bar can place.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Slot {
            $($variant,)+
        }

        impl Slot {
            /// Every button, in the default order.
            pub const ALL: [Self; [$(stringify!($variant)),+].len()] = [$(Self::$variant,)+];

            pub const fn key(self) -> &'static str {
                match self {
                    $(Self::$variant => $key,)+
                }
            }

            pub(crate) const fn label(self) -> &'static str {
                match self {
                    $(Self::$variant => crate::i18n::trk($label),)+
                }
            }

            fn from_key(key: &str) -> Option<Self> {
                Self::ALL.into_iter().find(|slot| slot.key() == key)
            }
        }
    };
}

// The default order, left to right, so it is not sorted.
slots! {
    KeepAwake => "keep_awake", "Keep display awake";
    Theme => "theme", "Theme";
    Shortcuts => "shortcuts", "Shortcuts";
    ReportIssue => "report_issue", "Report issue";
}

/// Every button once, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order(pub [Slot; Slot::ALL.len()]);

impl Default for Order {
    fn default() -> Self {
        Self(Slot::ALL)
    }
}

impl Order {
    /// `listed` first, then the rest in their default order; none twice.
    fn from_listed(listed: &[Slot]) -> Self {
        let mut order = Slot::ALL;
        let mut at = 0;
        for slot in listed.iter().chain(Slot::ALL.iter()) {
            if !order[..at].contains(slot) {
                // `slot` sits at or after `at`, since none before it is it.
                if let Some(from) = order[at..].iter().position(|other| other == slot) {
                    order[at..].swap(0, from);
                    at += 1;
                }
            }
        }
        Self(order)
    }

    /// The order with `slot` one place earlier (`earlier`) or later.
    pub(crate) fn moved(self, slot: Slot, earlier: bool) -> Self {
        let mut order = self.0;
        let Some(at) = order.iter().position(|other| *other == slot) else {
            return self;
        };
        let to = if earlier {
            at.checked_sub(1)
        } else {
            (at + 1 < order.len()).then_some(at + 1)
        };
        if let Some(to) = to {
            order.swap(at, to);
        }
        Self(order)
    }

    /// The order as the file writes it.
    pub(crate) fn value(self) -> toml_edit::Value {
        toml_edit::Value::Array(self.0.iter().map(|slot| slot.key()).collect())
    }
}

impl<'de> Deserialize<'de> for Order {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let names = Vec::<String>::deserialize(deserializer)?;
        let listed = names
            .iter()
            .map(|name| {
                Slot::from_key(name).ok_or_else(|| {
                    serde::de::Error::custom(format!("{name:?} is not a status bar button"))
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self::from_listed(&listed))
    }
}

#[cfg(test)]
mod tests;
