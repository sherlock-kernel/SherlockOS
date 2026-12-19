//! PBAP's phone book and the numbers compared.

use phone::number::{self, Book};
use phone::vcard;

#[test]
fn a_phone_book_is_read() {
    let contacts = vcard::parse(include_bytes!("fixtures/phonebook.vcf")).unwrap();
    let names: Vec<&str> = contacts.iter().map(|c| c.name.as_str()).collect();
    // The card without a number is left out; N gives the name when FN is missing; 2.1's
    // quoted-printable is decoded across its soft line break.
    assert_eq!(
        names,
        ["Claire Martin", "Dr Jean-François Dupont", "Éloïse Léa"]
    );
    assert_eq!(contacts[0].numbers, ["+33 6 12 34 56 78", "01 23 45 67 89"]);
    assert_eq!(contacts[2].numbers, ["+1 (555) 010-0199"]);
    // Grouped or not, `mailto:` dropped, each address once.
    assert_eq!(
        contacts[0].emails,
        ["claire@example.org", "c.martin@example.com"]
    );
    assert!(contacts[1].emails.is_empty());
}

#[test]
fn numbers_meet_in_their_national_and_international_forms() {
    assert!(number::same("+33 6 12 34 56 78", "06 12 34 56 78"));
    assert!(number::same("+33612345678", "0033 612345678"));
    assert!(!number::same("06 12 34 56 78", "06 12 34 56 79"));
    assert!(!number::same("", ""));
    assert!(number::same("3631", "36 31"));
    assert_eq!(
        number::dialable(" +33 (0)6 12 "),
        Some("+33061 2".replace(' ', ""))
    );
    assert_eq!(number::dialable("*#06#"), Some("*#06#".to_owned()));
    assert_eq!(number::dialable("06+12"), None);
    assert_eq!(number::dialable("abc"), None);
    assert_eq!(number::dialable(&"1".repeat(40)), None);
}

#[test]
fn the_book_names_a_number() {
    let contacts = vcard::parse(include_bytes!("fixtures/phonebook.vcf")).unwrap();
    let book = Book::new(&contacts);
    assert_eq!(book.name("0612345678"), Some("Claire Martin"));
    assert_eq!(book.name("+33 1 23 45 67 89"), Some("Claire Martin"));
    assert_eq!(book.name("+1 555 010 0199"), Some("Éloïse Léa"));
    assert_eq!(book.name("0700000000"), None);
    assert_eq!(book.name("Inconnu"), None);
}

#[test]
fn a_huge_book_is_bounded() {
    let card = "BEGIN:VCARD\nVERSION:3.0\nFN:A\nTEL:0612345678\nEND:VCARD\n";
    let book = card.repeat(vcard::CONTACTS_MAX + 10);
    assert_eq!(
        vcard::parse(book.as_bytes()).unwrap().len(),
        vcard::CONTACTS_MAX
    );
    assert!(vcard::parse(&vec![b' '; vcard::MAX + 1]).is_none());
    let many = format!(
        "BEGIN:VCARD\nFN:B\n{}END:VCARD\n",
        (0..40)
            .map(|i| format!("TEL:06123456{i:02}\n"))
            .collect::<String>()
    );
    assert_eq!(
        vcard::parse(many.as_bytes()).unwrap()[0].numbers.len(),
        vcard::NUMBERS_MAX
    );
}
