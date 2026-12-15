//! The search in sentences (lot SH-11): « les pdf de cette semaine partout » read as the
//! search's own tokens (lot E-15), the words left as the name searched. Read on the machine,
//! word by word, without the model: the same sentence gives the same tokens, at once, and
//! nothing leaves the machine. Only a sentence that names at least one token is read; any other
//! search stays as typed. What was understood shows under the tokens, and can be taken back.

use std::collections::BTreeSet;

use crate::filter::{DateFilter, Filters, KindFilter, Scope, SizeFilter};

/// A sentence read: its tokens, and the name searched.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    pub kinds: BTreeSet<KindFilter>,
    pub date: Option<DateFilter>,
    pub size: Option<SizeFilter>,
    pub everywhere: bool,
    /// The words that name no token, as typed: the name searched.
    pub needle: String,
}

impl Reading {
    /// The search's tokens with this reading's on top of `filters`.
    pub fn applied(&self, filters: &Filters) -> Filters {
        let mut filters = filters.clone();
        if !self.kinds.is_empty() {
            filters.kinds = self.kinds.clone();
        }
        filters.date = self.date.or(filters.date);
        filters.size = self.size.or(filters.size);
        if self.everywhere {
            filters.scope = Scope::Subfolders;
        }
        filters
    }
}

