//! The store's applications for the packages server (lot ST-07, ADR 0065): the merged catalog
//! (`app-catalog`) searched and read; the plan of one application, `sherlockos-update app plan
//! add|remove <source>:<id>`; that plan applied by its unit, `sherlockos-app@….service`, started
//! by `systemctl start --no-block` (polkit asks the administrator's password, as for Control
//! Room's modules), its end read from `/var/lib/sherlockos-update/app`. The server never runs
//! pacman nor flatpak for an application: `sherlockos-update` does, as root, in its unit.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use app_catalog::{App, Block, Bounds, Catalog, Installation, Locations, load_catalog};
use serde_json::{Value, json};

use crate::own_server::plain;
use crate::pacman::{Pacman, package_name, run};

/// Applications found at most.
pub const MAX_FOUND: usize = 20;
/// Bytes of a description given at most.
const MAX_DESCRIPTION: usize = 4000;
/// How long a plan may take (Flathub is asked for the sizes), and the start of the unit (polkit
/// waits for the password).
const PLAN_TIMEOUT: Duration = Duration::from_secs(120);
const START_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// How long the unit's run is followed; it goes on after, in the system.
const FOLLOW_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// How long a unit may stay inactive without a word in the state before it is said lost.
const QUIET: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(250);

/// Where the store's catalog is, and systemd's `systemctl`: the system's, fakes in the tests.
#[derive(Debug, Clone)]
pub struct Store {
    pub catalog: Locations,
    pub systemctl: PathBuf,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            catalog: Locations::system(),
            systemctl: PathBuf::from("/usr/bin/systemctl"),
        }
    }
}

impl Store {
    /// The applications, as the store shows them: blocking, a few hundred milliseconds from the
    /// cached index.
    pub fn load(&self) -> Catalog {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
            .unwrap_or_else(|| String::from("C"));
        load_catalog(&self.catalog, &Bounds::default(), &locale)
    }
}

/// `<source>:<id>` as `sherlockos-update app` takes it: `arch:<package>` or `flathub:<app id>`.
pub fn target(text: &str) -> Result<String, String> {
    let ok = match text.split_once(':') {
        Some(("arch", name)) => package_name(name).is_ok(),
        Some(("flathub", id)) => flatpak_id(id),
        _ => false,
    };
    if ok {
        Ok(text.to_owned())
    } else {
        Err(format!(
            "application invalide « {} » : arch:<paquet> ou flathub:<id>",
            plain(text, 64)
        ))
    }
}

/// A Flatpak application id: three elements at least, of letters, digits and `_`, never
/// starting with a digit; a dash in the last one only.
fn flatpak_id(id: &str) -> bool {
    let parts: Vec<&str> = id.split('.').collect();
    id.len() <= 255
        && parts.len() >= 3
        && parts.iter().enumerate().all(|(i, part)| {
            part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && part.chars().all(|c| {
                    c.is_ascii_alphanumeric() || c == '_' || (c == '-' && i == parts.len() - 1)
                })
        })
}

/// Lower case, without accents: « Éditeur » is found by « editeur ».
fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for c in text.to_lowercase().chars() {
        match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => folded.push('a'),
            'ç' => folded.push('c'),
            'è' | 'é' | 'ê' | 'ë' => folded.push('e'),
            'ì' | 'í' | 'î' | 'ï' => folded.push('i'),
            'ñ' => folded.push('n'),
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => folded.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => folded.push('u'),
            'ý' | 'ÿ' => folded.push('y'),
            'œ' => folded.push_str("oe"),
            'æ' => folded.push_str("ae"),
            '’' => folded.push('\''),
            c => folded.push(c),
        }
    }
    folded
}

/// The words of a search: 1 to 6, 128 bytes in all, no control character.
pub fn search_words(text: &str) -> Result<Vec<String>, String> {
    let words: Vec<String> = text.split_whitespace().map(fold).collect();
    if words.is_empty() || words.len() > 6 || text.len() > 128 || text.chars().any(char::is_control)
    {
        return Err(format!(
            "texte invalide « {} » : 1 à 6 mots",
            plain(text, 64)
        ));
    }
    Ok(words)
}

