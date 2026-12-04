//! Runtime language for presentation. Document content and storage keys bypass this API.
use std::sync::atomic::{AtomicBool, Ordering};
include!(concat!(env!("OUT_DIR"), "/messages.rs"));

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    En,
    Ru,
}

/// A plugin contributes this listener to receive applied language changes on the UI thread.
#[derive(Clone)]
pub struct LanguageChanged(pub std::rc::Rc<dyn Fn(Language)>);

impl Language {
    pub fn resolve<'a>(preference: &str, system: impl IntoIterator<Item = &'a str>) -> Self {
        match preference {
            "ru" => Self::Ru,
            "en" => Self::En,
            _ if system.into_iter().any(|tag| {
                tag.split(['-', '_', '.'])
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case("ru"))
            }) =>
            {
                Self::Ru
            }
            _ => Self::En,
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Ru => "ru",
        }
    }
}

static RUSSIAN: AtomicBool = AtomicBool::new(false);
pub fn current() -> Language {
    if RUSSIAN.load(Ordering::Relaxed) {
        Language::Ru
    } else {
        Language::En
    }
}
pub fn select(language: Language) {
    RUSSIAN.store(language == Language::Ru, Ordering::Relaxed);
}
/// For catalog identifiers contributed by registries. Unknown extension labels pass through.
pub fn translate(id: &str) -> &str {
    if current() == Language::Ru {
        russian(id)
    } else {
        id
    }
}

impl Language {
    pub fn number(self, value: &icu_decimal::input::Decimal) -> String {
        use icu_locale_core::locale;
        let locale = match self {
            Self::En => locale!("en"),
            Self::Ru => locale!("ru"),
        };
        icu_decimal::DecimalFormatter::try_new(locale.into(), Default::default())
            .expect("bundled English and Russian number data")
            .format(value)
            .to_string()
    }

    /// Keep minor units exact, including currencies that use zero or three decimal places.
    pub fn amount(self, minor: i64, digits: u8, currency: &str) -> String {
        let scale = -i16::from(digits);
        let mut value = icu_decimal::input::Decimal::from(minor);
        value.multiply_pow10(scale);
        value.pad_end(scale);
        let number = self.number(&value);
        match self {
            Self::En => format!("{currency} {number}"),
            Self::Ru => format!("{number} {currency}"),
        }
    }

    pub fn date(self, date: chrono::NaiveDate) -> String {
        date.format(match self {
            Self::En => "%m/%d/%Y",
            Self::Ru => "%d.%m.%Y",
        })
        .to_string()
    }

    #[doc(hidden)]
    pub fn format_plural(self, count: u64, english: [&str; 2], russian: [&str; 3]) -> String {
        let index = self.plural_index(count);
        let form = match self {
            Self::En => english[index],
            Self::Ru => russian[index],
        };
        form.replace("{count}", &self.number(&count.into()))
    }

    fn plural_index(self, count: u64) -> usize {
        match self {
            Self::En => usize::from(count != 1),
            Self::Ru if count % 10 == 1 && count % 100 != 11 => 0,
            Self::Ru if (2..=4).contains(&(count % 10)) && !(12..=14).contains(&(count % 100)) => 1,
            Self::Ru => 2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolves_system_list_and_override() {
        for (preference, locales, expected) in [
            ("system", vec!["en-US", "RU-ru"], Language::Ru),
            ("system", vec!["rue"], Language::En),
            ("bad preference", vec!["ru_RU.UTF-8"], Language::Ru),
            ("system", vec![], Language::En),
            ("en", vec!["ru"], Language::En),
            ("ru", vec!["fr"], Language::Ru),
        ] {
            assert_eq!(Language::resolve(preference, locales), expected);
        }
    }

    #[test]
    fn formats_the_same_values_in_both_languages() {
        let date = chrono::NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
        assert_eq!(Language::Ru.date(date), "04.12.2026");
        assert_eq!(Language::En.date(date), "12/04/2026");
        assert_eq!(Language::Ru.amount(-1234567, 2, "RUB"), "-12 345,67 RUB");
        assert_eq!(Language::En.amount(1000, 3, "KWD"), "KWD 1.000");
        assert_eq!(
            [0, 1, 2, 5, 11, 12, 14, 21, 22].map(|n| Language::Ru.plural_index(n)),
            [2, 0, 1, 2, 2, 2, 2, 0, 1]
        );
    }
}
