use crate::__bundled::codemirror_history::HistoryPolicy as Config;

/// No wall clock is read by the native editor. Configured histories use the
/// upstream clock reset value, except when the host sets an explicit boundary.
#[derive(Clone, Copy, Debug, Default)]
pub(super) enum Clock {
    #[default]
    Reset,
    Boundary,
    Missing,
    At(u64),
}

impl Clock {
    pub fn recorded(time: Option<u64>) -> Self {
        time.map_or(Self::Missing, Self::At)
    }

    pub fn within(self, now: Option<u64>, config: Option<&Config>) -> bool {
        let before = match self {
            Self::At(time) => time,
            Self::Reset if config.is_some() => 0,
            _ => return false,
        };
        let Some(now) = now else { return false };
        match now.checked_sub(before) {
            Some(elapsed) => {
                elapsed < config.map_or(Config::DEFAULT_DELAY, |policy| policy.new_group_delay)
            }
            None => config.is_some(),
        }
    }

    pub fn joins_composition(self, now: Option<u64>, config: Option<&Config>) -> bool {
        if config.is_some() {
            !matches!(self, Self::Boundary)
        } else {
            matches!((self, now), (Self::At(before), Some(now)) if now >= before)
        }
    }

    pub fn isolated(self, config: Option<&Config>) -> Self {
        match self {
            Self::Boundary => Self::Boundary,
            Self::At(0) if config.is_some() => Self::At(0),
            _ => Self::Reset,
        }
    }
}