/// How well `app` matches every word of `words`, from any of its sources: its name first, then
/// its id, keywords, categories, summary. `None` when a word matches nothing.
fn score(app: &App, words: &[String]) -> Option<u32> {
    let fields: Vec<(u32, String)> = app
        .offers
        .iter()
        .flat_map(|offer| {
            let c = &offer.component;
            let mut fields = vec![(8, fold(&c.name)), (5, fold(&c.id)), (1, fold(&c.summary))];
            fields.extend(c.keywords.iter().map(|k| (4, fold(k))));
            fields.extend(c.categories.iter().map(|k| (2, fold(k))));
            fields
        })
        .collect();
    let mut total = 0;
    for word in words {
        let best = fields
            .iter()
            .filter(|(_, field)| field.contains(word.as_str()))
            .map(|(weight, field)| {
                // A whole word, or the start of one, weighs more than a piece of one.
                let starts = field
                    .split(|c: char| !c.is_alphanumeric())
                    .any(|w| w.starts_with(word.as_str()));
                weight * if starts { 2 } else { 1 }
            })
            .max()?;
        total += best;
    }
    Some(total)
}

/// The applications that match `words`, the installed ones first, then the best matches, then
/// by name; `MAX_FOUND` at most.
pub fn search<'a>(apps: &'a [App], words: &[String]) -> Vec<&'a App> {
    let mut found: Vec<(bool, u32, &App)> = apps
        .iter()
        .filter_map(|app| Some((app.installed().is_some(), score(app, words)?, app)))
        .collect();
    // Stable: the catalog's order (by name) among equals.
    found.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    found.into_iter().take(MAX_FOUND).map(|f| f.2).collect()
}

/// The application `given` names: its id, or one of its `<source>:<id>`.
pub fn find<'a>(apps: &'a [App], given: &str) -> Option<&'a App> {
    apps.iter().find(|app| {
        app.id().eq_ignore_ascii_case(given)
            || app
                .offers
                .iter()
                .any(|offer| App::target(offer).as_deref() == Some(given))
    })
}

/// Whether the offer of `target` is proprietary; `None` when no application of the catalog has
/// that source.
pub fn proprietary(apps: &[App], target: &str) -> Option<bool> {
    apps.iter()
        .flat_map(|app| &app.offers)
        .find(|offer| App::target(offer).as_deref() == Some(target))
        .map(|offer| offer.component.proprietary)
}

/// The sources of `app` one can install, with their state.
fn sources(app: &App) -> Vec<Value> {
    app.offers
        .iter()
        .filter_map(|offer| {
            let target = App::target(offer)?;
            let installed = offer.installed.map(|i| match i {
                Installation::System => "systeme",
                Installation::User => "compte",
            });
            Some(json!({
                "cible": target,
                "installee": installed,
                "proprietaire": offer.component.proprietary,
                "verifiee": offer.component.verified,
            }))
        })
        .collect()
}

/// An application in a list of results.
pub fn listed(app: &App) -> Value {
    let main = app.main();
    json!({
        "id": plain(app.id(), 128),
        "nom": plain(&main.name, 80),
        "resume": plain(&main.summary, 200),
        "sources": sources(app),
        "installee": app.installed().is_some(),
        "proprietaire": app.offers.iter().any(|o| o.component.proprietary),
        "verifiee": app.offers.iter().any(|o| o.component.verified),
        "fait_partie_de_sherlockos": app.is_sherlockos(),
    })
}

