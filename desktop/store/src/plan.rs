//! What installing or removing an application would do (lot ST-05b), as
//! `sherlockos-update app plan add|remove <source>:<id>` says it (ST-03, `docs/store.md`
//! « The plan »), run as the user, nothing locked; the sheet shows it before the password, and
//! the unit it names applies exactly that plan, by its fingerprint.

use std::time::Duration;

use crate::system::{self, Paths};

/// Adding or removing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Add,
    Remove,
}

impl Verb {
    pub fn key(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Remove => "remove",
        }
    }
}

/// Why `sherlockos-update` refuses (`refused=`): no fingerprint, nothing to confirm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// A program of SherlockOS, or a package the base requires.
    SherlockOs,
    /// A module's: its id (`creation`, `office-wps`).
    Module(String),
    /// A protected package of ADR 0057.
    Protected,
    /// The installed packages that require it.
    Required(Vec<String>),
    /// It would upgrade installed packages: a partial upgrade.
    Outdated,
    /// Not in Arch's repositories at the system's date, nor on Flathub.
    Unknown,
}

/// One thing a plan adds or removes: a package or a Flatpak reference, its version (a package's)
/// and its size (downloaded for an addition, installed for a removal).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub version: Option<String>,
    pub bytes: u64,
}

/// What stays after a removal (`keep`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// A package's files in the home folders.
    Home,
    /// A Flatpak's data, `~/.var/app/<id>`.
    Data(String),
}

/// A plan, as read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub verb: Option<Verb>,
    /// Nothing to do: already installed (an addition), not installed (a removal).
    pub nothing: bool,
    pub refused: Option<Refusal>,
    pub items: Vec<Item>,
    pub download: u64,
    pub disk: u64,
    pub freed: u64,
    pub kept: Vec<Kept>,
    /// Applying it needs the network.
    pub network: bool,
    pub fingerprint: Option<String>,
    /// The unit, when it is exactly this plan's (`unit_of`).
    pub unit: Option<String>,
}

/// Why there is no plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    /// Flathub cannot be reached: offline, most often.
    Offline,
    /// pacman's databases are not there.
    Databases,
    /// Anything else: `sherlockos-update` missing, refused the name, or failed.
    Failed,
}

/// Most lines read: a transaction of a few hundred packages at most.
const MOST_LINES: usize = 4096;
/// Most bytes read of a plan.
const MOST_BYTES: u64 = 256 * 1024;
/// How long a plan may take: Flathub is asked for the sizes.
const TIMEOUT: Duration = Duration::from_secs(150);
/// Most names of a refusal kept.
const MOST_NAMES: usize = 10;
/// Longest name kept, of a package, a reference, a module.
const LONGEST: usize = 255;

/// A word as the plan writes it: printable, no space, bounded.
fn word(value: &str) -> Option<String> {
    let fine =
        !value.is_empty() && value.len() <= LONGEST && value.chars().all(|c| c.is_ascii_graphic());
    fine.then(|| value.to_owned())
}

/// A fingerprint: 16 hexadecimal digits.
fn fingerprint(value: &str) -> Option<String> {
    let fine = value.len() == 16 && value.chars().all(|c| c.is_ascii_hexdigit());
    fine.then(|| value.to_ascii_lowercase())
}

/// The unit `unit` when it is the one of `verb` and `fingerprint`, as `sherlockos-update`
/// names it: `sherlockos-app@<verb>-<escaped app>-<fingerprint>.service`, under systemd's 255
/// characters, nothing but what systemd's escape writes.
pub fn unit_of(unit: &str, verb: Verb, fingerprint: &str) -> Option<String> {
    let instance = unit
        .strip_prefix("sherlockos-app@")?
        .strip_suffix(".service")?;
    let escaped = instance
        .strip_prefix(verb.key())?
        .strip_prefix('-')?
        .strip_suffix(fingerprint)?
        .strip_suffix('-')?;
    let fine = unit.len() <= 255
        && !escaped.is_empty()
        && escaped
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '.' | '\\'));
    fine.then(|| unit.to_owned())
}

