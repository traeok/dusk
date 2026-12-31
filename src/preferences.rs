use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    pub density: Density,
    pub auto_hide_sidebar: bool,
    pub date_format: DateFormat,
    pub previous_date_format: Option<DateFormat>,
    pub theme: Theme,
    pub summaries_enabled: bool,
    pub preview_summary: bool,
    pub redact_sensitive_data: bool,
    pub provider: Provider,
    pub models: BTreeMap<Provider, String>,
    pub thinking: BTreeMap<Provider, ThinkingLevel>,
    pub tone: Tone,
    pub perspective: Perspective,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            density: Density::default(),
            auto_hide_sidebar: false,
            date_format: DateFormat::default(),
            previous_date_format: None,
            theme: Theme::default(),
            summaries_enabled: false,
            preview_summary: true,
            redact_sensitive_data: true,
            provider: Provider::default(),
            models: BTreeMap::new(),
            thinking: BTreeMap::new(),
            tone: Tone::default(),
            perspective: Perspective::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Tone {
    #[default]
    Concise,
    Optimistic,
    Neutral,
    Professional,
    Casual,
    Empathetic,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Perspective {
    #[default]
    Infer,
    FirstPerson,
    ThirdPerson,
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
    Ocean,
    Forest,
    Rose,
    Frost,
}

impl Theme {
    pub fn is_light(self) -> bool {
        matches!(self, Self::Linen | Self::Rose | Self::Frost)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ThinkingLevel {
    Off,
    Minimal,
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl ThinkingLevel {
    pub fn value(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
        }
    }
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