/// The sheet of an application: its description as text, every list item on a line of its own.
pub fn sheet(app: &App) -> Value {
    let main = app.main();
    let line = |runs: &[app_catalog::Inline]| {
        runs.iter()
            .map(|run| run.text.as_str())
            .collect::<Vec<_>>()
            .join("")
    };
    let mut lines = Vec::new();
    for block in &main.description {
        match block {
            Block::Paragraph(runs) => lines.push(line(runs)),
            Block::List { items, .. } => {
                lines.extend(items.iter().map(|item| format!("- {}", line(item))));
            }
        }
    }
    let mut value = listed(app);
    let optional = |text: &Option<String>, max| text.as_deref().map(|t| plain(t, max));
    // Each line without its hidden characters, the lines kept apart.
    let lines: Vec<String> = lines.iter().map(|l| plain(l, MAX_DESCRIPTION)).collect();
    value["description"] = json!(crate::own_server::cut(&lines.join("\n"), MAX_DESCRIPTION));
    value["licence"] = json!(optional(&main.license, 200));
    value["developpeur"] = json!(optional(&main.developer, 120));
    value["site"] = json!(optional(&main.homepage, 300));
    value["categories"] = json!(
        main.categories
            .iter()
            .map(|c| plain(c, 64))
            .collect::<Vec<_>>()
    );
    value["fin_de_vie"] = json!(optional(&main.end_of_life, 200));
    value
}

/// The plan `sherlockos-update app plan` printed (`docs/store.md`, « The plan »).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppPlan {
    /// `<source>:<id>`.
    pub app: String,
    pub remove: bool,
    /// From the catalog: the text says « propriétaire ».
    pub proprietary: bool,
    /// `installed=yes|no`: nothing to do.
    pub installed: Option<String>,
    pub refused: Option<String>,
    pub module: Option<String>,
    pub required_by: Vec<String>,
    pub newer: Vec<String>,
    /// The `install`, `remove`, `install-ref` and `remove-ref` lines.
    pub changes: Vec<String>,
    pub download: u64,
    pub disk: u64,
    pub freed: u64,
    pub network: bool,
    pub keep: Vec<String>,
    pub fingerprint: Option<String>,
    pub unit: Option<String>,
}

/// A word of a plan's line: printable ASCII without spaces, 300 bytes at most.
fn word(text: &str) -> Option<String> {
    (!text.is_empty() && text.len() <= 300 && text.chars().all(|c| c.is_ascii_graphic()))
        .then(|| text.to_owned())
}