/// Reads a plan; what it does not know it leaves out.
pub fn parse(text: &str) -> Plan {
    let mut plan = Plan::default();
    let mut unit = None;
    let mut module = None;
    let mut refused = None;
    let mut names: Vec<String> = Vec::new();
    for line in text.lines().take(MOST_LINES) {
        let words: Vec<&str> = line.split_whitespace().collect();
        if let [key_value] = words[..]
            && let Some((key, value)) = key_value.split_once('=')
        {
            match key {
                "action" => {
                    plan.verb = match value {
                        "add" => Some(Verb::Add),
                        "remove" => Some(Verb::Remove),
                        _ => None,
                    }
                }
                "installed" => plan.nothing = true,
                "refused" => refused = word(value),
                "module" => module = word(value),
                "required-by" | "newer" => names.extend(word(value)),
                "download" => plan.download = value.parse().unwrap_or(0),
                "disk" => plan.disk = value.parse().unwrap_or(0),
                "freed" => plan.freed = value.parse().unwrap_or(0),
                "network" => plan.network = value == "yes",
                "fingerprint" => plan.fingerprint = fingerprint(value),
                "unit" => unit = word(value),
                _ => {}
            }
            continue;
        }
        match words[..] {
            // `required-by=a b c`: the first name is on the key's word.
            [first, ..] if first.starts_with("required-by=") || first.starts_with("newer=") => {
                let first = first.split_once('=').map(|(_, n)| n).unwrap_or_default();
                names.extend(
                    std::iter::once(first)
                        .chain(words[1..].iter().copied())
                        .filter_map(word),
                );
            }
            ["install" | "remove", name, version, bytes] => plan.items.push(Item {
                name: word(name).unwrap_or_default(),
                version: word(version),
                bytes: bytes.parse().unwrap_or(0),
            }),
            ["install-ref", reference, _, download, _] => plan.items.push(Item {
                name: word(reference).unwrap_or_default(),
                version: None,
                bytes: download.parse().unwrap_or(0),
            }),
            ["remove-ref", reference, _, bytes] => plan.items.push(Item {
                name: word(reference).unwrap_or_default(),
                version: None,
                bytes: bytes.parse().unwrap_or(0),
            }),
            ["keep", "home"] => plan.kept.push(Kept::Home),
            ["keep", data] => plan.kept.extend(word(data).map(Kept::Data)),
            _ => {}
        }
    }
    plan.items.retain(|item| !item.name.is_empty());
    names.truncate(MOST_NAMES);
    plan.refused = refused.map(|why| match why.as_str() {
        "sherlockos" | "base" => Refusal::SherlockOs,
        "module" => Refusal::Module(module.unwrap_or_default()),
        "protected" => Refusal::Protected,
        "required" => Refusal::Required(names.clone()),
        "outdated" => Refusal::Outdated,
        _ => Refusal::Unknown,
    });
    if plan.refused.is_some() || plan.nothing {
        plan.fingerprint = None;
    }
    plan.unit = match (unit, plan.verb, &plan.fingerprint) {
        (Some(unit), Some(verb), Some(fingerprint)) => unit_of(&unit, verb, fingerprint),
        _ => None,
    };
    plan
}

/// Why a plan failed, from `sherlockos-update`'s words (`LC_ALL=C`).
pub fn parse_error(stderr: &str) -> PlanError {
    if stderr.contains("Flathub cannot be reached") {
        PlanError::Offline
    } else if stderr.contains("databases are not synced") {
        PlanError::Databases
    } else {
        PlanError::Failed
    }
}

