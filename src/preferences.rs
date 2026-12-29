use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    pub density: Density,
    pub date_format: DateFormat,
    pub theme: Theme,
    pub provider: Provider,
    pub models: BTreeMap<Provider, String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Density {
    Compact,
    #[default]
    Default,
    Roomy,
}

impl Density {
    pub fn height(self) -> f32 {
        match self {
            Self::Compact => 34.,
            Self::Default => 50.,
            Self::Roomy => 62.,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum DateFormat {
    #[default]
    #[serde(rename = "YYYY-MM-DD")]
    Iso,
    #[serde(rename = "DD.MM.YYYY")]
    DayFirst,
    #[serde(rename = "MM-DD-YYYY")]
    MonthFirst,
    #[serde(rename = "MMM D, YYYY")]
    Written,
}

impl DateFormat {
    // Distinct separators keep existing daily filenames unambiguous after switching.
    pub const ALL: [Self; 4] = [Self::Iso, Self::DayFirst, Self::MonthFirst, Self::Written];

    fn pattern(self) -> &'static str {
        match self {
            Self::Iso => "%Y-%m-%d",
            Self::DayFirst => "%d.%m.%Y",
            Self::MonthFirst => "%m-%d-%Y",
            Self::Written => "%b %-d, %Y",
        }
    }

    pub fn format(self, date: NaiveDate) -> String {
        date.format(self.pattern()).to_string()
    }

    pub fn parse(title: &str) -> Option<NaiveDate> {
        Self::ALL.into_iter().find_map(|format| {
            let date = NaiveDate::parse_from_str(title, format.pattern()).ok()?;
            (format.format(date) == title).then_some(date)
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Theme {
    #[default]
    Dusk,
    Aurora,
    Ember,
    Linen,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Provider {
    #[default]
    Omp,
    Claude,
    Codex,
}

impl Provider {
    pub fn name(self) -> &'static str {
        match self {
            Self::Omp => "Oh My Pi",
            Self::Claude => "Claude Code",
            Self::Codex => "Codex CLI",
        }
    }

    pub fn binary(self) -> &'static str {
        match self {
            Self::Omp => "omp",
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}