impl AppPlan {
    /// Reads `text`, what `sherlockos-update app plan <verb> <app>` printed; what it does not
    /// know is left out.
    pub fn parse(app: &str, remove: bool, text: &str) -> Self {
        let mut plan = Self {
            app: app.to_owned(),
            remove,
            ..Self::default()
        };
        let list = |v: &str| v.split_whitespace().take(10).filter_map(word).collect();
        for line in text.lines().take(2000) {
            if let Some((key, value)) = line.split_once('=') {
                let value = value.trim();
                match key {
                    "installed" => plan.installed = word(value),
                    "refused" => plan.refused = word(value),
                    "module" => plan.module = word(value),
                    "required-by" => plan.required_by = list(value),
                    "newer" => plan.newer = list(value),
                    "download" => plan.download = value.parse().unwrap_or(0),
                    "disk" => plan.disk = value.parse().unwrap_or(0),
                    "freed" => plan.freed = value.parse().unwrap_or(0),
                    "network" => plan.network = value == "yes",
                    "fingerprint" => {
                        plan.fingerprint = (value.len() == 16
                            && value
                                .bytes()
                                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()))
                        .then(|| value.to_owned());
                    }
                    "unit" => plan.unit = word(value),
                    _ => {}
                }
                continue;
            }
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.first() {
                Some(&("install" | "remove" | "install-ref" | "remove-ref")) => {
                    if let Some(line) = words.iter().map(|w| word(w)).collect::<Option<Vec<_>>>() {
                        plan.changes.push(line.join(" "));
                    }
                }
                Some(&"keep") => plan.keep.extend(words.get(1).and_then(|w| word(w))),
                _ => {}
            }
        }
        plan
    }

    /// The unit to start, when it is exactly the one of this plan:
    /// `sherlockos-app@<verb>-<escaped app>-<fingerprint>.service`, the escaped name of
    /// systemd-escape's characters only.
    pub fn unit(&self) -> Option<&str> {
        let unit = self.unit.as_deref()?;
        let fingerprint = self.fingerprint.as_deref()?;
        let verb = if self.remove { "remove-" } else { "add-" };
        let escaped = unit
            .strip_prefix("sherlockos-app@")?
            .strip_prefix(verb)?
            .strip_suffix(".service")?
            .strip_suffix(fingerprint)?
            .strip_suffix('-')?;
        let fine = unit.len() <= 255
            && !escaped.is_empty()
            && escaped
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ":_.\\".contains(c));
        fine.then_some(unit)
    }

    /// The names the changes touch: the packages, or the Flatpak references' ids.
    fn names(&self) -> Vec<&str> {
        self.changes
            .iter()
            .filter_map(|line| {
                let name = line.split(' ').nth(1)?;
                Some(if line.contains("-ref ") {
                    name.split('/').nth(1).unwrap_or(name)
                } else {
                    name
                })
            })
            .collect()
    }

    /// The text the consent window shows, `max` bytes at most: what is asked, from which source,
    /// « propriétaire » when it is, the sizes; for a removal, what goes, named when they fit.
    pub fn shown(&self, max: usize, size: fn(i64) -> String) -> Option<String> {
        let (kind, id) = self.app.split_once(':')?;
        let mut source = String::from(if kind == "arch" { "Arch" } else { "Flathub" });
        if self.proprietary {
            source.push_str(", propriétaire");
        }
        let bytes = |b: u64| size(i64::try_from(b).unwrap_or(i64::MAX));
        let count = self.changes.len();
        let things = if kind == "arch" {
            "paquet(s)"
        } else {
            "élément(s)"
        };
        if !self.remove {
            let text = format!(
                "installer {id} ({source}) : {count} {things}, {} à télécharger, +{} sur le \
                 disque",
                bytes(self.download),
                bytes(self.disk)
            );
            return (text.len() <= max).then_some(text);
        }
        let freed = bytes(self.freed);
        let named = format!(
            "supprimer {id} ({source}) : retire {} ; libère {freed}, tes données restent",
            self.names().join(", ")
        );
        if named.len() <= max {
            return Some(named);
        }
        let counted = format!(
            "supprimer {id} ({source}) : retire {count} {things} ; libère {freed}, tes données \
             restent"
        );
        (counted.len() <= max).then_some(counted)
    }

    /// Why it may not be applied, said to the model, if it may not.
    pub fn not_applicable(&self) -> Option<String> {
        if let Some(installed) = &self.installed {
            return Some(if installed == "yes" {
                String::from("l'application est déjà installée : il n'y a rien à faire")
            } else {
                String::from("l'application n'est pas installée : il n'y a rien à faire")
            });
        }
        if let Some(refused) = &self.refused {
            let module = self.module.as_deref().unwrap_or("?");
            return Some(match refused.as_str() {
                "sherlockos" | "base" => String::from("elle fait partie de SherlockOS"),
                "module" => format!(
                    "elle fait partie du module {module} : retire le module dans Control Room, \
                     page Modules"
                ),
                "protected" => String::from("elle retirerait un paquet essentiel du système"),
                "required" => format!(
                    "d'autres paquets installés en ont besoin ({})",
                    self.required_by.join(", ")
                ),
                "outdated" => format!(
                    "elle mettrait à jour des paquets installés ({}) : mets d'abord le système à \
                     jour (planifier_mise_a_jour)",
                    self.newer.join(", ")
                ),
                "unknown" => String::from(
                    "elle n'est ni dans les dépôts d'Arch à la date du système, ni sur Flathub",
                ),
                other => format!("sherlockos-update la refuse ({other})"),
            });
        }
        if self.changes.is_empty() {
            return Some(String::from("il n'y a rien à faire"));
        }
        if self.unit().is_none() {
            return Some(String::from("sherlockos-update n'a pas donné son unité"));
        }
        None
    }

    /// What the plan does, for the model.
    pub fn detail(&self) -> Value {
        json!({
            "application": self.app,
            "changements": self.changes,
            "reseau": self.network,
            "garde": self.keep,
        })
    }
}