/// The plan of `verb` for `target` (`arch:gimp`, `flathub:org.gimp.GIMP`). Blocking: a task
/// runs it.
pub fn plan(paths: &Paths, verb: Verb, target: &str) -> Result<Plan, PlanError> {
    let args = ["app", "plan", verb.key(), target];
    match system::run(&paths.update, &args, TIMEOUT, MOST_BYTES) {
        Some(said) if said.success => Ok(parse(&said.stdout)),
        Some(said) => {
            tracing::warn!(%target, stderr = %said.stderr.trim(), "no plan");
            Err(parse_error(&said.stderr))
        }
        None => Err(PlanError::Failed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLATHUB: &str = "app=flathub:org.gimp.GIMP\naction=add\n\
        install-ref app/org.gimp.GIMP/x86_64/stable 5ee0 102600000 268800000\n\
        install-ref runtime/org.gnome.Platform/x86_64/51 18d6 435000000 1100000000\n\
        download=537600000\ndisk=1368800000\nnetwork=yes\nfingerprint=3f2a9c0d81e4b765\n\
        unit=sherlockos-app@add-flathub:org.gimp.GIMP-3f2a9c0d81e4b765.service\n";

    #[test]
    fn a_plan_says_what_it_adds_and_its_unit() {
        let plan = parse(FLATHUB);
        assert_eq!(plan.verb, Some(Verb::Add));
        assert_eq!(plan.items.len(), 2);
        assert_eq!(plan.items[1].name, "runtime/org.gnome.Platform/x86_64/51");
        assert_eq!(plan.items[1].bytes, 435_000_000, "what it downloads");
        assert_eq!((plan.download, plan.disk), (537_600_000, 1_368_800_000));
        assert!(plan.network);
        assert_eq!(
            plan.unit.as_deref(),
            Some("sherlockos-app@add-flathub:org.gimp.GIMP-3f2a9c0d81e4b765.service")
        );
        // A unit that is not this plan's is not started.
        let other = FLATHUB.replace("GIMP-3f2a", "GIMP-0000");
        assert_eq!(parse(&other).unit, None);
        let removing = FLATHUB.replace("@add-", "@remove-");
        assert_eq!(parse(&removing).unit, None);
        let escaped = "sherlockos-app@add-arch:python\\x2dfoo-3f2a9c0d81e4b765.service";
        assert!(unit_of(escaped, Verb::Add, "3f2a9c0d81e4b765").is_some());
        let injected = "sherlockos-app@add-arch:a b-3f2a9c0d81e4b765.service";
        assert!(unit_of(injected, Verb::Add, "3f2a9c0d81e4b765").is_none());
        assert!(unit_of("other.service", Verb::Add, "3f2a9c0d81e4b765").is_none());
    }

    #[test]
    fn a_removal_says_what_stays_and_a_refusal_why() {
        let plan = parse(
            "app=arch:gimp\naction=remove\nremove gimp 3.0.6-1 120000000\n\
             remove babl 0.1.110-1 3000000\nfreed=123000000\nkeep home\nnetwork=no\n\
             fingerprint=0123456789ABCDEF\n\
             unit=sherlockos-app@remove-arch:gimp-0123456789abcdef.service\n",
        );
        assert_eq!(plan.items[0].version.as_deref(), Some("3.0.6-1"));
        assert_eq!(plan.freed, 123_000_000);
        assert_eq!(plan.kept, [Kept::Home]);
        assert!(plan.unit.is_some());
        let refused = |text: &str| parse(text).refused;
        assert_eq!(
            refused("action=remove\nrefused=required\nrequired-by=a b\n"),
            Some(Refusal::Required(vec!["a".into(), "b".into()]))
        );
        assert_eq!(
            refused("action=remove\nrefused=module\nmodule=creation\n"),
            Some(Refusal::Module("creation".into()))
        );
        assert_eq!(refused("refused=base\n"), Some(Refusal::SherlockOs));
        assert_eq!(
            refused("refused=outdated\nnewer=glibc\n"),
            Some(Refusal::Outdated)
        );
        assert_eq!(refused("refused=protected\n"), Some(Refusal::Protected));
        assert_eq!(refused("refused=whatever\n"), Some(Refusal::Unknown));
        let refusal = parse(
            "action=add\nrefused=unknown\nfingerprint=0123456789abcdef\n\
             unit=sherlockos-app@add-arch:a-0123456789abcdef.service\n",
        );
        assert_eq!(refusal.unit, None, "nothing to confirm");
        assert!(parse("action=add\ninstalled=yes\n").nothing);
        assert_eq!(
            parse_error("error: Flathub cannot be reached: x"),
            PlanError::Offline
        );
        assert_eq!(
            parse_error("error: the package databases are not synced"),
            PlanError::Databases
        );
        assert_eq!(parse_error(""), PlanError::Failed);
    }
}