/// Lower case, without accents and apostrophes' elisions: « Vidéos » as « videos »,
/// « d'hier » as « hier ».
fn folded(word: &str) -> String {
    let word = word.to_lowercase();
    let word = match word.split_once(['\'', '’']) {
        Some((head, tail)) if head.chars().count() <= 2 => tail.to_owned(),
        _ => word,
    };
    word.chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

/// The kind a word names.
fn kind(word: &str) -> Option<KindFilter> {
    Some(match word {
        "image" | "images" | "photo" | "photos" | "png" | "jpg" | "jpeg" | "capture"
        | "captures" | "picture" | "pictures" => KindFilter::Image,
        "document" | "documents" | "doc" | "docs" | "pdf" | "pdfs" | "texte" | "textes"
        | "text" => KindFilter::Document,
        "video" | "videos" | "film" | "films" | "mp4" | "movie" | "movies" => KindFilter::Video,
        "musique" | "musiques" | "audio" | "audios" | "son" | "sons" | "chanson" | "chansons"
        | "mp3" | "music" | "song" | "songs" => KindFilter::Audio,
        "archive" | "archives" | "zip" | "zips" | "tar" => KindFilter::Archive,
        "dossier" | "dossiers" | "repertoire" | "repertoires" | "folder" | "folders" => {
            KindFilter::Folder
        }
        _ => return None,
    })
}

/// The date a word names; « semaine » alone or after « cette », the same.
fn date(word: &str) -> Option<DateFilter> {
    Some(match word {
        "aujourd'hui" | "aujourdhui" | "today" => DateFilter::Today,
        "hier" | "semaine" | "yesterday" | "week" => DateFilter::Week,
        "mois" | "month" => DateFilter::Month,
        "annee" | "year" => DateFilter::Year,
        _ => return None,
    })
}

/// The size a word names.
fn size(word: &str) -> Option<SizeFilter> {
    Some(match word {
        "gros" | "grosse" | "grosses" | "lourd" | "lourds" | "lourde" | "lourdes"
        | "volumineux" | "volumineuse" | "volumineuses" | "big" | "large" | "huge" => {
            SizeFilter::Large
        }
        "moyen" | "moyens" | "moyenne" | "moyennes" | "medium" => SizeFilter::Medium,
        "petit" | "petits" | "petite" | "petites" | "leger" | "legers" | "legere" | "legeres"
        | "small" | "tiny" => SizeFilter::Small,
        _ => return None,
    })
}

/// Whether a word says the subfolders too.
fn everywhere(word: &str) -> bool {
    matches!(
        word,
        "partout" | "sous-dossiers" | "sous-dossier" | "everywhere" | "subfolders" | "recursively"
    )
}

/// The words that only link the others: dropped from the name searched when the sentence is
/// read.
fn linking(word: &str) -> bool {
    matches!(
        word,
        "le" | "la"
            | "les"
            | "l"
            | "un"
            | "une"
            | "des"
            | "de"
            | "du"
            | "d"
            | "mes"
            | "mon"
            | "ma"
            | "ce"
            | "cet"
            | "cette"
            | "ces"
            | "en"
            | "dans"
            | "depuis"
            | "sur"
            | "avec"
            | "qui"
            | "que"
            | "et"
            | "ou"
            | "tous"
            | "toutes"
            | "tout"
            | "trouve"
            | "trouver"
            | "cherche"
            | "chercher"
            | "montre"
            | "montrer"
            | "affiche"
            | "fichier"
            | "fichiers"
            | "modifie"
            | "modifies"
            | "modifiee"
            | "modifiees"
            | "cree"
            | "crees"
            | "creee"
            | "creees"
            | "plus"
            | "tres"
            | "par"
            | "pour"
            | "ici"
            | "the"
            | "my"
            | "a"
            | "an"
            | "of"
            | "from"
            | "in"
            | "this"
            | "last"
            | "all"
            | "and"
            | "or"
            | "with"
            | "files"
            | "file"
            | "find"
            | "show"
            | "modified"
            | "created"
            | "since"
            | "derniere"
            | "dernier"
            | "derniers"
            | "dernieres"
    )
}

/// `sentence` read as tokens, or `None` when it names none (a name searched as typed).
pub fn read(sentence: &str) -> Option<Reading> {
    let mut reading = Reading::default();
    let mut found = false;
    let mut kept: Vec<&str> = Vec::new();
    let words: Vec<&str> = sentence.split_whitespace().collect();
    for (index, word) in words.iter().enumerate() {
        let trimmed = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '\'');
        let plain = folded(trimmed);
        // « sous dossiers », two words.
        let next = words.get(index + 1).map(|w| folded(w));
        if plain == "sous" && next.as_deref().is_some_and(|n| n.starts_with("dossier")) {
            reading.everywhere = true;
            found = true;
            continue;
        }
        if plain.starts_with("dossier") && index > 0 && folded(words[index - 1]) == "sous" {
            continue;
        }
        if let Some(kind) = kind(&plain) {
            reading.kinds.insert(kind);
        } else if let Some(date) = date(&plain) {
            reading.date = Some(date);
        } else if let Some(size) = size(&plain) {
            reading.size = Some(size);
        } else if everywhere(&plain) {
            reading.everywhere = true;
        } else {
            if !linking(&plain) && !trimmed.is_empty() {
                kept.push(trimmed);
            }
            continue;
        }
        found = true;
    }
    found.then(|| Reading {
        needle: kept.join(" "),
        ..reading
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_is_read_as_the_tokens_it_names_and_the_name_left() {
        let reading = read("les PDF de cette semaine partout").expect("read");
        assert_eq!(reading.kinds, BTreeSet::from([KindFilter::Document]));
        assert_eq!(reading.date, Some(DateFilter::Week));
        assert!(reading.everywhere);
        assert_eq!(reading.needle, "");
        let reading = read("grosses vidéos du mois dans les sous dossiers").expect("read");
        assert_eq!(reading.kinds, BTreeSet::from([KindFilter::Video]));
        assert_eq!(reading.size, Some(SizeFilter::Large));
        assert_eq!(reading.date, Some(DateFilter::Month));
        assert!(reading.everywhere);
        let reading = read("photos de vacances d'hier").expect("read");
        assert_eq!(reading.kinds, BTreeSet::from([KindFilter::Image]));
        assert_eq!(reading.date, Some(DateFilter::Week));
        assert_eq!(reading.needle, "vacances");
        let reading = read("big videos from this year").expect("read");
        assert_eq!(reading.size, Some(SizeFilter::Large));
        assert_eq!(reading.date, Some(DateFilter::Year));
    }

    #[test]
    fn a_name_that_names_no_token_stays_as_typed() {
        assert_eq!(read("facture edf"), None);
        assert_eq!(read("rapport"), None);
        assert_eq!(read(""), None);
    }

    #[test]
    fn the_reading_goes_over_the_tokens_chosen() {
        let chosen = Filters {
            size: Some(SizeFilter::Small),
            ..Filters::default()
        };
        let reading = read("images partout").expect("read");
        let filters = reading.applied(&chosen);
        assert_eq!(filters.kinds, BTreeSet::from([KindFilter::Image]));
        assert_eq!(filters.size, Some(SizeFilter::Small));
        assert_eq!(filters.scope, Scope::Subfolders);
    }
}