/// The plan of `app` (`<source>:<id>`, checked), by `sherlockos-update app plan`.
pub fn plan(pacman: &Pacman, app: &str, remove: bool) -> Result<AppPlan, String> {
    let verb = if remove { "remove" } else { "add" };
    let args = ["app", "plan", verb, app].map(str::to_owned);
    let ran = run(&pacman.update, &args, PLAN_TIMEOUT)?;
    match ran.code {
        Some(0) => Ok(AppPlan::parse(app, remove, &ran.stdout)),
        Some(2) => Err(format!(
            "sherlockos-update refuse ce nom : {}",
            plain(app, 64)
        )),
        _ => Err(format!(
            "sherlockos-update n'a pas fait le plan : {}",
            ran.errors()
        )),
    }
}

/// The state `sherlockos-update` leaves in `app`, its keys and values.
fn state(path: &Path) -> HashMap<String, String> {
    let mut text = String::new();
    let _ = std::fs::File::open(path).and_then(|f| f.take(64 * 1024).read_to_string(&mut text));
    text.lines()
        .filter_map(|line| line.split_once('='))
        .map(|(k, v)| (k.to_owned(), plain(v, 300)))
        .collect()
}

/// Starts the plan's unit, then follows its run until its end: the state's words for the model.
pub fn apply(pacman: &Pacman, store: &Store, plan: &AppPlan) -> Result<String, String> {
    let Some(unit) = plan.unit() else {
        return Err(String::from("ce plan n'a pas d'unité : rien n'est fait"));
    };
    let path = pacman.update_state.join("app");
    let before = state(&path);
    let start = ["start", "--no-block", "--", unit].map(str::to_owned);
    let ran = run(&store.systemctl, &start, START_TIMEOUT)?;
    if ran.code != Some(0) {
        let said = plain(ran.stderr.trim(), 300);
        if said.contains("denied") || said.contains("authentication") {
            return Err(String::from(
                "refusé par polkit : l'autorisation n'a pas été donnée",
            ));
        }
        return Err(format!("l'unité {unit} n'a pas démarré : {said}"));
    }
    let deadline = Instant::now() + FOLLOW_TIMEOUT;
    let mut quiet_since: Option<Instant> = None;
    loop {
        std::thread::sleep(POLL);
        let now = state(&path);
        let ours = now != before && now.get("fingerprint") == plan.fingerprint.as_ref();
        let get = |key: &str| now.get(key).cloned().unwrap_or_default();
        if ours {
            match get("result").as_str() {
                "done" => {
                    let snapshot = now.get("snapshot").map(|s| format!(", instantané {s}"));
                    return Ok(format!(
                        "sherlockos-update : fait{}",
                        snapshot.unwrap_or_default()
                    ));
                }
                "failed" => {
                    return Err(format!(
                        "sherlockos-update a échoué : {} (journalctl -u '{unit}')",
                        get("reason")
                    ));
                }
                _ => quiet_since = None,
            }
        } else {
            let check = ["is-active", "--", unit].map(str::to_owned);
            let active = run(&store.systemctl, &check, PLAN_TIMEOUT)
                .map(|ran| ran.stdout.trim().to_owned())
                .unwrap_or_default();
            let since = *quiet_since.get_or_insert_with(Instant::now);
            if active == "failed" || (active == "inactive" && since.elapsed() > QUIET) {
                return Err(format!(
                    "l'unité {unit} s'est arrêtée sans rien faire (journalctl -u '{unit}')"
                ));
            }
        }
        if Instant::now() > deadline {
            return Ok(format!(
                "toujours en cours après 30 minutes : l'unité {unit} continue, son état est dans \
                 {}",
                path.display()
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(bytes: i64) -> String {
        format!("{bytes} o")
    }

    #[test]
    fn targets_are_a_source_and_a_checked_id() {
        for good in [
            "arch:gimp",
            "arch:lib32-mesa",
            "flathub:org.gimp.GIMP",
            "flathub:a.b.c-d",
        ] {
            assert!(target(good).is_ok(), "{good}");
        }
        for bad in [
            "gimp",
            "aur:yay",
            "arch:-Syu",
            "arch:Gimp",
            "arch:extra/gimp",
            "flathub:org.gimp",
            "flathub:../x.y.z",
            "flathub:org.my-app.App",
            "flathub:org.1x.App",
            "flathub:org.gimp.GIMP --user",
            "sherlockos:org.sherlockos.Lab",
        ] {
            assert!(target(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_plan_read_shown_and_its_unit_checked() {
        let text = "app=flathub:com.spotify.Client\naction=add\n\
            install-ref app/com.spotify.Client/x86_64/stable 5ee0 102600000 268800000\n\
            install-ref runtime/org.freedesktop.Platform/x86_64/25.08 18d6 435000000 1100000000\n\
            download=537600000\ndisk=1368800000\nnetwork=yes\nfingerprint=3f2a9c0d81e4b765\n\
            unit=sherlockos-app@add-flathub:com.spotify.Client-3f2a9c0d81e4b765.service\n";
        let mut plan = AppPlan::parse("flathub:com.spotify.Client", false, text);
        plan.proprietary = true;
        assert_eq!(plan.changes.len(), 2);
        assert!(plan.network && plan.not_applicable().is_none());
        assert_eq!(
            plan.shown(170, size).unwrap(),
            "installer com.spotify.Client (Flathub, propriétaire) : 2 élément(s), 537600000 o à \
             télécharger, +1368800000 o sur le disque"
        );
        assert!(plan.unit().is_some());
        // Another unit than the plan's own is never started.
        for unit in [
            "sherlockos-app@remove-flathub:com.spotify.Client-3f2a9c0d81e4b765.service",
            "sherlockos-app@add-flathub:x-0000000000000000.service",
            "sherlockos-app@add-a b-3f2a9c0d81e4b765.service",
            "reboot.target",
        ] {
            plan.unit = Some(unit.into());
            assert!(plan.unit().is_none(), "{unit}");
            assert!(plan.not_applicable().is_some());
        }
        let removal = AppPlan::parse(
            "arch:gimp",
            true,
            "remove gimp 3.0.6-1 120000000\nremove babl 0.1-1 1000\nfreed=120001000\nkeep home\n\
             fingerprint=0123456789abcdef\nunit=sherlockos-app@remove-arch:gimp-0123456789abcdef.service\n",
        );
        assert_eq!(
            removal.shown(170, size).unwrap(),
            "supprimer gimp (Arch) : retire gimp, babl ; libère 120001000 o, tes données restent"
        );
        assert_eq!(removal.keep, ["home"]);
        let refused = AppPlan::parse("arch:sl", true, "refused=required\nrequired-by=a b\n");
        assert!(refused.not_applicable().unwrap().contains("(a, b)"));
        let done = AppPlan::parse("arch:sl", false, "installed=yes\n");
        assert!(done.not_applicable().unwrap().contains("déjà installée"));
    }

    #[test]
    fn folded_words_and_bounded_searches() {
        assert_eq!(fold("Éditeur d’Image"), "editeur d'image");
        assert_eq!(
            search_words("  Retoucher  PHOTOS ").unwrap(),
            ["retoucher", "photos"]
        );
        assert!(search_words("").is_err());
        assert!(search_words("a b c d e f g").is_err());
        assert!(search_words("x\u{7}").is_err());
    }
}
