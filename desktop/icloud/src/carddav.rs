//! iCloud's contacts over CardDAV (lot IC-12, `dav`): the account's address book, with the same
//! app-specific password as the calendars. The principal at `contacts.icloud.com`, its
//! `addressbook-home-set` (on a host of Apple's), the address books of the home, then each
//! one's cards: their addresses by a `PROPFIND`, the cards by `addressbook-multiget`, 100 at a
//! time. Read-only.

use crate::dav::{Dav, escape};
use crate::error::Error;
use crate::vcard::{self, Contact};

/// The cards asked in one `addressbook-multiget`.
const BATCH: usize = 100;
/// The most contacts kept.
pub const MAX_CONTACTS: usize = 20_000;

/// An address book of the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressBook {
    pub id: String,
    /// Apple's tag of its contents: the same tag, the same cards.
    pub ctag: String,
}

impl Dav {
    /// The address books of the account.
    pub fn address_books(&self) -> Result<Vec<AddressBook>, Error> {
        let root = self.endpoints().carddav.clone();
        let principal = self.principal("carddav-principal", &root)?;
        let home = self
            .propfind(
                "carddav-home",
                &principal,
                "0",
                "<card:addressbook-home-set/>",
            )?
            .into_iter()
            .find_map(|r| r.addressbook_home)
            .ok_or_else(|| Error::unexpected("carddav-home", 207, "home"))?;
        Ok(self
            .propfind(
                "carddav-books",
                &home,
                "1",
                "<d:resourcetype/><cs:getctag/>",
            )?
            .into_iter()
            .filter(|r| r.kinds.iter().any(|k| k == "addressbook"))
            .take(20)
            .map(|r| AddressBook {
                ctag: r.ctag.unwrap_or_default().chars().take(256).collect(),
                id: r.href,
            })
            .collect())
    }

    /// The contacts of `book`.
    pub fn contacts(&self, book: &str) -> Result<Vec<Contact>, Error> {
        let cards: Vec<String> = self
            .propfind("carddav-cards", book, "1", "<d:getetag/>")?
            .into_iter()
            .map(|r| r.href)
            .filter(|href| href.trim_end_matches('/') != book.trim_end_matches('/'))
            .take(MAX_CONTACTS)
            .collect();
        let mut contacts = Vec::new();
        for batch in cards.chunks(BATCH) {
            let hrefs: String = batch
                .iter()
                .map(|href| format!("<d:href>{}</d:href>", escape(&path_of(href))))
                .collect();
            let body = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
                 <card:addressbook-multiget xmlns:d=\"DAV:\" xmlns:card=\"urn:ietf:params:xml:ns:carddav\">\
                 <d:prop><d:getetag/><card:address-data/></d:prop>{hrefs}</card:addressbook-multiget>"
            );
            for resource in self.report("carddav-contacts", book, &body)? {
                if let Some(data) = resource.data {
                    contacts.extend(vcard::parse(&data));
                }
            }
        }
        contacts.truncate(MAX_CONTACTS);
        Ok(contacts)
    }
}

/// The path of an absolute address, as `href` names a resource of the same server.
fn path_of(href: &str) -> String {
    match href.find("://") {
        Some(scheme) => href[scheme + 3..]
            .find('/')
            .map_or_else(|| "/".to_owned(), |i| href[scheme + 3 + i..].to_owned()),
        None => href.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_of_an_address() {
        assert_eq!(
            path_of("https://p42-contacts.icloud.com:443/1/carddavhome/card/a.vcf"),
            "/1/carddavhome/card/a.vcf"
        );
        assert_eq!(path_of("/a.vcf"), "/a.vcf");
    }
}
