//! Typed reads from one TOML table, each problem named by its dotted key,
//! and every key the reader did not ask for reported as unknown.
use super::Problem;
use toml_edit::{Item, TableLike, Value};

/// The longest name, id, or other short text kept.
pub(super) const MAX_TEXT: usize = 256;
/// The longest goal or prompt kept.
pub(super) const MAX_LONG_TEXT: usize = 8 * 1024;

/// A key that is either a switch or a table of settings.
pub(super) enum Switch<'a> {
    Flag(bool),
    Table(&'a dyn TableLike),
}

pub(super) struct Fields<'a> {
    table: &'a dyn TableLike,
    prefix: String,
    asked: Vec<&'static str>,
}

impl<'a> Fields<'a> {
    pub(super) fn new(table: &'a dyn TableLike, prefix: impl Into<String>) -> Self {
        Self {
            table,
            prefix: prefix.into(),
            asked: Vec::new(),
        }
    }

    pub(super) fn field(&self, key: &str) -> String {
        if self.prefix.is_empty() {
            key.to_owned()
        } else {
            format!("{}.{key}", self.prefix)
        }
    }

    fn get(&mut self, key: &'static str) -> Option<&'a Item> {
        self.asked.push(key);
        self.table.get(key).filter(|item| !item.is_none())
    }

    fn value(
        &mut self,
        key: &'static str,
        expected: &'static str,
    ) -> Result<Option<&'a Value>, Problem> {
        match self.get(key) {
            None => Ok(None),
            Some(item) => item.as_value().map(Some).ok_or_else(|| Problem::Type {
                field: self.field(key),
                expected,
            }),
        }
    }

    /// Text of at most `limit` characters; blank text reads as absent.
    pub(super) fn text_up_to(
        &mut self,
        key: &'static str,
        limit: usize,
    ) -> Result<Option<String>, Problem> {
        let Some(value) = self.value(key, "a string")? else {
            return Ok(None);
        };
        let text = value.as_str().ok_or_else(|| Problem::Type {
            field: self.field(key),
            expected: "a string",
        })?;
        if text.chars().count() > limit {
            return Err(Problem::TooLong {
                field: self.field(key),
                limit,
            });
        }
        Ok(Some(text.trim().to_owned()).filter(|text| !text.is_empty()))
    }

    pub(super) fn text(&mut self, key: &'static str) -> Result<Option<String>, Problem> {
        self.text_up_to(key, MAX_TEXT)
    }

    pub(super) fn required(&mut self, key: &'static str) -> Result<String, Problem> {
        self.text(key)?.ok_or_else(|| Problem::Empty {
            field: self.field(key),
        })
    }

    pub(super) fn flag(&mut self, key: &'static str) -> Result<Option<bool>, Problem> {
        let Some(value) = self.value(key, "true or false")? else {
            return Ok(None);
        };
        value.as_bool().map(Some).ok_or_else(|| Problem::Type {
            field: self.field(key),
            expected: "true or false",
        })
    }

    /// A non-negative, finite amount, written as an integer or a float.
    pub(super) fn amount(&mut self, key: &'static str) -> Result<Option<f64>, Problem> {
        let Some(value) = self.value(key, "a number")? else {
            return Ok(None);
        };
        #[allow(clippy::cast_precision_loss)]
        let amount = value
            .as_float()
            .or_else(|| value.as_integer().map(|n| n as f64))
            .ok_or_else(|| Problem::Type {
                field: self.field(key),
                expected: "a number",
            })?;
        if !amount.is_finite() || amount < 0. {
            return Err(Problem::Amount {
                field: self.field(key),
            });
        }
        Ok(Some(amount))
    }

