//! Uebersetzung der Texte, die das Plugin selbst auf der Taste anzeigt.
//! Sprachen wie in OpenDeck (translations/): en, de, ko, pt_BR, sv, uk. Fallback: Englisch.
//! Der Property Inspector hat seine eigene Tabelle (pi/index.html).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    De,
    Ko,
    PtBr,
    Sv,
    Uk,
}

impl Lang {
    /// Aus Sprachcodes wie "de", "de-DE", "pt_BR", "pt-br", "ko_KR".
    pub fn parse(code: &str) -> Lang {
        let c = code.trim().to_ascii_lowercase().replace('-', "_");
        match c.split('_').next().unwrap_or("") {
            "de" => Lang::De,
            "ko" => Lang::Ko,
            "pt" => Lang::PtBr,
            "sv" => Lang::Sv,
            "uk" => Lang::Uk,
            _ => Lang::En,
        }
    }

    /// Sprache aus dem `-info`-JSON, das OpenDeck beim Start uebergibt.
    pub fn from_info(info: &str) -> Lang {
        serde_json::from_str::<serde_json::Value>(info)
            .ok()
            .and_then(|v| v["application"]["language"].as_str().map(Lang::parse))
            .unwrap_or_default()
    }

    /// Hinweis auf einer Taste, fuer die noch nichts eingetragen ist
    pub fn no_address(self) -> &'static str {
        match self {
            Lang::En => "No address",
            Lang::De => "Keine Adresse",
            Lang::Ko => "주소 없음",
            Lang::PtBr => "Sem endereço",
            Lang::Sv => "Ingen adress",
            Lang::Uk => "Немає адреси",
        }
    }

    /// Ordner mit den Suchbegriffen fuer Emojis in emojibase-data
    pub fn emoji_data(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::De => "de",
            Lang::Ko => "ko",
            Lang::PtBr => "pt",
            Lang::Sv => "sv",
            Lang::Uk => "uk",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_codes() {
        for (code, lang) in [
            ("de", Lang::De),
            ("de-DE", Lang::De),
            ("pt_BR", Lang::PtBr),
            ("ko_KR", Lang::Ko),
            ("sv", Lang::Sv),
            ("uk", Lang::Uk),
            ("fr", Lang::En),
            ("", Lang::En),
        ] {
            assert_eq!(Lang::parse(code), lang, "{code}");
        }
    }

    #[test]
    fn reads_info_json() {
        let info = r#"{"application":{"language":"sv"}}"#;
        assert_eq!(Lang::from_info(info), Lang::Sv);
        assert_eq!(Lang::from_info("kaputt"), Lang::En);
    }
}
