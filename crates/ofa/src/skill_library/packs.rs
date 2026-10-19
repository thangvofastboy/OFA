//! Packs: a handful of categories turned on or off together for one kind of
//! work, so a marketing team does not tick each category by hand.
use super::{Category, Error, Result};
use crate::i18n::trk;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pack {
    pub(crate) id: &'static str,
    pub(crate) label: &'static str,
    pub(crate) categories: &'static [Category],
}

/// Every pack, in the order the Skills tab shows them.
pub(crate) const PACKS: &[Pack] = &[
    Pack {
        id: "developer",
        label: trk("Developer"),
        categories: &[
            Category::Quality,
            Category::Testing,
            Category::Planning,
            Category::Security,
            Category::Context,
            Category::Languages,
            Category::DevOps,
        ],
    },
    Pack {
        id: "web",
        label: trk("Web and apps"),
        categories: &[
            Category::Frontend,
            Category::Design,
            Category::Quality,
            Category::Testing,
        ],
    },
    Pack {
        id: "marketing",
        label: trk("Marketing"),
        categories: &[Category::Marketing, Category::Business, Category::Design],
    },
    Pack {
        id: "business",
        label: trk("Business"),
        categories: &[Category::Business, Category::Finance, Category::Planning],
    },
    Pack {
        id: "data",
        label: trk("Data"),
        categories: &[Category::Data, Category::Languages, Category::Quality],
    },
];

impl Pack {
    pub(crate) fn parse(id: &str) -> Result<Self> {
        PACKS
            .iter()
            .copied()
            .find(|pack| pack.id == id)
            .ok_or_else(|| Error::NoPack(id.to_owned()))
    }
}