    pub(super) fn count(&mut self, key: &'static str, max: u32) -> Result<Option<u32>, Problem> {
        let Some(value) = self.value(key, "a whole number")? else {
            return Ok(None);
        };
        value
            .as_integer()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n <= max)
            .map(Some)
            .ok_or_else(|| Problem::Type {
                field: self.field(key),
                expected: "a whole number in range",
            })
    }

    /// A word from a closed set, parsed by `parse`.
    pub(super) fn choice<T>(
        &mut self,
        key: &'static str,
        expected: &'static str,
        parse: impl Fn(&str) -> Option<T>,
    ) -> Result<Option<T>, Problem> {
        let Some(text) = self.text(key)? else {
            return Ok(None);
        };
        parse(&text).map(Some).ok_or_else(|| Problem::UnknownValue {
            field: self.field(key),
            value: text,
            expected,
        })
    }

    /// A key that holds a word or a list of words; `None` when absent.
    pub(super) fn text_or_strings(
        &mut self,
        key: &'static str,
        limit: usize,
    ) -> Result<Option<super::tuning::Either>, Problem> {
        let is_list = self
            .value(key, "a string or an array of strings")?
            .is_some_and(Value::is_array);
        if is_list {
            Ok(self.strings(key, limit)?.map(super::tuning::Either::List))
        } else {
            Ok(self.text(key)?.map(super::tuning::Either::Text))
        }
    }

    /// An array of strings, blank ones dropped; `None` when absent.
    pub(super) fn strings(
        &mut self,
        key: &'static str,
        limit: usize,
    ) -> Result<Option<Vec<String>>, Problem> {
        let Some(value) = self.value(key, "an array of strings")? else {
            return Ok(None);
        };
        let wrong = || Problem::Type {
            field: self.field(key),
            expected: "an array of strings",
        };
        let array = value.as_array().ok_or_else(wrong)?;
        if array.len() > limit {
            return Err(Problem::TooMany { field: key, limit });
        }
        array
            .iter()
            .map(|value| {
                let text = value.as_str().ok_or_else(wrong)?.trim();
                if text.chars().count() > MAX_TEXT {
                    return Err(Problem::TooLong {
                        field: self.field(key),
                        limit: MAX_TEXT,
                    });
                }
                Ok(text.to_owned())
            })
            .filter(|text| !matches!(text, Ok(text) if text.is_empty()))
            .collect::<Result<_, _>>()
            .map(Some)
    }

    pub(super) fn table(
        &mut self,
        key: &'static str,
    ) -> Result<Option<&'a dyn TableLike>, Problem> {
        match self.get(key) {
            None => Ok(None),
            Some(item) => item.as_table_like().map(Some).ok_or_else(|| Problem::Type {
                field: self.field(key),
                expected: "a table",
            }),
        }
    }

    /// `true`/`false`, or a table.
    pub(super) fn switch(&mut self, key: &'static str) -> Result<Option<Switch<'a>>, Problem> {
        let Some(item) = self.get(key) else {
            return Ok(None);
        };
        if let Some(on) = item.as_bool() {
            return Ok(Some(Switch::Flag(on)));
        }
        item.as_table_like()
            .map(|table| Some(Switch::Table(table)))
            .ok_or_else(|| Problem::Type {
                field: self.field(key),
                expected: "true, false, or a table",
            })
    }

    /// The tables of an array of tables, `[[key]]`, or of an inline array.
    pub(super) fn tables(
        &mut self,
        key: &'static str,
        limit: usize,
    ) -> Result<Vec<&'a dyn TableLike>, Problem> {
        let wrong = Problem::Type {
            field: self.field(key),
            expected: "an array of tables",
        };
        let tables: Vec<&dyn TableLike> = match self.get(key) {
            None => return Ok(Vec::new()),
            Some(Item::ArrayOfTables(array)) => array.iter().map(|t| t as &dyn TableLike).collect(),
            Some(Item::Value(Value::Array(array))) => array
                .iter()
                .map(|value| value.as_inline_table().map(|t| t as &dyn TableLike))
                .collect::<Option<_>>()
                .ok_or(wrong)?,
            Some(_) => return Err(wrong),
        };
        if tables.len() > limit {
            return Err(Problem::TooMany { field: key, limit });
        }
        Ok(tables)
    }

    /// Refuses keys nobody asked for, so a typo is not silently ignored.
    pub(super) fn finish(self) -> Result<(), Problem> {
        match self.table.iter().find(|(key, _)| !self.asked.contains(key)) {
            Some((key, _)) => Err(Problem::UnknownKey {
                field: self.field(key),
            }),
            None => Ok(()),
        }
    }
}
